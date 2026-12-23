use std::collections::HashSet;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use alloy::primitives::Address;
use alloy::transports::http::reqwest;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::config::{
    ChainId, BASE_MORPHO_BLUE, INK_TYDRO_POOL,
};
use crate::rpc::{OnChainPositionRead, ReadOnlyRpcClient, RpcError};
use crate::telegram_alert::{
    recommended_poll_interval_sec_with_custom, AlertDecision, AlertPollSample, AlertThresholds,
    PositionAlertState, TelegramAlertEngine,
};
use crate::telegram_format::{
    find_alert_market, format_alert_message, format_recovery_message, format_watch_confirmation,
    hash_wallet_id, parse_telegram_command, truncate_address, AlertLang, AlertMessageParams,
    BotCommand, PrivacyKpiSnapshot, TelegramFormatError, TelegramSendMessagePayload, MIDDLE_DOT,
};

pub const DEFAULT_STATE_PATH: &str = "./superguard-tg-state.json";
pub const MAX_POSITIONS_PER_CHAT: usize = 5;
pub const REDACTED_TOKEN: &str = "[REDACTED]";
pub const TELEGRAM_LONG_POLL_TIMEOUT_SEC: u64 = 25;
/// Upper bound for one on-chain position read, so a stalled RPC cannot freeze the bot.
pub const POSITION_READ_TIMEOUT_SEC: u64 = 30;
pub const TELEGRAM_API_BASE_URL: &str = "https://api.telegram.org";

/// Errors emitted by the read-only Telegram runner.
#[derive(Debug, Error)]
pub enum RunnerError {
    #[error("missing or empty TELEGRAM_BOT_TOKEN environment variable (set TELEGRAM_BOT_TOKEN for live mode, or run with --self-check)")]
    MissingBotToken,
    #[error("state I/O error: {0}")]
    StateIo(String),
    #[error("state JSON error: {0}")]
    StateJson(String),
    #[error("read-only RPC check failed: {0}")]
    Rpc(String),
    #[error("self-check assertion failed: {0}")]
    SelfCheckFailed(String),
}

/// Wrapper around the Telegram bot token that redacts on `Debug` and `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretToken(String);

impl SecretToken {
    pub fn new(raw: impl Into<String>) -> Result<Self, RunnerError> {
        let trimmed = raw.into().trim().to_string();
        if trimmed.is_empty() {
            return Err(RunnerError::MissingBotToken);
        }
        Ok(Self(trimmed))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED_TOKEN)
    }
}

impl fmt::Display for SecretToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(REDACTED_TOKEN)
    }
}

/// Load `TELEGRAM_BOT_TOKEN` strictly from process environment (never from disk files).
pub fn load_bot_token_from_env() -> Result<SecretToken, RunnerError> {
    let raw = std::env::var("TELEGRAM_BOT_TOKEN").map_err(|_| RunnerError::MissingBotToken)?;
    SecretToken::new(raw)
}

/// Resolve state persistence path from `SUPERGUARD_STATE_PATH` or default `./superguard-tg-state.json`.
pub fn resolve_state_path() -> PathBuf {
    std::env::var("SUPERGUARD_STATE_PATH")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_STATE_PATH))
}

/// Redact any occurrence of `token` (plain or URL-encoded) and any `bot<digits>:<secret>`
/// Telegram Bot API URL segment from arbitrary strings.
pub fn redact_secret(input: &str, token: &str) -> String {
    let mut out = input.to_string();
    let trimmed = token.trim();
    if !trimmed.is_empty() {
        out = out.replace(trimmed, REDACTED_TOKEN);
        let url_encoded_lower = trimmed.replace(':', "%3a");
        if url_encoded_lower != trimmed {
            out = out.replace(&url_encoded_lower, REDACTED_TOKEN);
        }
        let url_encoded_upper = trimmed.replace(':', "%3A");
        if url_encoded_upper != trimmed {
            out = out.replace(&url_encoded_upper, REDACTED_TOKEN);
        }
    }
    redact_telegram_bot_url_segments(&out)
}

fn redact_telegram_bot_url_segments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut result = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        if i + 3 < bytes.len()
            && &bytes[i..i + 3] == b"bot"
            && bytes[i + 3].is_ascii_digit()
        {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            let sep_len = if j < bytes.len() && bytes[j] == b':' {
                1
            } else if j + 3 <= bytes.len()
                && bytes[j] == b'%'
                && bytes[j + 1] == b'3'
                && (bytes[j + 2] == b'A' || bytes[j + 2] == b'a')
            {
                3
            } else {
                0
            };
            if sep_len > 0 && j + sep_len < bytes.len() {
                let mut k = j + sep_len;
                while k < bytes.len()
                    && (bytes[k].is_ascii_alphanumeric()
                        || bytes[k] == b'_'
                        || bytes[k] == b'-')
                {
                    k += 1;
                }
                if k > j + sep_len {
                    result.push_str("bot");
                    result.push_str(REDACTED_TOKEN);
                    i = k;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap_or('\0');
        result.push(ch);
        i += ch.len_utf8();
    }

    result
}

/// Format an arbitrary error display string with all bot token substrings redacted.
pub fn sanitize_telegram_error(err: &dyn fmt::Display, token: &str) -> String {
    redact_secret(&err.to_string(), token)
}

/// Detect user language from Telegram `message.from.language_code`.
pub fn detect_lang(language_code: Option<&str>) -> AlertLang {
    match language_code {
        Some(code) if code.trim().to_ascii_lowercase().starts_with("ko") => AlertLang::Ko,
        _ => AlertLang::En,
    }
}

/// Format Unix timestamp (seconds) as strict 24-hour UTC `HH:MM`.
pub fn format_utc_hhmm(unix_ts: u64) -> String {
    let secs_in_day = unix_ts % 86_400;
    let hour = secs_in_day / 3_600;
    let minute = (secs_in_day % 3_600) / 60;
    format!("{hour:02}:{minute:02}")
}

/// Format Unix timestamp (seconds) as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn format_utc_timestamp(unix_ts: u64) -> String {
    // Civil-from-days conversion on a March-based year.
    let shifted_days = unix_ts / 86_400 + 719_468;
    let era = shifted_days / 146_097;
    let day_of_era = shifted_days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 { march_month + 3 } else { march_month - 9 };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{}:{:02}Z",
        format_utc_hhmm(unix_ts),
        unix_ts % 60
    )
}

/// Print one timestamped event line to stdout.
pub fn log_event(line: &str) {
    println!("ts={} {line}", format_utc_timestamp(current_unix_ts()));
}

/// Command-line options of `tg_alert_bot`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliOptions {
    pub self_check: bool,
    pub state_file: Option<PathBuf>,
}

/// Parse `tg_alert_bot` arguments (without the program name), rejecting anything unknown.
pub fn parse_cli_options(args: impl IntoIterator<Item = String>) -> Result<CliOptions, String> {
    let mut options = CliOptions::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--self-check" => options.self_check = true,
            "--state-file" => match args.next() {
                Some(path) if !path.is_empty() && !path.starts_with("--") => {
                    options.state_file = Some(PathBuf::from(path));
                }
                _ => return Err("--state-file needs a path".to_string()),
            },
            _ => {
                return Err(format!(
                    "unknown option '{arg}' (supported: --self-check, --state-file <path>)"
                ))
            }
        }
    }
    Ok(options)
}

/// Why the live bot stopped running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The monitor task returned or panicked, so no alert could be sent any more.
    MonitorStopped { panicked: bool },
    UpdatesStopped,
    ShutdownSignal,
}

impl StopReason {
    pub const fn exit_code(self) -> i32 {
        match self {
            Self::ShutdownSignal => 0,
            Self::MonitorStopped { .. } | Self::UpdatesStopped => 1,
        }
    }
}

/// Run until the monitor task ends, the update loop ends, or a shutdown signal arrives.
pub async fn run_until_stopped(
    monitor: JoinHandle<()>,
    updates: impl Future<Output = ()>,
    shutdown: impl Future<Output = ()>,
) -> StopReason {
    tokio::select! {
        result = monitor => StopReason::MonitorStopped { panicked: result.is_err() },
        () = updates => StopReason::UpdatesStopped,
        () = shutdown => StopReason::ShutdownSignal,
    }
}

/// Current Unix wall-clock timestamp in seconds.
pub fn current_unix_ts() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

/// Single watched position persisted locally for the read-only monitor loop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WatchedPosition {
    pub chat_id: i64,
    pub wallet_address: String,
    pub wallet_hash: String,
    pub chain: ChainId,
    pub market_slug: String,
    pub custom_threshold_hf: Option<f64>,
    pub lang: AlertLang,
    pub alert_state: PositionAlertState,
    pub last_hf: Option<f64>,
    pub has_active_debt: bool,
    pub last_poll_ts: Option<u64>,
    pub next_poll_due_ts: u64,
    pub next_poll_interval_sec: u64,
}

impl WatchedPosition {
    pub fn effective_threshold_hf(&self) -> f64 {
        if let Some(custom) = self.custom_threshold_hf {
            return custom;
        }
        AlertThresholds::for_profile(self.alert_state.profile).watch_enter
    }

    pub fn matches_key(
        &self,
        chat_id: i64,
        wallet_address: &str,
        chain: ChainId,
        market_slug: &str,
    ) -> bool {
        self.chat_id == chat_id
            && self.chain == chain
            && self.market_slug.eq_ignore_ascii_case(market_slug)
            && self.wallet_address.eq_ignore_ascii_case(wallet_address.trim())
    }
}

/// Outcome of inserting or updating a watched position for a chat.
#[derive(Debug, Clone, PartialEq)]
pub enum UpsertWatchOutcome {
    Added {
        wallet_hash: String,
        count_for_chat: usize,
    },
    Updated {
        wallet_hash: String,
        count_for_chat: usize,
    },
    CapReached {
        max: usize,
    },
}

/// Local JSON persisted state (`superguard-tg-state.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedState {
    pub version: u32,
    pub last_update_id: Option<i64>,
    pub positions: Vec<WatchedPosition>,
    pub alerts_sent: u64,
    pub false_alerts_blocked: u64,
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            version: 1,
            last_update_id: None,
            positions: Vec::new(),
            alerts_sent: 0,
            false_alerts_blocked: 0,
        }
    }
}

impl PersistedState {
    pub fn count_for_chat(&self, chat_id: i64) -> usize {
        self.positions
            .iter()
            .filter(|p| p.chat_id == chat_id)
            .count()
    }

    pub fn has_watch_key(
        &self,
        chat_id: i64,
        wallet_address: &str,
        chain: ChainId,
        market_slug: &str,
    ) -> bool {
        self.positions
            .iter()
            .any(|p| p.matches_key(chat_id, wallet_address, chain, market_slug))
    }

    pub fn can_accept_watch(
        &self,
        chat_id: i64,
        wallet_address: &str,
        chain: ChainId,
        market_slug: &str,
    ) -> bool {
        self.has_watch_key(chat_id, wallet_address, chain, market_slug)
            || self.count_for_chat(chat_id) < MAX_POSITIONS_PER_CHAT
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_watch(
        &mut self,
        chat_id: i64,
        wallet_address: &str,
        chain: ChainId,
        market_slug: &str,
        custom_threshold_hf: Option<f64>,
        lang: AlertLang,
        initial_read: &OnChainPositionRead,
        now_ts: u64,
    ) -> Result<UpsertWatchOutcome, TelegramFormatError> {
        let meta = find_alert_market(market_slug)
            .ok_or_else(|| TelegramFormatError::UnknownMarket(market_slug.to_string()))?;
        let wallet_hash = hash_wallet_id(wallet_address)?;

        let (last_hf, next_poll_interval_sec) = if initial_read.has_active_debt
            && initial_read.health_factor.is_finite()
        {
            (
                Some(initial_read.health_factor),
                recommended_poll_interval_sec_with_custom(
                    initial_read.health_factor,
                    meta.profile,
                    custom_threshold_hf,
                ),
            )
        } else {
            (None, 300)
        };

        if let Some(existing) = self
            .positions
            .iter_mut()
            .find(|p| p.matches_key(chat_id, wallet_address, chain, meta.slug))
        {
            existing.custom_threshold_hf = custom_threshold_hf;
            existing.lang = lang;
            existing.last_hf = last_hf;
            existing.has_active_debt = initial_read.has_active_debt;
            existing.last_poll_ts = Some(now_ts);
            existing.next_poll_interval_sec = next_poll_interval_sec;
            existing.next_poll_due_ts = now_ts.saturating_add(next_poll_interval_sec);
            let count_for_chat = self.count_for_chat(chat_id);
            return Ok(UpsertWatchOutcome::Updated {
                wallet_hash,
                count_for_chat,
            });
        }

        if self.count_for_chat(chat_id) >= MAX_POSITIONS_PER_CHAT {
            return Ok(UpsertWatchOutcome::CapReached {
                max: MAX_POSITIONS_PER_CHAT,
            });
        }

        let mut alert_state = PositionAlertState::new(meta.profile);
        alert_state.last_block_number = Some(initial_read.block_number);
        if initial_read.oracle_price.is_finite() && initial_read.oracle_price > 0.0 {
            alert_state.last_oracle_sample = Some((initial_read.oracle_price, now_ts));
        }

        self.positions.push(WatchedPosition {
            chat_id,
            wallet_address: wallet_address.trim().to_string(),
            wallet_hash: wallet_hash.clone(),
            chain,
            market_slug: meta.slug.to_string(),
            custom_threshold_hf,
            lang,
            alert_state,
            last_hf,
            has_active_debt: initial_read.has_active_debt,
            last_poll_ts: Some(now_ts),
            next_poll_due_ts: now_ts.saturating_add(next_poll_interval_sec),
            next_poll_interval_sec,
        });

        let count_for_chat = self.count_for_chat(chat_id);
        Ok(UpsertWatchOutcome::Added {
            wallet_hash,
            count_for_chat,
        })
    }

    pub fn remove_chat_positions(&mut self, chat_id: i64) -> usize {
        let before = self.positions.len();
        self.positions.retain(|p| p.chat_id != chat_id);
        before.saturating_sub(self.positions.len())
    }

    pub fn positions_for_chat(&self, chat_id: i64) -> Vec<&WatchedPosition> {
        self.positions
            .iter()
            .filter(|p| p.chat_id == chat_id)
            .collect()
    }

    pub fn privacy_kpi_snapshot(&self) -> PrivacyKpiSnapshot {
        let unique_hashes: HashSet<String> = self
            .positions
            .iter()
            .map(|p| p.wallet_hash.clone())
            .collect();
        let mut ids: Vec<String> = unique_hashes.into_iter().collect();
        ids.sort();
        PrivacyKpiSnapshot {
            watched_count: ids.len(),
            alerts_sent: self.alerts_sent,
            false_alerts_blocked: self.false_alerts_blocked,
            hashed_wallet_ids: ids,
        }
    }

    /// Build a structured privacy-safe log line containing ONLY hashed wallet IDs and aggregate KPIs.
    pub fn format_privacy_kpi_log(
        &self,
        event: &str,
        wallet_hash: Option<&str>,
        detail: &str,
    ) -> String {
        let kpi = self.privacy_kpi_snapshot();
        let wallet_part = wallet_hash.unwrap_or("none");
        format!(
            "event={event} wallet_id={wallet_part} watched_count={} watched_positions={} alerts_sent={} false_alerts_blocked={} detail={detail}",
            kpi.watched_count,
            self.positions.len(),
            kpi.alerts_sent,
            kpi.false_alerts_blocked,
        )
    }
}

/// Atomically persist state via sibling temp file + `sync_all` + `rename`.
pub fn save_state_atomic(path: &Path, state: &PersistedState) -> Result<(), RunnerError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| RunnerError::StateIo(format!("create_dir_all failed: {e}")))?;
        }
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| RunnerError::StateJson(e.to_string()))?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("superguard-tg-state.json");
    let tmp_name = format!(".{file_name}.tmp.{}", std::process::id());
    let tmp_path = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(tmp_name),
        _ => PathBuf::from(tmp_name),
    };

    {
        use std::io::Write;
        #[cfg(unix)]
        let mut file = {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let f = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp_path)
                .map_err(|e| RunnerError::StateIo(format!("create temp file failed: {e}")))?;
            std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| RunnerError::StateIo(format!("set_permissions 0600 failed: {e}")))?;
            f
        };
        #[cfg(not(unix))]
        let mut file = std::fs::File::create(&tmp_path)
            .map_err(|e| RunnerError::StateIo(format!("create temp file failed: {e}")))?;
        file.write_all(json.as_bytes())
            .map_err(|e| RunnerError::StateIo(format!("write temp file failed: {e}")))?;
        file.sync_all()
            .map_err(|e| RunnerError::StateIo(format!("sync temp file failed: {e}")))?;
    }

    std::fs::rename(&tmp_path, path)
        .map_err(|e| RunnerError::StateIo(format!("atomic rename failed: {e}")))?;
    Ok(())
}

fn save_state_or_log(path: &Path, state: &PersistedState, logs: &mut Vec<String>) {
    if let Err(err) = save_state_atomic(path, state) {
        logs.push(format!("event=state_save_error detail={err}"));
    }
}

/// Load persisted state from disk, returning empty default state if the file does not exist yet.
pub fn load_state(path: &Path) -> Result<PersistedState, RunnerError> {
    if !path.exists() {
        return Ok(PersistedState::default());
    }
    let raw = std::fs::read_to_string(path)
        .map_err(|e| RunnerError::StateIo(format!("read state failed: {e}")))?;
    let parsed: PersistedState =
        serde_json::from_str(&raw).map_err(|e| RunnerError::StateJson(e.to_string()))?;
    Ok(parsed)
}

/// Format `/start` or `/help` response in EN or KO (zero emojis, zero forbidden words).
pub fn format_help_message(lang: AlertLang) -> String {
    match lang {
        AlertLang::En => concat!(
            "SuperGuard HF Alert Bot (read-only)\n",
            "Track a public address on Ink Tydro or Base Morpho Blue and get notified if Health Factor drops below your threshold.\n\n",
            "Examples:\n",
            "/watch 0xAb1234567890abcdef1234567890abcdef129F3c ink tydro-kbtc-usdc hf<1.15\n",
            "/watch 0xAb1234567890abcdef1234567890abcdef129F3c base morpho-cbbtc-usdc hf<1.15\n\n",
            "Commands: /watch, /status, /stop, /help\n",
            "Free test service on one computer. Alerts can be late or missed, so do not rely on it as your only protection.\n",
            "No wallet connect. No signing. Stop anytime with /stop."
        )
        .to_string(),
        AlertLang::Ko => concat!(
            "SuperGuard HF 알림 봇 (읽기 전용)\n",
            "Ink Tydro 또는 Base Morpho Blue 공개 주소를 등록하면 Health Factor가 설정 기준 아래로 내려갈 때 알려 드려요.\n\n",
            "예시:\n",
            "/watch 0xAb1234567890abcdef1234567890abcdef129F3c ink tydro-kbtc-usdc hf<1.15\n",
            "/watch 0xAb1234567890abcdef1234567890abcdef129F3c base morpho-cbbtc-usdc hf<1.15\n\n",
            "명령어: /watch, /status, /stop, /help\n",
            "컴퓨터 한 대로 운영하는 무료 시험 서비스예요. 알림이 늦거나 오지 않을 수 있으니 이 알림에만 의지하지 마세요.\n",
            "지갑 연결 없음. 서명 없음. 언제든 /stop으로 중지할 수 있어요."
        )
        .to_string(),
    }
}

/// Format honest `/watch` confirmation when active debt is zero.
pub fn format_watch_no_debt_confirmation(
    wallet_address: &str,
    market_slug: &str,
    threshold_hf: f64,
    lang: AlertLang,
) -> Result<String, TelegramFormatError> {
    let meta = find_alert_market(market_slug)
        .ok_or_else(|| TelegramFormatError::UnknownMarket(market_slug.to_string()))?;
    let short_addr = truncate_address(wallet_address)?;

    let text = match lang {
        AlertLang::En => format!(
            "Watching {short_addr} on {} {MIDDLE_DOT} {}. I'll message you if HF drops below {threshold_hf:.2}. Current HF: no active debt on {} yet. /stop to stop.",
            meta.protocol_display, meta.pair_label, meta.protocol_display
        ),
        AlertLang::Ko => format!(
            "{} {MIDDLE_DOT} {}에서 {short_addr} 포지션을 지켜보고 있어요. HF가 {threshold_hf:.2} 아래로 내려가면 알려 드릴게요. 현재 HF: {}에 아직 활성 부채가 없어요. 중지하려면 /stop을 보내세요.",
            meta.protocol_display, meta.pair_label, meta.protocol_display
        ),
    };
    Ok(text)
}

/// Format `/watch` confirmation using either actual current HF or the honest no-active-debt variant.
pub fn format_watch_reply(
    wallet_address: &str,
    market_slug: &str,
    threshold_hf: f64,
    read: &OnChainPositionRead,
    lang: AlertLang,
) -> Result<String, TelegramFormatError> {
    if read.has_active_debt && read.health_factor.is_finite() {
        format_watch_confirmation(
            wallet_address,
            market_slug,
            threshold_hf,
            read.health_factor,
            lang,
        )
    } else {
        format_watch_no_debt_confirmation(wallet_address, market_slug, threshold_hf, lang)
    }
}

/// Friendly 1-line validation error reply for malformed `/watch` inputs.
pub fn format_watch_error_reply(err: &TelegramFormatError, lang: AlertLang) -> String {
    match (err, lang) {
        (TelegramFormatError::InvalidAddress, AlertLang::En) => {
            "Invalid address. Use a non-zero 42-char 0x address, e.g. /watch 0x... base morpho-cbbtc-usdc hf<1.15".to_string()
        }
        (TelegramFormatError::InvalidAddress, AlertLang::Ko) => {
            "올바르지 않은 주소예요. 0 주소가 아닌 42자리 0x 주소를 입력해 주세요. 예: /watch 0x... base morpho-cbbtc-usdc hf<1.15".to_string()
        }
        (TelegramFormatError::UnknownChain(_), AlertLang::En) => {
            "Unsupported chain. Use ink or base, e.g. /watch 0x... ink tydro-kbtc-usdc hf<1.15".to_string()
        }
        (TelegramFormatError::UnknownChain(_), AlertLang::Ko) => {
            "지원하지 않는 체인이에요. ink 또는 base를 입력해 주세요. 예: /watch 0x... ink tydro-kbtc-usdc hf<1.15".to_string()
        }
        (
            TelegramFormatError::UnknownMarket(_)
            | TelegramFormatError::ChainMarketMismatch { .. },
            AlertLang::En,
        ) => {
            "Unsupported market for that chain. Ink: tydro-kbtc-usdc, tydro-weeth-weth. Base: morpho-cbbtc-usdc, morpho-weth-usdc, morpho-cbbtc-weth.".to_string()
        }
        (
            TelegramFormatError::UnknownMarket(_)
            | TelegramFormatError::ChainMarketMismatch { .. },
            AlertLang::Ko,
        ) => {
            "해당 체인에서 지원하지 않는 마켓이에요. Ink: tydro-kbtc-usdc, tydro-weeth-weth. Base: morpho-cbbtc-usdc, morpho-weth-usdc, morpho-cbbtc-weth.".to_string()
        }
        (
            TelegramFormatError::InvalidThreshold(_)
            | TelegramFormatError::ThresholdOutOfRange(_),
            AlertLang::En,
        ) => "Invalid threshold. Use hf<1.01 to hf<5.00, e.g. hf<1.15".to_string(),
        (
            TelegramFormatError::InvalidThreshold(_)
            | TelegramFormatError::ThresholdOutOfRange(_),
            AlertLang::Ko,
        ) => "기준값이 올바르지 않아요. hf<1.01부터 hf<5.00 사이로 입력해 주세요. 예: hf<1.15".to_string(),
        (_, AlertLang::En) => {
            "Format: /watch <0x_addr> <ink|base> <market_slug> [hf<threshold>] (send /help for examples)".to_string()
        }
        (_, AlertLang::Ko) => {
            "형식: /watch <0x_addr> <ink|base> <market_slug> [hf<threshold>] (예시는 /help)".to_string()
        }
    }
}

pub fn format_cap_reached_reply(lang: AlertLang) -> String {
    match lang {
        AlertLang::En => format!(
            "Watch limit reached (max {MAX_POSITIONS_PER_CHAT} positions per chat). Send /stop to clear your list before adding another."
        ),
        AlertLang::Ko => format!(
            "등록 한도(채팅당 최대 {MAX_POSITIONS_PER_CHAT}개 포지션)에 도달했어요. 새 포지션을 추가하려면 먼저 /stop으로 초기화해 주세요."
        ),
    }
}

pub fn format_rpc_unavailable_reply(lang: AlertLang) -> String {
    match lang {
        AlertLang::En => {
            "Could not reach the read-only RPC right now. Please try /watch again in a moment."
                .to_string()
        }
        AlertLang::Ko => {
            "지금은 읽기 전용 RPC에 연결할 수 없어요. 잠시 후 /watch를 다시 시도해 주세요."
                .to_string()
        }
    }
}

pub fn format_status_reply(positions: &[&WatchedPosition], lang: AlertLang) -> String {
    if positions.is_empty() {
        return match lang {
            AlertLang::En => {
                "No active watches. Send /watch <0x_addr> <ink|base> <market_slug> [hf<threshold>] or /help for examples."
                    .to_string()
            }
            AlertLang::Ko => {
                "지켜보는 포지션이 없어요. /watch <0x_addr> <ink|base> <market_slug> [hf<threshold>] 또는 /help를 보내세요."
                    .to_string()
            }
        };
    }

    let mut lines = Vec::with_capacity(positions.len() + 1);
    match lang {
        AlertLang::En => lines.push(format!(
            "Watching {}/{MAX_POSITIONS_PER_CHAT} positions:",
            positions.len()
        )),
        AlertLang::Ko => lines.push(format!(
            "지켜보는 포지션 {}/{MAX_POSITIONS_PER_CHAT}개:",
            positions.len()
        )),
    }

    for pos in positions {
        let (protocol, pair) = find_alert_market(&pos.market_slug)
            .map(|m| (m.protocol_display, m.pair_label))
            .unwrap_or(("Unknown", pos.market_slug.as_str()));
        let short_addr = truncate_address(&pos.wallet_address)
            .unwrap_or_else(|_| "0x...".to_string());
        let thresh = pos.effective_threshold_hf();
        let poll_sec = pos.next_poll_interval_sec;

        match lang {
            AlertLang::En => {
                let hf_label = match pos.last_hf {
                    Some(hf) if pos.has_active_debt && hf.is_finite() => format!("HF {hf:.2}"),
                    _ => "no active debt".to_string(),
                };
                lines.push(format!(
                    "- {protocol} {pair} {MIDDLE_DOT} {short_addr} {MIDDLE_DOT} {hf_label} {MIDDLE_DOT} alert <{thresh:.2} {MIDDLE_DOT} poll {poll_sec}s"
                ));
            }
            AlertLang::Ko => {
                let hf_label = match pos.last_hf {
                    Some(hf) if pos.has_active_debt && hf.is_finite() => format!("HF {hf:.2}"),
                    _ => "활성 부채 없음".to_string(),
                };
                lines.push(format!(
                    "- {protocol} {pair} {MIDDLE_DOT} {short_addr} {MIDDLE_DOT} {hf_label} {MIDDLE_DOT} 기준 <{thresh:.2} {MIDDLE_DOT} 주기 {poll_sec}s"
                ));
            }
        }
    }

    lines.join("\n")
}

pub fn format_stop_reply(removed_count: usize, lang: AlertLang) -> String {
    match (removed_count, lang) {
        (0, AlertLang::En) => {
            "No active watches to stop. Send /help to see how to start watching.".to_string()
        }
        (0, AlertLang::Ko) => {
            "중지할 활성 알림이 없어요. 등록 방법은 /help를 참고하세요.".to_string()
        }
        (n, AlertLang::En) => format!(
            "Stopped watching {n} position(s) and cleared your watch list. Send /watch anytime to start again."
        ),
        (n, AlertLang::Ko) => format!(
            "포지션 {n}개의 알림을 중지하고 목록을 삭제했어요. 언제든 /watch로 다시 등록할 수 있어요."
        ),
    }
}

/// Telegram Bot API `getUpdates` JSON models.
#[derive(Debug, Clone, Deserialize)]
pub struct TelegramApiResponse<T> {
    pub ok: bool,
    pub result: Option<T>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramUpdate {
    pub update_id: i64,
    pub message: Option<TelegramMessage>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramMessage {
    pub chat: TelegramChat,
    pub from: Option<TelegramUser>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramChat {
    pub id: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramUser {
    pub language_code: Option<String>,
}

#[derive(Debug, Serialize)]
struct PlainSendMessageBody<'a> {
    chat_id: i64,
    text: &'a str,
    disable_web_page_preview: bool,
}

/// Read-only on-chain position reader abstraction (Alloy RPC in live mode, mockable in unit tests).
#[async_trait]
pub trait PositionReader: Send + Sync {
    async fn read_position(
        &self,
        chain: ChainId,
        market_slug: &str,
        user: Address,
    ) -> Result<OnChainPositionRead, RpcError>;
}

/// Live strictly read-only Alloy RPC reader for Ink Tydro and Base Morpho Blue.
#[derive(Debug, Clone)]
pub struct LiveRpcPositionReader {
    ink_client: ReadOnlyRpcClient,
    base_client: ReadOnlyRpcClient,
}

impl LiveRpcPositionReader {
    pub fn new(ink_rpc_url: impl Into<String>, base_rpc_url: impl Into<String>) -> Self {
        Self {
            ink_client: ReadOnlyRpcClient::new(ink_rpc_url),
            base_client: ReadOnlyRpcClient::new(base_rpc_url),
        }
    }
}

#[async_trait]
impl PositionReader for LiveRpcPositionReader {
    async fn read_position(
        &self,
        chain: ChainId,
        market_slug: &str,
        user: Address,
    ) -> Result<OnChainPositionRead, RpcError> {
        let read = async {
            match chain {
                ChainId::Ink => {
                    self.ink_client
                        .fetch_ink_tydro_position_read(market_slug, user)
                        .await
                }
                ChainId::Base => {
                    self.base_client
                        .fetch_base_morpho_position_read(market_slug, user)
                        .await
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(POSITION_READ_TIMEOUT_SEC), read)
            .await
            .unwrap_or_else(|_| Err(RpcError::Transport("position read timed out".to_string())))
    }
}

/// Outbound Telegram message transport abstraction (live reqwest client or unit-test mock).
#[async_trait]
pub trait TelegramSender: Send + Sync {
    async fn send_plain_message(&self, chat_id: i64, text: &str) -> Result<(), String>;
    async fn send_html_alert(&self, payload: &TelegramSendMessagePayload) -> Result<(), String>;
}

/// Strictly read-only Telegram Bot API HTTP client with mandatory token redaction on all errors.
#[derive(Debug, Clone)]
pub struct ReqwestTelegramClient {
    http: reqwest::Client,
    token: SecretToken,
    api_base: String,
}

impl ReqwestTelegramClient {
    pub fn new(token: SecretToken) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(TELEGRAM_LONG_POLL_TIMEOUT_SEC + 10))
            .build()
            .map_err(|e| sanitize_telegram_error(&e, token.expose()))?;
        Ok(Self {
            http,
            token,
            api_base: TELEGRAM_API_BASE_URL.to_string(),
        })
    }

    fn endpoint(&self, method: &str) -> String {
        format!("{}/bot{}/{}", self.api_base, self.token.expose(), method)
    }

    pub async fn get_updates(
        &self,
        offset: Option<i64>,
        timeout_sec: u64,
    ) -> Result<Vec<TelegramUpdate>, String> {
        let url = self.endpoint("getUpdates");
        let mut query = vec![("timeout", timeout_sec.to_string())];
        if let Some(off) = offset {
            query.push(("offset", off.to_string()));
        }

        let resp = self
            .http
            .get(&url)
            .query(&query)
            .send()
            .await
            .map_err(|e| sanitize_telegram_error(&e, self.token.expose()))?;

        let status = resp.status();
        let body = resp
            .text()
            .await
            .map_err(|e| sanitize_telegram_error(&e, self.token.expose()))?;

        if !status.is_success() {
            return Err(redact_secret(
                &format!("Telegram getUpdates HTTP {status}: {body}"),
                self.token.expose(),
            ));
        }

        let parsed: TelegramApiResponse<Vec<TelegramUpdate>> = serde_json::from_str(&body)
            .map_err(|e| sanitize_telegram_error(&e, self.token.expose()))?;
        if !parsed.ok {
            let desc = parsed.description.unwrap_or_else(|| "unknown error".to_string());
            return Err(redact_secret(
                &format!("Telegram getUpdates ok=false: {desc}"),
                self.token.expose(),
            ));
        }
        Ok(parsed.result.unwrap_or_default())
    }
}

#[async_trait]
impl TelegramSender for ReqwestTelegramClient {
    async fn send_plain_message(&self, chat_id: i64, text: &str) -> Result<(), String> {
        let url = self.endpoint("sendMessage");
        let body = PlainSendMessageBody {
            chat_id,
            text,
            disable_web_page_preview: true,
        };
        let resp = self
            .http
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| sanitize_telegram_error(&e, self.token.expose()))?;
        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            return Err(redact_secret(
                &format!("Telegram sendMessage HTTP {status}: {err_body}"),
                self.token.expose(),
            ));
        }
        Ok(())
    }

    async fn send_html_alert(&self, payload: &TelegramSendMessagePayload) -> Result<(), String> {
        let url = self.endpoint("sendMessage");
        let resp = self
            .http
            .post(&url)
            .json(payload)
            .send()
            .await
            .map_err(|e| sanitize_telegram_error(&e, self.token.expose()))?;
        let status = resp.status();
        if !status.is_success() {
            let err_body = resp.text().await.unwrap_or_default();
            return Err(redact_secret(
                &format!("Telegram sendMessage(HTML) HTTP {status}: {err_body}"),
                self.token.expose(),
            ));
        }
        Ok(())
    }
}

/// Result of handling a single incoming Telegram command message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandHandleOutcome {
    pub reply_sent: Option<String>,
    pub privacy_log: Option<String>,
}

/// Process a single incoming Telegram message (`/start`, `/help`, `/watch`, `/status`, `/stop`).
pub async fn handle_incoming_message(
    msg: &TelegramMessage,
    state_lock: &Arc<Mutex<PersistedState>>,
    state_path: &Path,
    reader: &dyn PositionReader,
    sender: &dyn TelegramSender,
    now_ts: u64,
) -> Result<CommandHandleOutcome, String> {
    let Some(raw_text) = msg.text.as_deref() else {
        return Ok(CommandHandleOutcome {
            reply_sent: None,
            privacy_log: None,
        });
    };
    let trimmed = raw_text.trim();
    if !trimmed.starts_with('/') {
        return Ok(CommandHandleOutcome {
            reply_sent: None,
            privacy_log: None,
        });
    }

    let chat_id = msg.chat.id;
    let lang = detect_lang(
        msg.from
            .as_ref()
            .and_then(|u| u.language_code.as_deref()),
    );
    let first_token = trimmed.split_whitespace().next().unwrap_or("");
    let base_cmd = first_token.split('@').next().unwrap_or(first_token);

    if base_cmd.eq_ignore_ascii_case("/start") || base_cmd.eq_ignore_ascii_case("/help") {
        let reply = format_help_message(lang);
        sender.send_plain_message(chat_id, &reply).await?;
        return Ok(CommandHandleOutcome {
            reply_sent: Some(reply),
            privacy_log: None,
        });
    }

    if base_cmd.eq_ignore_ascii_case("/status") {
        let reply = {
            let state = state_lock.lock().await;
            let list = state.positions_for_chat(chat_id);
            format_status_reply(&list, lang)
        };
        sender.send_plain_message(chat_id, &reply).await?;
        return Ok(CommandHandleOutcome {
            reply_sent: Some(reply),
            privacy_log: None,
        });
    }

    if base_cmd.eq_ignore_ascii_case("/stop") {
        let (reply, log_line) = {
            let mut state = state_lock.lock().await;
            let removed = state.remove_chat_positions(chat_id);
            if removed > 0 {
                if let Err(err) = save_state_atomic(state_path, &state) {
                    return Err(err.to_string());
                }
            }
            let log = state.format_privacy_kpi_log(
                "stop",
                None,
                &format!("removed={removed}"),
            );
            (format_stop_reply(removed, lang), log)
        };
        sender.send_plain_message(chat_id, &reply).await?;
        return Ok(CommandHandleOutcome {
            reply_sent: Some(reply),
            privacy_log: Some(log_line),
        });
    }

    if base_cmd.eq_ignore_ascii_case("/watch") {
        let parsed = match parse_telegram_command(trimmed) {
            Ok(BotCommand::Watch {
                address,
                chain,
                market_slug,
                custom_threshold_hf,
            }) => (address, chain, market_slug, custom_threshold_hf),
            Ok(BotCommand::Stop) => {
                let reply = format_watch_error_reply(
                    &TelegramFormatError::UnsupportedCommand(trimmed.to_string()),
                    lang,
                );
                sender.send_plain_message(chat_id, &reply).await?;
                return Ok(CommandHandleOutcome {
                    reply_sent: Some(reply),
                    privacy_log: None,
                });
            }
            Err(err) => {
                let reply = format_watch_error_reply(&err, lang);
                sender.send_plain_message(chat_id, &reply).await?;
                return Ok(CommandHandleOutcome {
                    reply_sent: Some(reply),
                    privacy_log: None,
                });
            }
        };

        let (address, chain, market_slug, custom_threshold_hf) = parsed;

        // Enforce per-chat cap before doing RPC work so spam cannot force unbounded RPC traffic.
        {
            let state = state_lock.lock().await;
            if !state.can_accept_watch(chat_id, &address, chain, &market_slug) {
                let reply = format_cap_reached_reply(lang);
                drop(state);
                sender.send_plain_message(chat_id, &reply).await?;
                return Ok(CommandHandleOutcome {
                    reply_sent: Some(reply),
                    privacy_log: None,
                });
            }
        }

        let parsed_addr: Address = match address.parse() {
            Ok(a) => a,
            Err(_) => {
                let reply = format_watch_error_reply(&TelegramFormatError::InvalidAddress, lang);
                sender.send_plain_message(chat_id, &reply).await?;
                return Ok(CommandHandleOutcome {
                    reply_sent: Some(reply),
                    privacy_log: None,
                });
            }
        };

        // 1 live read-only Alloy RPC lookup outside the state lock.
        let read = match reader.read_position(chain, &market_slug, parsed_addr).await {
            Ok(snap) => snap,
            Err(_) => {
                let reply = format_rpc_unavailable_reply(lang);
                sender.send_plain_message(chat_id, &reply).await?;
                return Ok(CommandHandleOutcome {
                    reply_sent: Some(reply),
                    privacy_log: None,
                });
            }
        };

        let meta = find_alert_market(&market_slug)
            .ok_or_else(|| format!("unknown market {market_slug}"))?;
        let effective_threshold = custom_threshold_hf
            .unwrap_or_else(|| AlertThresholds::for_profile(meta.profile).watch_enter);

        let (reply, log_line) = {
            let mut state = state_lock.lock().await;
            let outcome = state
                .upsert_watch(
                    chat_id,
                    &address,
                    chain,
                    &market_slug,
                    custom_threshold_hf,
                    lang,
                    &read,
                    now_ts,
                )
                .map_err(|e| e.to_string())?;

            match outcome {
                UpsertWatchOutcome::CapReached { .. } => (format_cap_reached_reply(lang), None),
                UpsertWatchOutcome::Added {
                    wallet_hash,
                    count_for_chat,
                }
                | UpsertWatchOutcome::Updated {
                    wallet_hash,
                    count_for_chat,
                } => {
                    if let Err(err) = save_state_atomic(state_path, &state) {
                        return Err(err.to_string());
                    }
                    let reply_text = format_watch_reply(
                        &address,
                        &market_slug,
                        effective_threshold,
                        &read,
                        lang,
                    )
                    .map_err(|e| e.to_string())?;
                    let log = state.format_privacy_kpi_log(
                        "watch_registered",
                        Some(&wallet_hash),
                        &format!(
                            "market={} active_debt={} chat_positions={count_for_chat}",
                            meta.slug, read.has_active_debt
                        ),
                    );
                    (reply_text, Some(log))
                }
            }
        };

        sender.send_plain_message(chat_id, &reply).await?;
        return Ok(CommandHandleOutcome {
            reply_sent: Some(reply),
            privacy_log: log_line,
        });
    }

    // Unknown slash command -> concise guidance
    let reply = format_help_message(lang);
    sender.send_plain_message(chat_id, &reply).await?;
    Ok(CommandHandleOutcome {
        reply_sent: Some(reply),
        privacy_log: None,
    })
}

#[derive(Debug, Clone)]
struct DuePollTarget {
    chat_id: i64,
    wallet_address: String,
    wallet_hash: String,
    chain: ChainId,
    market_slug: String,
    lang: AlertLang,
}

/// Run one adaptive poll cycle across all positions due at `now_ts`.
///
/// Feeds every sample through `TelegramAlertEngine::evaluate` so all 4 Fail-Closed guards,
/// 4-state hysteresis, `SilentStepDown`, cooldowns, rapid-drop exception, recovery, and 12/24h
/// cap apply identically. Sends Telegram messages ONLY on `SendAlert` or `SendRecovery`.
/// The engine state that marks a message as delivered is stored only after Telegram accepts it,
/// so a failed send is evaluated again on the position's next poll.
pub async fn poll_due_positions_once(
    state_lock: &Arc<Mutex<PersistedState>>,
    state_path: &Path,
    engine: &TelegramAlertEngine,
    reader: &dyn PositionReader,
    sender: &dyn TelegramSender,
    now_ts: u64,
) -> Vec<String> {
    let due_targets: Vec<DuePollTarget> = {
        let state = state_lock.lock().await;
        state
            .positions
            .iter()
            .filter(|p| now_ts >= p.next_poll_due_ts)
            .map(|p| DuePollTarget {
                chat_id: p.chat_id,
                wallet_address: p.wallet_address.clone(),
                wallet_hash: p.wallet_hash.clone(),
                chain: p.chain,
                market_slug: p.market_slug.clone(),
                lang: p.lang,
            })
            .collect()
    };

    let mut logs = Vec::new();

    for target in due_targets {
        let Ok(user_addr) = target.wallet_address.parse::<Address>() else {
            continue;
        };

        // Read-only RPC lookup performed without holding the state lock.
        let read_result = reader
            .read_position(target.chain, &target.market_slug, user_addr)
            .await;

        enum OutboundMessage {
            Alert(TelegramSendMessagePayload),
            Recovery(i64, String),
        }

        struct PendingDelivery {
            message: OutboundMessage,
            delivered_alert_state: PositionAlertState,
            event: &'static str,
            detail: String,
        }

        let (outbound, log_entry): (Option<PendingDelivery>, Option<String>) = {
            let mut state = state_lock.lock().await;
            let Some(pos_idx) = state.positions.iter().position(|p| {
                p.matches_key(
                    target.chat_id,
                    &target.wallet_address,
                    target.chain,
                    &target.market_slug,
                )
            }) else {
                // Position was unwatched via /stop while RPC was in flight.
                continue;
            };

            match read_result {
                Err(_) => {
                    let decision = engine.record_rpc_failure(&mut state.positions[pos_idx].alert_state);
                    let next_interval = state.positions[pos_idx].next_poll_interval_sec.max(15);
                    state.positions[pos_idx].last_poll_ts = Some(now_ts);
                    state.positions[pos_idx].next_poll_due_ts =
                        now_ts.saturating_add(next_interval);
                    if decision.is_blocked_false_alert() {
                        state.false_alerts_blocked = state.false_alerts_blocked.saturating_add(1);
                    }
                    save_state_or_log(state_path, &state, &mut logs);
                    let log = state.format_privacy_kpi_log(
                        "poll_rpc_error",
                        Some(&target.wallet_hash),
                        &format!(
                            "market={} consecutive_failures={}",
                            target.market_slug,
                            state.positions[pos_idx].alert_state.consecutive_rpc_failures
                        ),
                    );
                    (None, Some(log))
                }
                Ok(snap) => {
                    // Handle zero active debt cleanly:
                    // - If already zero-debt, hold cleanly at 300s cadence.
                    // - If transitioning from active debt -> fully repaid on a valid fresh block
                    //   with valid oracle price, reset active_debt and return to 300s cadence
                    //   without inflating false_alerts_blocked.
                    if !snap.has_active_debt {
                        let was_active = state.positions[pos_idx].has_active_debt;
                        let block_ok = state.positions[pos_idx]
                            .alert_state
                            .last_block_number
                            .is_none_or(|prev| snap.block_number >= prev)
                            && now_ts.saturating_sub(snap.block_timestamp)
                                <= engine.config().max_block_age_sec;
                        let oracle_ok = snap.oracle_price.is_finite() && snap.oracle_price > 0.0;

                        if !was_active || (block_ok && oracle_ok) {
                            state.positions[pos_idx].has_active_debt = false;
                            state.positions[pos_idx].last_hf = None;
                            state.positions[pos_idx].last_poll_ts = Some(now_ts);
                            state.positions[pos_idx].next_poll_interval_sec = 300;
                            state.positions[pos_idx].next_poll_due_ts = now_ts.saturating_add(300);
                            if was_active {
                                state.positions[pos_idx].alert_state.reset_for_zero_debt(
                                    snap.block_number,
                                    snap.oracle_price,
                                    now_ts,
                                );
                            }
                            save_state_or_log(state_path, &state, &mut logs);
                            if was_active {
                                let log = state.format_privacy_kpi_log(
                                    "position_repaid",
                                    Some(&target.wallet_hash),
                                    &format!("market={} next_poll=300s", target.market_slug),
                                );
                                logs.push(log);
                            }
                            continue;
                        }
                    }

                    let sample = AlertPollSample {
                        hf: snap.health_factor,
                        collateral_usd: snap.collateral_usd,
                        debt_usd: snap.debt_usd,
                        oracle_price: snap.oracle_price,
                        block_number: snap.block_number,
                        block_timestamp: snap.block_timestamp,
                        now_ts,
                        secondary_oracle_price: None,
                    };

                    let custom_threshold = state.positions[pos_idx].custom_threshold_hf;
                    let mut next_alert_state = state.positions[pos_idx].alert_state.clone();
                    let decision = engine.evaluate(
                        &mut next_alert_state,
                        &sample,
                        custom_threshold,
                    );

                    let next_poll_sec = match &decision {
                        AlertDecision::SendAlert { next_poll_sec, .. }
                        | AlertDecision::SendRecovery { next_poll_sec, .. }
                        | AlertDecision::SilentRecoveryReset { next_poll_sec, .. }
                        | AlertDecision::SilentStepDown { next_poll_sec, .. }
                        | AlertDecision::NoAlertSafe { next_poll_sec }
                        | AlertDecision::PendingDebounce { next_poll_sec, .. }
                        | AlertDecision::PendingRecovery { next_poll_sec, .. }
                        | AlertDecision::HoldHysteresisBand { next_poll_sec, .. }
                        | AlertDecision::SuppressedCooldown { next_poll_sec, .. }
                        | AlertDecision::SuppressedDailyCap { next_poll_sec, .. } => *next_poll_sec,
                        AlertDecision::BlockedInvalidMetrics { .. }
                        | AlertDecision::BlockedStaleOrReorg { .. }
                        | AlertDecision::NeedsCrossCheck { .. }
                        | AlertDecision::RpcFailureHeld { .. } => {
                            state.positions[pos_idx].next_poll_interval_sec.max(15)
                        }
                    };

                    if snap.has_active_debt && snap.health_factor.is_finite() {
                        state.positions[pos_idx].has_active_debt = true;
                        state.positions[pos_idx].last_hf = Some(snap.health_factor);
                    }
                    state.positions[pos_idx].last_poll_ts = Some(now_ts);
                    state.positions[pos_idx].next_poll_interval_sec = next_poll_sec;
                    state.positions[pos_idx].next_poll_due_ts =
                        now_ts.saturating_add(next_poll_sec);

                    let mut outbound_message: Option<(OutboundMessage, &'static str, String)> =
                        None;
                    let mut blocked_detail: Option<String> = None;

                    match &decision {
                        AlertDecision::SendAlert {
                            tier,
                            threshold_hf,
                            current_hf,
                            ..
                        } => {
                            let target_hf = find_alert_market(&target.market_slug)
                                .map(|m| m.default_target_hf)
                                .unwrap_or(1.45);
                            if let Ok(payload) = format_alert_message(
                                &AlertMessageParams {
                                    chat_id: target.chat_id.to_string(),
                                    wallet_address: target.wallet_address.clone(),
                                    market_slug: target.market_slug.clone(),
                                    tier: *tier,
                                    current_hf: *current_hf,
                                    threshold_hf: *threshold_hf,
                                    collateral_usd: snap.collateral_usd,
                                    debt_usd: snap.debt_usd,
                                    target_hf,
                                    alert_at_utc: format_utc_hhmm(now_ts),
                                    defense_override: None,
                                },
                                target.lang,
                            ) {
                                outbound_message = Some((
                                    OutboundMessage::Alert(payload),
                                    "alert_sent",
                                    format!(
                                        "market={} tier={tier:?} hf={current_hf:.2} next_poll={next_poll_sec}s",
                                        target.market_slug
                                    ),
                                ));
                            }
                        }
                        AlertDecision::SendRecovery {
                            reset_level,
                            current_hf,
                            ..
                        } => {
                            if let Ok(text) = format_recovery_message(
                                &target.market_slug,
                                *current_hf,
                                *reset_level,
                                target.lang,
                            ) {
                                outbound_message = Some((
                                    OutboundMessage::Recovery(target.chat_id, text),
                                    "recovery_sent",
                                    format!(
                                        "market={} hf={current_hf:.2} reset={reset_level:.2}",
                                        target.market_slug
                                    ),
                                ));
                            }
                        }
                        _ if decision.is_blocked_false_alert() => {
                            state.false_alerts_blocked =
                                state.false_alerts_blocked.saturating_add(1);
                            blocked_detail = Some(format!(
                                "market={} decision={decision:?}",
                                target.market_slug
                            ));
                        }
                        _ => {}
                    }

                    let outbound = match outbound_message {
                        Some((message, event, detail)) => Some(PendingDelivery {
                            message,
                            delivered_alert_state: next_alert_state,
                            event,
                            detail,
                        }),
                        None => {
                            state.positions[pos_idx].alert_state = next_alert_state;
                            None
                        }
                    };

                    save_state_or_log(state_path, &state, &mut logs);
                    let log = blocked_detail.map(|detail| {
                        state.format_privacy_kpi_log(
                            "false_alert_blocked",
                            Some(&target.wallet_hash),
                            &detail,
                        )
                    });
                    (outbound, log)
                }
            }
        };

        if let Some(line) = log_entry {
            logs.push(line);
        }

        let Some(delivery) = outbound else {
            continue;
        };
        let send_result = match &delivery.message {
            OutboundMessage::Alert(payload) => sender.send_html_alert(payload).await,
            OutboundMessage::Recovery(chat_id, text) => {
                sender.send_plain_message(*chat_id, text).await
            }
        };
        if let Err(err) = send_result {
            logs.push(format!(
                "event=telegram_send_error wallet_id={} retry=next_poll detail={err}",
                target.wallet_hash
            ));
            continue;
        }

        let mut state = state_lock.lock().await;
        state.alerts_sent = state.alerts_sent.saturating_add(1);
        if let Some(pos) = state.positions.iter_mut().find(|p| {
            p.matches_key(
                target.chat_id,
                &target.wallet_address,
                target.chain,
                &target.market_slug,
            )
        }) {
            pos.alert_state = delivery.delivered_alert_state;
        }
        save_state_or_log(state_path, &state, &mut logs);
        logs.push(state.format_privacy_kpi_log(
            delivery.event,
            Some(&target.wallet_hash),
            &delivery.detail,
        ));
    }

    logs
}

/// Summary report emitted by `tg_alert_bot --self-check` (offline/tokenless, zero Telegram calls).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SelfCheckReport {
    pub status: String,
    pub mode: String,
    pub token_required: bool,
    pub telegram_api_calls: u32,
    pub ink_chain_id: u64,
    pub ink_tydro_pool: String,
    pub ink_block_number: u64,
    pub ink_oracle_kbtc_usd: f64,
    pub ink_wallet_read_active_debt: bool,
    pub base_chain_id: u64,
    pub base_morpho_blue: String,
    pub base_block_number: u64,
    pub base_oracle_cbbtc_usd: f64,
    pub base_wallet_read_active_debt: bool,
    pub state_roundtrip_pass: bool,
    pub token_redaction_pass: bool,
}

/// Execute offline/tokenless `--self-check`:
/// - Zero `TELEGRAM_BOT_TOKEN` required, zero Telegram API network calls.
/// - Verifies live read-only public RPC connectivity & 1 wallet read parse on BOTH
///   Ink Tydro Main Pool and Base Morpho Blue.
/// - Verifies atomic state save/load round-trip in a temp path (cleaned up).
/// - Verifies token redaction utility on a synthetic token string.
pub async fn run_self_check(
    ink_rpc_url: &str,
    base_rpc_url: &str,
) -> Result<SelfCheckReport, RunnerError> {
    let ink_client = ReadOnlyRpcClient::new(ink_rpc_url);
    let base_client = ReadOnlyRpcClient::new(base_rpc_url);

    let probe_wallet: Address = "0x000000000000000000000000000000000000dEaD"
        .parse()
        .map_err(|e| RunnerError::SelfCheckFailed(format!("probe address parse failed: {e}")))?;

    let ink_chain_id = ink_client
        .verify_chain_id(ChainId::Ink)
        .await
        .map_err(|e| RunnerError::Rpc(format!("Ink chainId check failed: {e}")))?;
    let ink_read = ink_client
        .fetch_ink_tydro_position_read("tydro-kbtc-usdc", probe_wallet)
        .await
        .map_err(|e| RunnerError::Rpc(format!("Ink Tydro wallet read failed: {e}")))?;

    let base_chain_id = base_client
        .verify_chain_id(ChainId::Base)
        .await
        .map_err(|e| RunnerError::Rpc(format!("Base chainId check failed: {e}")))?;
    let base_read = base_client
        .fetch_base_morpho_position_read("morpho-cbbtc-usdc", probe_wallet)
        .await
        .map_err(|e| RunnerError::Rpc(format!("Base Morpho wallet read failed: {e}")))?;

    if !ink_read.oracle_price.is_finite() || ink_read.oracle_price <= 0.0 {
        return Err(RunnerError::SelfCheckFailed(
            "Ink Tydro oracle price was non-positive".to_string(),
        ));
    }
    if !base_read.oracle_price.is_finite() || base_read.oracle_price <= 0.0 {
        return Err(RunnerError::SelfCheckFailed(
            "Base Morpho oracle price was non-positive".to_string(),
        ));
    }

    // Atomic state persistence round-trip in a temporary path, then clean up.
    let tmp_path = std::env::temp_dir().join(format!(
        "superguard-tg-selfcheck-{}-{}.json",
        std::process::id(),
        current_unix_ts()
    ));
    let mut test_state = PersistedState::default();
    let probe_str = "0x000000000000000000000000000000000000dEaD";
    test_state
        .upsert_watch(
            42,
            probe_str,
            ChainId::Base,
            "morpho-cbbtc-usdc",
            Some(1.15),
            AlertLang::En,
            &base_read,
            current_unix_ts(),
        )
        .map_err(|e| RunnerError::SelfCheckFailed(e.to_string()))?;
    save_state_atomic(&tmp_path, &test_state)?;
    #[cfg(unix)]
    let mode_ok = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(&tmp_path)
            .map(|m| (m.permissions().mode() & 0o777) == 0o600)
            .unwrap_or(false)
    };
    #[cfg(not(unix))]
    let mode_ok = true;
    let loaded = load_state(&tmp_path)?;
    let _ = std::fs::remove_file(&tmp_path);

    let positions_match = loaded.version == test_state.version
        && loaded.positions.len() == 1
        && loaded.positions[0].chat_id == test_state.positions[0].chat_id
        && loaded.positions[0].wallet_hash == test_state.positions[0].wallet_hash
        && loaded.positions[0].market_slug == test_state.positions[0].market_slug
        && loaded.positions[0].custom_threshold_hf == test_state.positions[0].custom_threshold_hf
        && match (
            loaded.positions[0].alert_state.last_oracle_sample,
            test_state.positions[0].alert_state.last_oracle_sample,
        ) {
            (Some((a, ts_a)), Some((b, ts_b))) => ts_a == ts_b && (a - b).abs() < 1e-6,
            (None, None) => true,
            _ => false,
        };
    let state_roundtrip_pass = mode_ok && positions_match && !tmp_path.exists();
    if !state_roundtrip_pass {
        return Err(RunnerError::SelfCheckFailed(
            "state round-trip verification failed".to_string(),
        ));
    }

    // Token redaction utility verification using a synthetic non-real string.
    let synthetic_token = "999999999:SYNTHETIC_TEST_TOKEN_VALUE_12345";
    let raw_err = format!(
        "error sending request for url (https://api.telegram.org/bot{synthetic_token}/getUpdates)"
    );
    let sanitized = sanitize_telegram_error(&raw_err, synthetic_token);
    let token_redaction_pass =
        !sanitized.contains(synthetic_token) && sanitized.contains("bot[REDACTED]");
    if !token_redaction_pass {
        return Err(RunnerError::SelfCheckFailed(
            "token redaction check failed".to_string(),
        ));
    }

    Ok(SelfCheckReport {
        status: "PASS".to_string(),
        mode: "self-check-read-only".to_string(),
        token_required: false,
        telegram_api_calls: 0,
        ink_chain_id,
        ink_tydro_pool: format!("{INK_TYDRO_POOL:#x}"),
        ink_block_number: ink_read.block_number,
        ink_oracle_kbtc_usd: ink_read.oracle_price,
        ink_wallet_read_active_debt: ink_read.has_active_debt,
        base_chain_id,
        base_morpho_blue: format!("{BASE_MORPHO_BLUE:#x}"),
        base_block_number: base_read.block_number,
        base_oracle_cbbtc_usd: base_read.oracle_price,
        base_wallet_read_active_debt: base_read.has_active_debt,
        state_roundtrip_pass,
        token_redaction_pass,
    })
}
