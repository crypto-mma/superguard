use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use alloy::primitives::{Address, U256};
use async_trait::async_trait;
use tokio::sync::Mutex;

use superguard_keeper::rpc::{
    compute_morpho_position_read, compute_tydro_position_read, find_morpho_market_spec,
    MorphoMarketSnapshot, MorphoPositionSnapshot, OnChainPositionRead, RpcError,
    TydroAccountSnapshot,
};
use superguard_keeper::telegram_alert::{
    recommended_poll_interval_sec_with_custom, AlertDecision, AlertPollSample, AlertProfile,
    AlertTier, InvalidMetricReason, PositionAlertState, TelegramAlertEngine,
};
use superguard_keeper::telegram_format::{
    hash_wallet_id, AlertLang, TelegramFormatError, TelegramSendMessagePayload,
};
use superguard_keeper::telegram_runner::{
    detect_lang, format_cap_reached_reply, format_help_message, format_rpc_unavailable_reply,
    format_status_reply, format_stop_reply, format_utc_hhmm, format_utc_timestamp,
    format_watch_error_reply, format_watch_no_debt_confirmation, handle_incoming_message,
    load_state, poll_due_positions_once, redact_secret, run_until_stopped,
    sanitize_telegram_error, save_state_atomic, PersistedState, PositionReader, SecretToken,
    StopReason, TelegramChat, TelegramMessage, TelegramSender, TelegramUser, UpsertWatchOutcome,
    MAX_POSITIONS_PER_CHAT,
};
use superguard_keeper::ChainId;

const WALLET_1: &str = "0xAb1234567890abcdef1234567890abcdef129F3c";
const WALLET_2: &str = "0x1111111111111111111111111111111111111111";
const WALLET_3: &str = "0x2222222222222222222222222222222222222222";
const WALLET_4: &str = "0x3333333333333333333333333333333333333333";
const WALLET_5: &str = "0x4444444444444444444444444444444444444444";
const WALLET_6: &str = "0x5555555555555555555555555555555555555555";

fn assert_text_hygiene(text: &str) {
    assert!(!text.contains('\u{2014}'), "em dash found in: {text}");
    assert!(!text.contains('\u{2013}'), "en dash found in: {text}");
    let lower = text.to_lowercase();
    for forbidden in [
        "urgent",
        "danger",
        "act now",
        "you will be liquidated",
        "save",
        "recommended",
        "추천",
        "절약",
    ] {
        assert!(
            !lower.contains(forbidden),
            "forbidden word '{forbidden}' found in: {text}"
        );
    }
    for ch in text.chars() {
        let cp = ch as u32;
        assert!(
            !(0x1F300..=0x1FAFF).contains(&cp) && !(0x2600..=0x27BF).contains(&cp),
            "emoji U+{cp:04X} found in: {text}"
        );
    }
}

struct ScriptedReader {
    responses: Mutex<VecDeque<Result<OnChainPositionRead, RpcError>>>,
    fallback: OnChainPositionRead,
}

impl ScriptedReader {
    fn fixed(read: OnChainPositionRead) -> Self {
        Self {
            responses: Mutex::new(VecDeque::new()),
            fallback: read,
        }
    }

    fn scripted(list: Vec<Result<OnChainPositionRead, RpcError>>, fallback: OnChainPositionRead) -> Self {
        Self {
            responses: Mutex::new(list.into()),
            fallback,
        }
    }
}

#[async_trait]
impl PositionReader for ScriptedReader {
    async fn read_position(
        &self,
        _chain: ChainId,
        _market_slug: &str,
        _user: Address,
    ) -> Result<OnChainPositionRead, RpcError> {
        let mut queue = self.responses.lock().await;
        if let Some(next) = queue.pop_front() {
            return next;
        }
        Ok(self.fallback)
    }
}

#[derive(Default)]
struct RecordingSender {
    plain_messages: Mutex<Vec<(i64, String)>>,
    html_alerts: Mutex<Vec<TelegramSendMessagePayload>>,
    offline: AtomicBool,
}

impl RecordingSender {
    fn check_online(&self) -> Result<(), String> {
        if self.offline.load(Ordering::SeqCst) {
            return Err("Telegram unreachable".to_string());
        }
        Ok(())
    }
}

#[async_trait]
impl TelegramSender for RecordingSender {
    async fn send_plain_message(&self, chat_id: i64, text: &str) -> Result<(), String> {
        self.check_online()?;
        self.plain_messages
            .lock()
            .await
            .push((chat_id, text.to_string()));
        Ok(())
    }

    async fn send_html_alert(&self, payload: &TelegramSendMessagePayload) -> Result<(), String> {
        self.check_online()?;
        self.html_alerts.lock().await.push(payload.clone());
        Ok(())
    }
}

fn make_msg(chat_id: i64, lang: Option<&str>, text: &str) -> TelegramMessage {
    TelegramMessage {
        chat: TelegramChat { id: chat_id },
        from: Some(TelegramUser {
            language_code: lang.map(ToString::to_string),
        }),
        text: Some(text.to_string()),
    }
}

fn active_read(hf: f64, block: u64, block_ts: u64, oracle: f64) -> OnChainPositionRead {
    OnChainPositionRead {
        has_active_debt: true,
        health_factor: hf,
        collateral_usd: 10_000.0,
        debt_usd: (10_000.0 * 0.86) / hf,
        oracle_price: oracle,
        block_number: block,
        block_timestamp: block_ts,
    }
}

fn zero_debt_read(block: u64, block_ts: u64) -> OnChainPositionRead {
    OnChainPositionRead {
        has_active_debt: false,
        health_factor: f64::INFINITY,
        collateral_usd: 0.0,
        debt_usd: 0.0,
        oracle_price: 95_000.0,
        block_number: block,
        block_timestamp: block_ts,
    }
}

fn temp_state_path(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "superguard-runner-test-{label}-{}.json",
        std::process::id()
    ))
}

#[test]
fn test_token_redaction_and_secret_token_never_leak() {
    let synthetic = "123456789:SYNTHETIC_UNIT_TEST_TOKEN_987654";
    let secret = SecretToken::new(synthetic).expect("valid synthetic token");

    assert_eq!(format!("{secret}"), "[REDACTED]");
    assert_eq!(format!("{secret:?}"), "[REDACTED]");
    assert!(!format!("{secret:?}").contains(synthetic));

    let raw_reqwest_err = format!(
        "error sending request for url (https://api.telegram.org/bot{synthetic}/getUpdates?timeout=25)"
    );
    let sanitized = sanitize_telegram_error(&raw_reqwest_err, synthetic);
    assert!(!sanitized.contains(synthetic));
    assert!(!sanitized.contains("SYNTHETIC_UNIT_TEST_TOKEN"));
    assert!(sanitized.contains("https://api.telegram.org/bot[REDACTED]/getUpdates?timeout=25"));

    // Also catches URL-encoded colon and unrecognized bot<digits>:<token> strings.
    let encoded_err = "failed: https://api.telegram.org/bot123456789%3ASYNTHETIC_UNIT_TEST_TOKEN_987654/sendMessage";
    let sanitized_encoded = redact_secret(encoded_err, synthetic);
    assert!(!sanitized_encoded.contains("SYNTHETIC_UNIT_TEST_TOKEN"));
    assert!(sanitized_encoded.contains("bot[REDACTED]/sendMessage"));

    let different_bot_err = "upstream https://api.telegram.org/bot555000111:SYNTHETIC_OTHER_99/sendMessage";
    let sanitized_pattern = redact_secret(different_bot_err, synthetic);
    assert!(!sanitized_pattern.contains("SYNTHETIC_OTHER"));
    assert!(sanitized_pattern.contains("bot[REDACTED]/sendMessage"));
}

#[test]
fn test_language_detection_and_all_user_copy_hygiene() {
    assert_eq!(detect_lang(Some("ko")), AlertLang::Ko);
    assert_eq!(detect_lang(Some("ko-KR")), AlertLang::Ko);
    assert_eq!(detect_lang(Some("KO")), AlertLang::Ko);
    assert_eq!(detect_lang(Some("en")), AlertLang::En);
    assert_eq!(detect_lang(Some("en-US")), AlertLang::En);
    assert_eq!(detect_lang(Some("ja")), AlertLang::En);
    assert_eq!(detect_lang(None), AlertLang::En);

    assert_eq!(format_utc_hhmm(0), "00:00");
    assert_eq!(format_utc_hhmm(14 * 3600 + 5 * 60 + 29), "14:05");

    for lang in [AlertLang::En, AlertLang::Ko] {
        let help = format_help_message(lang);
        assert_text_hygiene(&help);
        assert!(help.contains("tydro-kbtc-usdc"));
        assert!(help.contains("morpho-cbbtc-usdc"));
        assert!(help.contains("/stop"));

        if lang == AlertLang::En {
            assert!(help.contains("No wallet connect. No signing. Stop anytime with /stop."));
        }

        let no_debt =
            format_watch_no_debt_confirmation(WALLET_1, "morpho-cbbtc-usdc", 1.15, lang)
                .expect("no debt confirmation");
        assert_text_hygiene(&no_debt);
        if lang == AlertLang::En {
            assert!(no_debt.contains("Current HF: no active debt on Base Morpho yet"));
        }

        assert_text_hygiene(&format_cap_reached_reply(lang));
        assert_text_hygiene(&format_rpc_unavailable_reply(lang));
        assert_text_hygiene(&format_status_reply(&[], lang));
        assert_text_hygiene(&format_stop_reply(0, lang));
        assert_text_hygiene(&format_stop_reply(2, lang));

        for err in [
            TelegramFormatError::InvalidAddress,
            TelegramFormatError::UnknownChain("arb".to_string()),
            TelegramFormatError::UnknownMarket("bad".to_string()),
            TelegramFormatError::ChainMarketMismatch {
                chain: "ink".to_string(),
                market: "morpho-cbbtc-usdc".to_string(),
            },
            TelegramFormatError::InvalidThreshold("bad".to_string()),
            TelegramFormatError::ThresholdOutOfRange("hf<0.5".to_string()),
            TelegramFormatError::UnsupportedCommand("/watch".to_string()),
        ] {
            assert_text_hygiene(&format_watch_error_reply(&err, lang));
        }
    }
}

#[test]
fn test_per_chat_cap_five_and_in_place_update() {
    let mut state = PersistedState::default();
    let read = active_read(1.42, 100, 1_000, 95_000.0);

    for (idx, wallet) in [WALLET_1, WALLET_2, WALLET_3, WALLET_4, WALLET_5]
        .iter()
        .enumerate()
    {
        let out = state
            .upsert_watch(
                1001,
                wallet,
                ChainId::Base,
                "morpho-cbbtc-usdc",
                Some(1.15),
                AlertLang::En,
                &read,
                1_005,
            )
            .expect("insert position");
        assert!(matches!(
            out,
            UpsertWatchOutcome::Added { count_for_chat, .. } if count_for_chat == idx + 1
        ));
    }

    assert_eq!(state.count_for_chat(1001), MAX_POSITIONS_PER_CHAT);

    // 6th distinct position for same chat_id is rejected cleanly.
    let sixth = state
        .upsert_watch(
            1001,
            WALLET_6,
            ChainId::Base,
            "morpho-cbbtc-usdc",
            Some(1.15),
            AlertLang::En,
            &read,
            1_010,
        )
        .expect("cap check");
    assert_eq!(
        sixth,
        UpsertWatchOutcome::CapReached {
            max: MAX_POSITIONS_PER_CHAT
        }
    );
    assert_eq!(state.count_for_chat(1001), 5);

    // Updating an existing position in place succeeds and updates threshold.
    let updated = state
        .upsert_watch(
            1001,
            WALLET_1,
            ChainId::Base,
            "morpho-cbbtc-usdc",
            Some(1.25),
            AlertLang::Ko,
            &read,
            1_020,
        )
        .expect("update existing");
    assert!(matches!(
        updated,
        UpsertWatchOutcome::Updated {
            count_for_chat: 5,
            ..
        }
    ));
    let pos1 = state
        .positions
        .iter()
        .find(|p| p.wallet_address.eq_ignore_ascii_case(WALLET_1))
        .expect("found updated position");
    assert_eq!(pos1.custom_threshold_hf, Some(1.25));
    assert_eq!(pos1.lang, AlertLang::Ko);

    // Separate chat_id still gets its own 5-position allowance.
    let other_chat = state
        .upsert_watch(
            2002,
            WALLET_6,
            ChainId::Ink,
            "tydro-kbtc-usdc",
            Some(1.15),
            AlertLang::En,
            &read,
            1_025,
        )
        .expect("other chat insert");
    assert!(matches!(
        other_chat,
        UpsertWatchOutcome::Added {
            count_for_chat: 1,
            ..
        }
    ));
}

#[test]
fn test_atomic_state_persistence_roundtrip() {
    let path = temp_state_path("roundtrip");
    let _ = std::fs::remove_file(&path);

    // Missing file loads clean default state.
    let empty = load_state(&path).expect("load missing state");
    assert_eq!(empty.positions.len(), 0);
    assert_eq!(empty.version, 1);

    let mut state = PersistedState {
        last_update_id: Some(777),
        alerts_sent: 3,
        false_alerts_blocked: 2,
        ..Default::default()
    };
    let read = active_read(1.38, 25_000_000, 1_766_239_200, 95_000.0);
    state
        .upsert_watch(
            999,
            WALLET_1,
            ChainId::Base,
            "morpho-cbbtc-usdc",
            Some(1.15),
            AlertLang::En,
            &read,
            1_766_239_205,
        )
        .expect("upsert");

    save_state_atomic(&path, &state).expect("atomic save");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata = std::fs::metadata(&path).expect("state file metadata");
        assert_eq!(
            metadata.permissions().mode() & 0o777,
            0o600,
            "state file permissions must be 0600"
        );
    }
    let loaded = load_state(&path).expect("reload");
    assert_eq!(loaded, state);

    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_ink_tydro_and_base_morpho_parsing_math() {
    // 1) Ink Tydro active debt & zero debt
    let user: Address = WALLET_1.parse().expect("valid addr");
    let tydro_active = TydroAccountSnapshot {
        user,
        total_collateral_usd: 10_000.0,
        total_debt_usd: 6_500.0,
        liquidation_threshold: 0.87,
        max_ltv: 0.85,
        health_factor: 1.338_461_5,
    };
    let ink_snap = compute_tydro_position_read(&tydro_active, 95_000.0, 9_100_000, 1_766_240_000);
    assert!(ink_snap.has_active_debt);
    assert!((ink_snap.health_factor - 1.338_461_5).abs() < 1e-6);
    assert!((ink_snap.collateral_usd - 10_000.0).abs() < 1e-6);
    assert!((ink_snap.debt_usd - 6_500.0).abs() < 1e-6);
    assert!((ink_snap.oracle_price - 95_000.0).abs() < 1e-6);

    let tydro_zero = TydroAccountSnapshot {
        user,
        total_collateral_usd: 0.0,
        total_debt_usd: 0.0,
        liquidation_threshold: 0.0,
        max_ltv: 0.0,
        health_factor: f64::INFINITY,
    };
    let ink_zero = compute_tydro_position_read(&tydro_zero, 95_000.0, 9_100_001, 1_766_240_002);
    assert!(!ink_zero.has_active_debt);
    assert!(ink_zero.health_factor.is_infinite());

    // 2) Base Morpho Blue cbBTC/USDC: 0.1 cbBTC (1e7 raw) @ $100,000 -> $10,000 collateral, $7,000 debt, LLTV 0.86
    // Expected HF = (10000 * 0.86) / 7000 = 1.2285714...
    // Oracle scale = 10^(36 + 6 - 8) = 10^34 -> 100,000 * 10^34 = 10^39
    let cbbtc_usdc = find_morpho_market_spec("morpho-cbbtc-usdc").expect("cbbtc-usdc spec");
    let oracle_100k = U256::from(10u64).pow(U256::from(39u64));
    let morpho_pos = MorphoPositionSnapshot {
        market_id: cbbtc_usdc.market_id(),
        user,
        supply_shares: U256::ZERO,
        borrow_shares: 7_000_000_000_000_000, // 7,000 USDC at 1e6 virtual shares/asset
        collateral: 10_000_000,               // 0.1 cbBTC (8 decimals)
    };
    let morpho_mkt = MorphoMarketSnapshot {
        market_id: cbbtc_usdc.market_id(),
        total_supply_assets: 10_000_000_000_000,
        total_supply_shares: 10_000_000_000_000_000_000,
        total_borrow_assets: 7_000_000_000,           // 7,000 USDC (6 decimals)
        total_borrow_shares: 7_000_000_000_000_000,   // matching shares
        last_update: 1_766_240_000,
        fee: 0,
    };
    let base_snap = compute_morpho_position_read(
        &morpho_pos,
        &morpho_mkt,
        oracle_100k,
        1.0,
        cbbtc_usdc,
        25_000_000,
        1_766_240_000,
    );
    assert!(base_snap.has_active_debt);
    assert!((base_snap.oracle_price - 100_000.0).abs() < 1e-6);
    assert!((base_snap.collateral_usd - 10_000.0).abs() < 1e-2);
    assert!((base_snap.debt_usd - 7_000.0).abs() < 1e-2);
    assert!((base_snap.health_factor - (8_600.0 / 7_000.0)).abs() < 1e-4);

    // 3) Base Morpho Blue cbBTC/WETH (LLTV 91.5%): 1 cbBTC @ 30 WETH, 20 WETH debt, ETH = $3,000
    // Expected HF = (30 * 0.915) / 20 = 1.3725, collateral_usd = $90,000, debt_usd = $60,000
    // Oracle scale = 10^(36 + 18 - 8) = 10^46 -> 30 * 10^46
    let cbbtc_weth = find_morpho_market_spec("morpho-cbbtc-weth").expect("cbbtc-weth spec");
    let oracle_30_weth = U256::from(30u64) * U256::from(10u64).pow(U256::from(46u64));
    let weth_20_raw: u128 = 20_000_000_000_000_000_000;
    let weth_pos = MorphoPositionSnapshot {
        market_id: cbbtc_weth.market_id(),
        user,
        supply_shares: U256::ZERO,
        borrow_shares: weth_20_raw * 1_000_000,
        collateral: 100_000_000, // 1 cbBTC
    };
    let weth_mkt = MorphoMarketSnapshot {
        market_id: cbbtc_weth.market_id(),
        total_supply_assets: weth_20_raw * 2,
        total_supply_shares: weth_20_raw * 2_000_000,
        total_borrow_assets: weth_20_raw,
        total_borrow_shares: weth_20_raw * 1_000_000,
        last_update: 1_766_240_000,
        fee: 0,
    };
    let cbbtc_weth_snap = compute_morpho_position_read(
        &weth_pos,
        &weth_mkt,
        oracle_30_weth,
        3_000.0,
        cbbtc_weth,
        25_000_005,
        1_766_240_010,
    );
    assert!(cbbtc_weth_snap.has_active_debt);
    assert!((cbbtc_weth_snap.health_factor - 1.3725).abs() < 1e-4);
    assert!((cbbtc_weth_snap.collateral_usd - 90_000.0).abs() < 1.0);
    assert!((cbbtc_weth_snap.debt_usd - 60_000.0).abs() < 1.0);
    assert!((cbbtc_weth_snap.oracle_price - 90_000.0).abs() < 1.0);

    // 4) Zero borrow shares -> no active debt
    let zero_pos = MorphoPositionSnapshot {
        borrow_shares: 0,
        ..morpho_pos
    };
    let zero_snap = compute_morpho_position_read(
        &zero_pos,
        &morpho_mkt,
        oracle_100k,
        1.0,
        cbbtc_usdc,
        25_000_006,
        1_766_240_012,
    );
    assert!(!zero_snap.has_active_debt);
    assert!(zero_snap.health_factor.is_infinite());
}

#[tokio::test]
async fn test_commands_watch_zero_debt_status_stop_and_privacy_logs() {
    let path = temp_state_path("commands");
    let _ = std::fs::remove_file(&path);
    let state = Arc::new(Mutex::new(PersistedState::default()));
    let sender = RecordingSender::default();
    let reader = ScriptedReader::fixed(zero_debt_read(25_000_000, 1_766_240_000));

    // /start in KO
    let start_res = handle_incoming_message(
        &make_msg(101, Some("ko-KR"), "/start"),
        &state,
        &path,
        &reader,
        &sender,
        1_766_240_005,
    )
    .await
    .expect("/start ok");
    let start_reply = start_res.reply_sent.expect("reply");
    assert_text_hygiene(&start_reply);
    assert!(start_reply.contains("읽기 전용"));

    // /watch on zero-debt wallet in EN -> honest no-active-debt reply + hashed privacy log
    let watch_res = handle_incoming_message(
        &make_msg(
            101,
            Some("en"),
            &format!("/watch {WALLET_1} base morpho-cbbtc-usdc hf<1.15"),
        ),
        &state,
        &path,
        &reader,
        &sender,
        1_766_240_010,
    )
    .await
    .expect("/watch ok");
    let watch_reply = watch_res.reply_sent.expect("watch reply");
    assert_text_hygiene(&watch_reply);
    assert!(watch_reply.contains("Current HF: no active debt on Base Morpho yet"));

    let privacy_log = watch_res.privacy_log.expect("privacy log");
    let expected_hash = hash_wallet_id(WALLET_1).expect("hash");
    assert!(privacy_log.contains(&expected_hash));
    assert!(!privacy_log.to_lowercase().contains(&WALLET_1.to_lowercase()));

    // /status displays truncated address, no active debt, threshold, poll 300s
    let status_res = handle_incoming_message(
        &make_msg(101, Some("en"), "/status"),
        &state,
        &path,
        &reader,
        &sender,
        1_766_240_020,
    )
    .await
    .expect("/status ok");
    let status_reply = status_res.reply_sent.expect("status reply");
    assert_text_hygiene(&status_reply);
    assert!(status_reply.contains("Watching 1/5 positions:"));
    assert!(status_reply.contains("no active debt"));
    assert!(status_reply.contains("alert <1.15"));
    assert!(status_reply.contains("poll 300s"));

    // /stop removes persisted position immediately
    let stop_res = handle_incoming_message(
        &make_msg(101, Some("en"), "/stop"),
        &state,
        &path,
        &reader,
        &sender,
        1_766_240_030,
    )
    .await
    .expect("/stop ok");
    let stop_reply = stop_res.reply_sent.expect("stop reply");
    assert_text_hygiene(&stop_reply);
    assert!(stop_reply.contains("Stopped watching 1 position(s)"));

    let persisted = load_state(&path).expect("reload after /stop");
    assert!(persisted.positions.is_empty());

    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn test_monitor_loop_hysteresis_fail_closed_silent_stepdown_and_recovery() {
    let path = temp_state_path("monitor");
    let _ = std::fs::remove_file(&path);
    let state = Arc::new(Mutex::new(PersistedState::default()));
    let sender = RecordingSender::default();
    let engine = TelegramAlertEngine::default();

    // Register active position at Safe HF 1.60 with custom threshold hf<1.15
    let init_reader = ScriptedReader::fixed(active_read(1.60, 1_000, 10_000, 95_000.0));
    let watch_out = handle_incoming_message(
        &make_msg(
            500,
            Some("en"),
            &format!("/watch {WALLET_1} base morpho-cbbtc-usdc hf<1.15"),
        ),
        &state,
        &path,
        &init_reader,
        &sender,
        10_005,
    )
    .await
    .expect("watch");
    assert!(watch_out
        .reply_sent
        .expect("reply")
        .contains("Current HF 1.60"));

    // Scripted sequence of reads:
    // 1) HF 1.20 -> above custom threshold 1.15 -> Safe (no alert), poll drops to 60s
    // 2) Stale block (>120s old) at HF 1.04 -> Fail-Closed Guard #2 blocks, 0 alerts
    // 3) 3 consecutive RPC failures -> Fail-Closed Guard #4 holds state, 0 alerts
    // 4) Poll 1 at HF 1.12 (< 1.15) -> PendingDebounce (1/2), 0 alerts, poll 15s
    // 5) Poll 2 at HF 1.12 (< 1.15) -> SendAlert (Urgent tier), 1 HTML alert with 1 button
    // 6) HF drops to 1.05 (< 1.07) -> SendAlert (Critical, 1-poll debounce), 2nd HTML alert
    // 7) 2 polls at HF 1.14 (between critical_recover 1.13 and watch_recover 1.22) -> SilentStepDown, 0 alerts
    // 8) 2 polls at HF 1.35 (>= watch_recover 1.22) -> SendRecovery, 1 plain recovery message
    let monitor_reader = ScriptedReader::scripted(
        vec![
            Ok(active_read(1.20, 1_010, 10_305, 94_000.0)),
            Ok(active_read(1.04, 1_011, 10_100, 94_000.0)), // stale: 10_400 - 10_100 = 300s > 120s
            Err(RpcError::Transport("rpc timeout 1".to_string())),
            Err(RpcError::Transport("rpc timeout 2".to_string())),
            Err(RpcError::Transport("rpc timeout 3".to_string())),
            Ok(active_read(1.12, 1_020, 10_595, 92_000.0)),
            Ok(active_read(1.12, 1_025, 10_615, 91_900.0)),
            Ok(active_read(1.05, 1_030, 10_635, 88_000.0)),
            Ok(active_read(1.14, 1_035, 10_655, 93_000.0)),
            Ok(active_read(1.14, 1_040, 10_675, 93_100.0)),
            Ok(active_read(1.35, 1_050, 10_750, 96_000.0)),
            Ok(active_read(1.36, 1_060, 10_820, 96_200.0)),
        ],
        active_read(1.36, 1_070, 10_900, 96_200.0),
    );

    let poll_times = [
        10_310, // 1) HF 1.20 -> next_poll 60s
        10_400, // 2) stale block blocked
        10_460, // 3a) rpc err 1
        10_520, // 3b) rpc err 2
        10_580, // 3c) rpc err 3
        10_600, // 4) HF 1.12 debounce 1/2 -> next_poll 15s
        10_620, // 5) HF 1.12 -> SendAlert (Urgent)
        10_640, // 6) HF 1.05 -> SendAlert (Critical)
        10_660, // 7a) HF 1.14 -> step-down 1/2
        10_680, // 7b) HF 1.14 -> SilentStepDown (0 msgs)
        10_760, // 8a) HF 1.35 -> recovery 1/2
        10_830, // 8b) HF 1.36 -> SendRecovery (1 msg)
    ];

    let mut all_logs = Vec::new();
    for now_ts in poll_times {
        // Force due if needed for scripted test step
        {
            let mut st = state.lock().await;
            st.positions[0].next_poll_due_ts = now_ts;
        }
        let step_logs =
            poll_due_positions_once(&state, &path, &engine, &monitor_reader, &sender, now_ts).await;
        all_logs.extend(step_logs);
    }

    // Verify zero raw wallet address in ALL monitoring logs
    for log in &all_logs {
        assert!(
            !log.to_lowercase().contains(&WALLET_1.to_lowercase()),
            "raw wallet leaked in log: {log}"
        );
    }

    let html_alerts = sender.html_alerts.lock().await;
    assert_eq!(html_alerts.len(), 2, "expected 2 HTML alerts (Urgent + Critical)");
    assert_eq!(html_alerts[0].parse_mode, "HTML");
    assert!(html_alerts[0].disable_web_page_preview);
    assert_eq!(html_alerts[0].reply_markup.inline_keyboard.len(), 1);
    assert_eq!(html_alerts[0].reply_markup.inline_keyboard[0].len(), 1);
    assert_text_hygiene(&html_alerts[0].text);
    assert_text_hygiene(&html_alerts[1].text);

    // Plain messages: 1 watch confirmation + 1 recovery message
    let plain_msgs = sender.plain_messages.lock().await;
    assert_eq!(plain_msgs.len(), 2, "expected watch confirmation + 1 recovery message");
    assert!(plain_msgs[1].1.contains("HF back to 1.36"));
    assert_text_hygiene(&plain_msgs[1].1);

    let final_state = state.lock().await;
    assert_eq!(final_state.positions[0].alert_state.active_tier, AlertTier::Safe);
    assert_eq!(final_state.alerts_sent, 3); // 2 HTML alerts + 1 recovery
    assert_eq!(final_state.false_alerts_blocked, 4); // 1 stale + 3 RPC failures

    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_morpho_zero_loan_oracle_price_fails_closed_without_dollar_one_fallback() {
    let user: Address = WALLET_1.parse().expect("valid addr");
    let cbbtc_weth = find_morpho_market_spec("morpho-cbbtc-weth").expect("cbbtc-weth spec");
    let oracle_30_weth = U256::from(30u64) * U256::from(10u64).pow(U256::from(46u64));
    let weth_20_raw: u128 = 20_000_000_000_000_000_000;
    let weth_pos = MorphoPositionSnapshot {
        market_id: cbbtc_weth.market_id(),
        user,
        supply_shares: U256::ZERO,
        borrow_shares: weth_20_raw * 1_000_000,
        collateral: 100_000_000,
    };
    let weth_mkt = MorphoMarketSnapshot {
        market_id: cbbtc_weth.market_id(),
        total_supply_assets: weth_20_raw * 2,
        total_supply_shares: weth_20_raw * 2_000_000,
        total_borrow_assets: weth_20_raw,
        total_borrow_shares: weth_20_raw * 1_000_000,
        last_update: 1_766_240_000,
        fee: 0,
    };

    for invalid_loan_usd in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        let snap = compute_morpho_position_read(
            &weth_pos,
            &weth_mkt,
            oracle_30_weth,
            invalid_loan_usd,
            cbbtc_weth,
            25_000_010,
            1_766_240_020,
        );
        // Zero / invalid loan oracle price must NEVER fall back to $1.0.
        assert_eq!(snap.oracle_price, 0.0);
        assert_eq!(snap.collateral_usd, 0.0);
        assert_eq!(snap.debt_usd, 0.0);
        assert!(snap.has_active_debt);

        // Feeding into TelegramAlertEngine triggers Fail-Closed Guard #1 (zero alerts).
        let engine = TelegramAlertEngine::default();
        let mut alert_state = PositionAlertState::new(AlertProfile::EModeHighLltv);
        let decision = engine.evaluate(
            &mut alert_state,
            &AlertPollSample {
                hf: snap.health_factor,
                collateral_usd: snap.collateral_usd,
                debt_usd: snap.debt_usd,
                oracle_price: snap.oracle_price,
                block_number: snap.block_number,
                block_timestamp: snap.block_timestamp,
                now_ts: 1_766_240_025,
                secondary_oracle_price: None,
            },
            None,
        );
        assert!(matches!(
            decision,
            AlertDecision::BlockedInvalidMetrics {
                reason: InvalidMetricReason::ZeroOrInvalidDebt
            }
        ));
    }
}

#[tokio::test]
async fn test_full_repayment_transitions_cleanly_to_300s_without_false_alert_inflation() {
    let path = temp_state_path("full-repay");
    let _ = std::fs::remove_file(&path);
    let state = Arc::new(Mutex::new(PersistedState::default()));
    let sender = RecordingSender::default();
    let engine = TelegramAlertEngine::default();

    // Register an active-debt position near Urgent (HF 1.12 -> 15s polling).
    let init_reader = ScriptedReader::fixed(active_read(1.12, 2_000, 20_000, 95_000.0));
    handle_incoming_message(
        &make_msg(
            700,
            Some("en"),
            &format!("/watch {WALLET_1} base morpho-cbbtc-usdc hf<1.15"),
        ),
        &state,
        &path,
        &init_reader,
        &sender,
        20_005,
    )
    .await
    .expect("watch");

    {
        let st = state.lock().await;
        assert!(st.positions[0].has_active_debt);
        assert_eq!(st.positions[0].next_poll_interval_sec, 15);
        assert_eq!(st.false_alerts_blocked, 0);
    }

    // User fully repays debt on a fresh block with valid oracle price.
    let repaid_reader = ScriptedReader::fixed(zero_debt_read(2_005, 20_018));
    {
        let mut st = state.lock().await;
        st.positions[0].next_poll_due_ts = 20_020;
    }
    let logs = poll_due_positions_once(&state, &path, &engine, &repaid_reader, &sender, 20_020).await;

    let final_state = state.lock().await;
    assert!(!final_state.positions[0].has_active_debt);
    assert_eq!(final_state.positions[0].last_hf, None);
    assert_eq!(final_state.positions[0].next_poll_interval_sec, 300);
    assert_eq!(final_state.positions[0].next_poll_due_ts, 20_320);
    assert_eq!(final_state.positions[0].alert_state.active_tier, AlertTier::Safe);
    assert_eq!(final_state.false_alerts_blocked, 0);
    assert_eq!(final_state.alerts_sent, 0);
    assert!(sender.html_alerts.lock().await.is_empty());
    assert!(logs.iter().any(|l| l.contains("event=position_repaid")));

    let _ = std::fs::remove_file(&path);
}

#[test]
fn test_custom_threshold_higher_than_default_switches_to_60s_poll_cadence() {
    // Standard default near_watch_hf is 1.50 (watch_enter 1.25, margin 0.25).
    // With custom threshold 1.80, near_watch_hf becomes 2.05.
    assert_eq!(
        recommended_poll_interval_sec_with_custom(1.95, AlertProfile::Standard, None),
        300
    );
    assert_eq!(
        recommended_poll_interval_sec_with_custom(1.95, AlertProfile::Standard, Some(1.80)),
        60
    );
    assert_eq!(
        recommended_poll_interval_sec_with_custom(2.10, AlertProfile::Standard, Some(1.80)),
        300
    );

    // Engine evaluation also returns next_poll_sec = 60 when approaching higher custom threshold.
    let engine = TelegramAlertEngine::default();
    let mut alert_state = PositionAlertState::new(AlertProfile::Standard);
    let dec = engine.evaluate(
        &mut alert_state,
        &AlertPollSample {
            hf: 1.95,
            collateral_usd: 10_000.0,
            debt_usd: 4_410.0,
            oracle_price: 95_000.0,
            block_number: 3_000,
            block_timestamp: 30_000,
            now_ts: 30_005,
            secondary_oracle_price: None,
        },
        Some(1.80),
    );
    assert_eq!(dec, AlertDecision::NoAlertSafe { next_poll_sec: 60 });

    // E-Mode default near_watch_hf is 1.20 (watch_enter 1.10, margin 0.10).
    // With custom threshold 1.30, near_watch_hf becomes 1.40.
    assert_eq!(
        recommended_poll_interval_sec_with_custom(1.35, AlertProfile::EModeHighLltv, None),
        300
    );
    assert_eq!(
        recommended_poll_interval_sec_with_custom(1.35, AlertProfile::EModeHighLltv, Some(1.30)),
        60
    );
    assert_eq!(
        recommended_poll_interval_sec_with_custom(1.45, AlertProfile::EModeHighLltv, Some(1.30)),
        300
    );
}

#[tokio::test]
async fn test_failed_send_is_not_counted_and_is_retried_on_next_poll() {
    let path = temp_state_path("send-retry");
    let _ = std::fs::remove_file(&path);
    let state = Arc::new(Mutex::new(PersistedState::default()));
    let sender = RecordingSender::default();
    let engine = TelegramAlertEngine::default();

    handle_incoming_message(
        &make_msg(900, Some("en"), &format!("/watch {WALLET_1} base morpho-cbbtc-usdc")),
        &state,
        &path,
        &ScriptedReader::fixed(active_read(1.60, 1_000, 30_000, 95_000.0)),
        &sender,
        30_000,
    )
    .await
    .expect("watch");

    // (now, HF, Telegram offline?, alerts_sent afterwards)
    let steps = [
        (30_300, 1.05, true, 0),  // Critical alert, send fails
        (30_315, 1.05, false, 1), // same alert goes out on the next poll
        (30_330, 1.05, false, 1), // delivered now, so the cooldown applies
        (30_400, 1.40, false, 1), // recovery 1/2
        (30_460, 1.40, true, 1),  // recovery message, send fails
        (30_520, 1.40, false, 2), // recovery message goes out on the next poll
    ];
    for (block, (now_ts, hf, offline, expected_sent)) in (2_000..).zip(steps) {
        sender.offline.store(offline, Ordering::SeqCst);
        let reader = ScriptedReader::fixed(active_read(hf, block, now_ts, 90_000.0));
        let logs = poll_due_positions_once(&state, &path, &engine, &reader, &sender, now_ts).await;

        assert_eq!(state.lock().await.alerts_sent, expected_sent, "at {now_ts}");
        let saved = load_state(&path).expect("load saved state");
        assert_eq!(saved.alerts_sent, expected_sent, "saved state at {now_ts}");
        let logged_error = logs.iter().any(|l| l.contains("event=telegram_send_error"));
        let logged_sent = logs.iter().any(|l| l.contains("_sent wallet_id="));
        assert_eq!(logged_error, offline, "at {now_ts}: {logs:?}");
        assert!(!(offline && logged_sent), "at {now_ts}: {logs:?}");
    }

    assert_eq!(sender.html_alerts.lock().await.len(), 1);
    assert_eq!(sender.plain_messages.lock().await.len(), 2); // watch reply + recovery

    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn test_stopped_monitor_ends_the_process_with_an_error() {
    let never = std::future::pending::<()>;

    let panicking = tokio::spawn(async { panic!("synthetic monitor panic") });
    let reason = run_until_stopped(panicking, never(), never()).await;
    assert_eq!(reason, StopReason::MonitorStopped { panicked: true });
    assert_eq!(reason.exit_code(), 1);

    let returning = tokio::spawn(async {});
    let reason = run_until_stopped(returning, never(), never()).await;
    assert_eq!(reason, StopReason::MonitorStopped { panicked: false });
    assert_eq!(reason.exit_code(), 1);

    let reason = run_until_stopped(tokio::spawn(never()), never(), async {}).await;
    assert_eq!(reason, StopReason::ShutdownSignal);
    assert_eq!(reason.exit_code(), 0);
}

#[test]
fn test_utc_timestamp_format() {
    assert_eq!(format_utc_timestamp(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_utc_timestamp(1_709_210_096), "2024-02-29T12:34:56Z");
    assert_eq!(format_utc_timestamp(1_798_761_599), "2026-12-31T23:59:59Z");
}
