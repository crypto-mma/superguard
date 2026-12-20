use serde::Serialize;

use superguard_keeper::telegram_alert::{
    AlertDecision, AlertPollSample, AlertProfile, PositionAlertState, TelegramAlertConfig,
};
use superguard_keeper::telegram_format::{
    format_alert_message, format_recovery_message, format_watch_confirmation, parse_bot_command,
    AlertLang, AlertMessageParams, PrivacyKpiSnapshot, PrivacyKpiTracker,
    TelegramSendMessagePayload,
};

#[derive(Debug, Serialize)]
struct DryRunStep {
    scenario: &'static str,
    decision: AlertDecision,
    #[serde(skip_serializing_if = "Option::is_none")]
    telegram_payload: Option<TelegramSendMessagePayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    recovery_text: Option<String>,
}

#[derive(Debug, Serialize)]
struct DryRunReport {
    mode: &'static str,
    network_calls: u32,
    watch_command_parsed: String,
    watch_confirm_en: String,
    watch_confirm_ko: String,
    steps: Vec<DryRunStep>,
    privacy_kpis: PrivacyKpiSnapshot,
}

fn main() {
    let config = TelegramAlertConfig::default();
    let mut kpis = PrivacyKpiTracker::new();

    let base_wallet = "0xAb1234567890abcdef1234567890abcdef129F3c";
    let ink_wallet = "0x7711223344556677889900aabbccddeeff112233";

    let cmd = parse_bot_command(
        "/watch 0xAb1234567890abcdef1234567890abcdef129F3c base morpho-cbbtc-usdc hf<1.15",
    )
    .expect("valid sample /watch command");
    kpis.register_watch(base_wallet).expect("hash base wallet");
    kpis.register_watch(ink_wallet).expect("hash ink wallet");

    let watch_confirm_en =
        format_watch_confirmation(base_wallet, "morpho-cbbtc-usdc", 1.15, 1.21, AlertLang::En)
            .expect("en confirmation");
    let watch_confirm_ko =
        format_watch_confirmation(base_wallet, "morpho-cbbtc-usdc", 1.15, 1.21, AlertLang::Ko)
            .expect("ko confirmation");

    let mut steps = Vec::new();

    // 1) Base Morpho Blue cbBTC/USDC: Watch -> Urgent escalation + Fail-Closed stale block + Recovery
    let mut base_state = PositionAlertState::new(AlertProfile::Standard);

    // Warm up oracle baseline at Safe HF 1.38
    let _ = base_state.evaluate_poll(
        &AlertPollSample {
            hf: 1.38,
            collateral_usd: 10_000.0,
            debt_usd: 6_230.0,
            oracle_price: 95_000.0,
            block_number: 25_000_000,
            block_timestamp: 1_766_239_200,
            now_ts: 1_766_239_205,
            secondary_oracle_price: None,
        },
        &config,
    );

    // Fail-Closed guard #2: stale block (> 120s old) is blocked before any alert
    let stale_dec = base_state.evaluate_poll(
        &AlertPollSample {
            hf: 1.04,
            collateral_usd: 10_000.0,
            debt_usd: 8_269.0,
            oracle_price: 95_000.0,
            block_number: 25_000_001,
            block_timestamp: 1_766_239_000,
            now_ts: 1_766_239_250,
            secondary_oracle_price: None,
        },
        &config,
    );
    if stale_dec.is_blocked_false_alert() {
        kpis.record_false_alert_blocked();
    }
    steps.push(DryRunStep {
        scenario: "base_morpho_stale_block_blocked",
        decision: stale_dec,
        telegram_payload: None,
        recovery_text: None,
    });

    // Fail-Closed guard #3: >35% oracle price spike within 15s held for cross-check
    let spike_dec = base_state.evaluate_poll(
        &AlertPollSample {
            hf: 1.04,
            collateral_usd: 5_500.0,
            debt_usd: 7_680.0,
            oracle_price: 55_000.0,
            block_number: 25_000_002,
            block_timestamp: 1_766_239_212,
            now_ts: 1_766_239_215,
            secondary_oracle_price: None,
        },
        &config,
    );
    if spike_dec.is_blocked_false_alert() {
        kpis.record_false_alert_blocked();
    }
    steps.push(DryRunStep {
        scenario: "base_morpho_oracle_spike_held",
        decision: spike_dec,
        telegram_payload: None,
        recovery_text: None,
    });

    // 2 consecutive qualifying Urgent polls (HF 1.12 < 1.15) -> emit EN Telegram sendMessage JSON
    let _ = base_state.evaluate_poll(
        &AlertPollSample {
            hf: 1.12,
            collateral_usd: 10_000.0,
            debt_usd: 7_680.0,
            oracle_price: 92_000.0,
            block_number: 25_000_010,
            block_timestamp: 1_766_239_490,
            now_ts: 1_766_239_500,
            secondary_oracle_price: None,
        },
        &config,
    );
    let urgent_dec = base_state.evaluate_poll(
        &AlertPollSample {
            hf: 1.12,
            collateral_usd: 10_000.0,
            debt_usd: 7_680.0,
            oracle_price: 91_800.0,
            block_number: 25_000_018,
            block_timestamp: 1_766_239_510,
            now_ts: 1_766_239_515,
            secondary_oracle_price: None,
        },
        &config,
    );
    let base_payload = if let AlertDecision::SendAlert {
        tier,
        threshold_hf,
        current_hf,
        ..
    } = urgent_dec
    {
        kpis.record_alert_sent();
        Some(
            format_alert_message(
                &AlertMessageParams {
                    chat_id: "dryrun-chat-base".to_string(),
                    wallet_address: base_wallet.to_string(),
                    market_slug: "morpho-cbbtc-usdc".to_string(),
                    tier,
                    current_hf,
                    threshold_hf,
                    collateral_usd: 10_000.0,
                    debt_usd: 7_680.0,
                    target_hf: 1.45,
                    alert_at_utc: "14:05".to_string(),
                    defense_override: None,
                },
                AlertLang::En,
            )
            .expect("format base alert"),
        )
    } else {
        None
    };
    steps.push(DryRunStep {
        scenario: "base_morpho_cbbtc_usdc_alert_en",
        decision: urgent_dec,
        telegram_payload: base_payload,
        recovery_text: None,
    });

    // 2 consecutive recovery polls above 1.22 -> emit 1 Recovery message and reset to Safe
    let _ = base_state.evaluate_poll(
        &AlertPollSample {
            hf: 1.32,
            collateral_usd: 10_000.0,
            debt_usd: 6_515.0,
            oracle_price: 94_000.0,
            block_number: 25_000_100,
            block_timestamp: 1_766_240_100,
            now_ts: 1_766_240_110,
            secondary_oracle_price: None,
        },
        &config,
    );
    let rec_dec = base_state.evaluate_poll(
        &AlertPollSample {
            hf: 1.32,
            collateral_usd: 10_000.0,
            debt_usd: 6_515.0,
            oracle_price: 94_200.0,
            block_number: 25_000_110,
            block_timestamp: 1_766_240_160,
            now_ts: 1_766_240_170,
            secondary_oracle_price: None,
        },
        &config,
    );
    let rec_text = if let AlertDecision::SendRecovery {
        reset_level,
        current_hf,
        ..
    } = rec_dec
    {
        kpis.record_alert_sent();
        Some(
            format_recovery_message("morpho-cbbtc-usdc", current_hf, reset_level, AlertLang::En)
                .expect("recovery text"),
        )
    } else {
        None
    };
    steps.push(DryRunStep {
        scenario: "base_morpho_recovery_en",
        decision: rec_dec,
        telegram_payload: None,
        recovery_text: rec_text,
    });

    // 2) Ink Tydro kBTC/USDC: Watch (2 polls) -> immediate Critical escalation (1 poll) -> KO JSON
    let mut ink_state = PositionAlertState::new(AlertProfile::Standard);
    let _ = ink_state.evaluate_poll(
        &AlertPollSample {
            hf: 1.21,
            collateral_usd: 10_000.0,
            debt_usd: 7_200.0,
            oracle_price: 95_000.0,
            block_number: 9_100_000,
            block_timestamp: 1_766_240_200,
            now_ts: 1_766_240_205,
            secondary_oracle_price: None,
        },
        &config,
    );
    let ink_watch = ink_state.evaluate_poll(
        &AlertPollSample {
            hf: 1.21,
            collateral_usd: 10_000.0,
            debt_usd: 7_200.0,
            oracle_price: 94_900.0,
            block_number: 9_100_010,
            block_timestamp: 1_766_240_260,
            now_ts: 1_766_240_265,
            secondary_oracle_price: None,
        },
        &config,
    );
    let ink_payload_ko = if let AlertDecision::SendAlert {
        tier,
        threshold_hf,
        current_hf,
        ..
    } = ink_watch
    {
        kpis.record_alert_sent();
        Some(
            format_alert_message(
                &AlertMessageParams {
                    chat_id: "dryrun-chat-ink".to_string(),
                    wallet_address: ink_wallet.to_string(),
                    market_slug: "tydro-kbtc-usdc".to_string(),
                    tier,
                    current_hf,
                    threshold_hf,
                    collateral_usd: 10_000.0,
                    debt_usd: 7_200.0,
                    target_hf: 1.45,
                    alert_at_utc: "14:15".to_string(),
                    defense_override: None,
                },
                AlertLang::Ko,
            )
            .expect("format ink alert ko"),
        )
    } else {
        None
    };
    steps.push(DryRunStep {
        scenario: "ink_tydro_kbtc_usdc_watch_ko",
        decision: ink_watch,
        telegram_payload: ink_payload_ko,
        recovery_text: None,
    });

    // Fail-Closed guard #1: zero debt sentinel blocked
    let zero_debt_dec = ink_state.evaluate_poll(
        &AlertPollSample {
            hf: f64::INFINITY,
            collateral_usd: 10_000.0,
            debt_usd: 0.0,
            oracle_price: 94_900.0,
            block_number: 9_100_020,
            block_timestamp: 1_766_240_300,
            now_ts: 1_766_240_305,
            secondary_oracle_price: None,
        },
        &config,
    );
    if zero_debt_dec.is_blocked_false_alert() {
        kpis.record_false_alert_blocked();
    }
    steps.push(DryRunStep {
        scenario: "ink_tydro_zero_debt_blocked",
        decision: zero_debt_dec,
        telegram_payload: None,
        recovery_text: None,
    });

    let report = DryRunReport {
        mode: "dryrun-read-only",
        network_calls: 0,
        watch_command_parsed: format!("{cmd:?}"),
        watch_confirm_en,
        watch_confirm_ko,
        steps,
        privacy_kpis: kpis.snapshot(),
    };

    let json = serde_json::to_string_pretty(&report).expect("serialize dryrun report");
    println!("{json}");
}
