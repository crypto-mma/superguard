use std::collections::HashSet;

use alloy::primitives::keccak256;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::ChainId;
use crate::math::{drop_buffer, min_repay_usd, min_supply_usd};
use crate::telegram_alert::{AlertProfile, AlertTier};

pub const SUPERGUARD_WEB_BASE_URL: &str = "https://crypto-mma.github.io/superguard/";
pub const UNICODE_ELLIPSIS: char = '\u{2026}';
pub const RIGHT_ARROW: char = '\u{2192}';
pub const MIDDLE_DOT: char = '\u{00B7}';
pub const ZERO_EVM_ADDRESS: &str = "0x0000000000000000000000000000000000000000";

/// Supported alert message languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlertLang {
    En,
    Ko,
}

/// Canonical SuperGuard Stage 2 market metadata shared across formatter and command parser.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlertMarketMeta {
    pub slug: &'static str,
    pub chain: ChainId,
    pub chain_slug: &'static str,
    pub protocol_display: &'static str,
    pub pair_label: &'static str,
    pub collateral_asset: &'static str,
    pub debt_asset: &'static str,
    pub liquidation_threshold: f64,
    pub default_target_hf: f64,
    pub profile: AlertProfile,
}

pub const ALERT_MARKETS: [AlertMarketMeta; 5] = [
    AlertMarketMeta {
        slug: "tydro-kbtc-usdc",
        chain: ChainId::Ink,
        chain_slug: "ink",
        protocol_display: "Ink Tydro",
        pair_label: "kBTC/USDC",
        collateral_asset: "kBTC",
        debt_asset: "USDC",
        liquidation_threshold: 0.87,
        default_target_hf: 1.45,
        profile: AlertProfile::Standard,
    },
    AlertMarketMeta {
        slug: "tydro-weeth-weth",
        chain: ChainId::Ink,
        chain_slug: "ink",
        protocol_display: "Ink Tydro",
        pair_label: "weETH/WETH",
        collateral_asset: "weETH",
        debt_asset: "WETH",
        liquidation_threshold: 0.95,
        default_target_hf: 1.12,
        profile: AlertProfile::EModeHighLltv,
    },
    AlertMarketMeta {
        slug: "morpho-cbbtc-usdc",
        chain: ChainId::Base,
        chain_slug: "base",
        protocol_display: "Base Morpho",
        pair_label: "cbBTC/USDC",
        collateral_asset: "cbBTC",
        debt_asset: "USDC",
        liquidation_threshold: 0.86,
        default_target_hf: 1.45,
        profile: AlertProfile::Standard,
    },
    AlertMarketMeta {
        slug: "morpho-weth-usdc",
        chain: ChainId::Base,
        chain_slug: "base",
        protocol_display: "Base Morpho",
        pair_label: "WETH/USDC",
        collateral_asset: "WETH",
        debt_asset: "USDC",
        liquidation_threshold: 0.86,
        default_target_hf: 1.45,
        profile: AlertProfile::Standard,
    },
    AlertMarketMeta {
        slug: "morpho-cbbtc-weth",
        chain: ChainId::Base,
        chain_slug: "base",
        protocol_display: "Base Morpho",
        pair_label: "cbBTC/WETH",
        collateral_asset: "cbBTC",
        debt_asset: "WETH",
        liquidation_threshold: 0.915,
        default_target_hf: 1.45,
        profile: AlertProfile::EModeHighLltv,
    },
];

pub fn find_alert_market(slug: &str) -> Option<&'static AlertMarketMeta> {
    let lower = slug.trim().to_ascii_lowercase();
    ALERT_MARKETS.iter().find(|m| m.slug == lower)
}

/// Errors returned by formatter or command parser.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TelegramFormatError {
    #[error("invalid EVM address: expected non-zero 42-char 0x hex string")]
    InvalidAddress,
    #[error("unknown chain slug: {0}")]
    UnknownChain(String),
    #[error("unknown market slug: {0}")]
    UnknownMarket(String),
    #[error("market {market} does not belong to chain {chain}")]
    ChainMarketMismatch { chain: String, market: String },
    #[error("invalid hf threshold expression: {0}")]
    InvalidThreshold(String),
    #[error("threshold out of supported range (1.01..=5.00): {0}")]
    ThresholdOutOfRange(String),
    #[error("unsupported or malformed command: {0}")]
    UnsupportedCommand(String),
    #[error("cannot format alert payload for Safe tier")]
    SafeTierNotAlertable,
}

/// Validate a non-zero 42-character `0x` + 40 hex character EVM address.
///
/// Rejects the zero address `0x0000000000000000000000000000000000000000`.
pub fn is_valid_evm_address(addr: &str) -> bool {
    let trimmed = addr.trim();
    if trimmed.len() != 42 || !trimmed.starts_with("0x") {
        return false;
    }
    if !trimmed[2..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    !trimmed.eq_ignore_ascii_case(ZERO_EVM_ADDRESS)
}

/// Strictly validate a 24-hour UTC `HH:MM` timestamp (`00:00..=23:59`).
pub fn is_valid_utc_hhmm(raw: &str) -> bool {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return false;
    }
    if !bytes[0].is_ascii_digit()
        || !bytes[1].is_ascii_digit()
        || !bytes[3].is_ascii_digit()
        || !bytes[4].is_ascii_digit()
    {
        return false;
    }
    let hour = (bytes[0] - b'0') * 10 + (bytes[1] - b'0');
    let minute = (bytes[3] - b'0') * 10 + (bytes[4] - b'0');
    hour <= 23 && minute <= 59
}

/// Truncate a valid non-zero 42-char EVM address to `0xAb12…9F3c` (first 6 + `…` + last 4).
pub fn truncate_address(addr: &str) -> Result<String, TelegramFormatError> {
    let trimmed = addr.trim();
    if !is_valid_evm_address(trimmed) {
        return Err(TelegramFormatError::InvalidAddress);
    }
    let prefix = &trimmed[..6];
    let suffix = &trimmed[trimmed.len() - 4..];
    Ok(format!("{prefix}{UNICODE_ELLIPSIS}{suffix}"))
}

/// Format a non-negative USD amount rounded to nearest whole dollar with comma grouping (`$1,796`).
pub fn format_usd_commas(amount: f64) -> String {
    let rounded = if amount.is_finite() && amount > 0.0 {
        amount.round() as u64
    } else {
        0
    };
    let digits = rounded.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    out.push('$');
    let len = digits.len();
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Parameters for building a read-only SuperGuard web deep-link URL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeepLinkParams {
    pub chain_slug: String,
    pub market_slug: String,
    pub collateral_usd: f64,
    pub debt_usd: f64,
    pub target_hf: f64,
    pub alert_hf: f64,
    /// UTC timestamp in strict `HH:MM` (`00:00..=23:59`) format; omitted if invalid.
    pub alert_at_utc: String,
    pub tier: AlertTier,
    pub lang: AlertLang,
}

/// Build the canonical read-only SuperGuard deep-link URL (zero signing or key params).
///
/// Omits `alertAt` if `alert_at_utc` is not a valid `00:00..=23:59` timestamp,
/// and appends `&lang=ko` when `AlertLang::Ko` is selected.
pub fn build_deep_link_url(params: &DeepLinkParams) -> Result<String, TelegramFormatError> {
    let utm_medium = params
        .tier
        .utm_medium()
        .ok_or(TelegramFormatError::SafeTierNotAlertable)?;
    let collateral = if params.collateral_usd.is_finite() && params.collateral_usd > 0.0 {
        params.collateral_usd.round() as u64
    } else {
        0
    };
    let debt = if params.debt_usd.is_finite() && params.debt_usd > 0.0 {
        params.debt_usd.round() as u64
    } else {
        0
    };

    let mut url = format!(
        "{SUPERGUARD_WEB_BASE_URL}?chain={}&market={}&collateral={collateral}&debt={debt}&targetHf={:.2}&source=tg-alert&alertHf={:.2}",
        params.chain_slug,
        params.market_slug,
        params.target_hf,
        params.alert_hf,
    );

    if is_valid_utc_hhmm(&params.alert_at_utc) {
        url.push_str(&format!("&alertAt={}", params.alert_at_utc.trim()));
    }

    url.push_str(&format!(
        "&utm_source=tg_alert&utm_medium={utm_medium}&utm_campaign=hf_loop"
    ));

    if params.lang == AlertLang::Ko {
        url.push_str("&lang=ko");
    }

    Ok(url)
}

/// Telegram InlineKeyboardButton (URL-only, 1-way).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineKeyboardButton {
    pub text: String,
    pub url: String,
}

/// Telegram InlineKeyboardMarkup containing exactly one single-button row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineKeyboardMarkup {
    pub inline_keyboard: Vec<Vec<InlineKeyboardButton>>,
}

/// Telegram Bot API `sendMessage` JSON payload (dry-run / read-only output).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramSendMessagePayload {
    pub chat_id: String,
    pub text: String,
    pub parse_mode: String,
    pub disable_web_page_preview: bool,
    pub reply_markup: InlineKeyboardMarkup,
}

/// Optional defense comparison line (Line 3 of Telegram alert).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DefenseComparisonLine {
    pub target_hf: f64,
    pub repay_usd: f64,
    pub add_collateral_usd: f64,
    pub less_capital_pct: f64,
}

/// Inputs required to render an EN or KO Telegram alert payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlertMessageParams {
    pub chat_id: String,
    pub wallet_address: String,
    pub market_slug: String,
    pub tier: AlertTier,
    pub current_hf: f64,
    pub threshold_hf: f64,
    pub collateral_usd: f64,
    pub debt_usd: f64,
    pub target_hf: f64,
    pub alert_at_utc: String,
    pub defense_override: Option<DefenseComparisonLine>,
}

impl AlertMessageParams {
    pub fn compute_defense_line(&self, meta: &AlertMarketMeta) -> Option<DefenseComparisonLine> {
        if let Some(ov) = self.defense_override {
            if ov.repay_usd > 0.0 && ov.add_collateral_usd > 0.0 {
                return Some(ov);
            }
            return None;
        }
        let repay_usd = min_repay_usd(
            self.collateral_usd,
            self.debt_usd,
            meta.liquidation_threshold,
            self.target_hf,
        );
        let add_collateral_usd = min_supply_usd(
            self.collateral_usd,
            self.debt_usd,
            meta.liquidation_threshold,
            self.target_hf,
        );
        if !repay_usd.is_finite() || repay_usd <= 0.0 || add_collateral_usd <= 0.0 {
            return None;
        }
        let less_capital_pct = ((1.0 - repay_usd / add_collateral_usd) * 100.0).max(0.0);
        Some(DefenseComparisonLine {
            target_hf: self.target_hf,
            repay_usd,
            add_collateral_usd,
            less_capital_pct,
        })
    }
}

/// Format an EN or KO Telegram alert with up to 3 compact lines and exactly 1 inline URL button.
///
/// Leads both EN and KO line 1 with bold `HF`, displays positive drop-buffer headroom
/// (`10.7% drop buffer to liquidation` / `청산까지 하락 여유 10.7%`), and omits line 3
/// when repay amount is `<= 0`.
pub fn format_alert_message(
    params: &AlertMessageParams,
    lang: AlertLang,
) -> Result<TelegramSendMessagePayload, TelegramFormatError> {
    let meta = find_alert_market(&params.market_slug)
        .ok_or_else(|| TelegramFormatError::UnknownMarket(params.market_slug.clone()))?;
    let short_addr = truncate_address(&params.wallet_address)?;

    let deep_link = build_deep_link_url(&DeepLinkParams {
        chain_slug: meta.chain_slug.to_string(),
        market_slug: meta.slug.to_string(),
        collateral_usd: params.collateral_usd,
        debt_usd: params.debt_usd,
        target_hf: params.target_hf,
        alert_hf: params.current_hf,
        alert_at_utc: params.alert_at_utc.clone(),
        tier: params.tier,
        lang,
    })?;

    let drop_pct = (drop_buffer(params.current_hf) * 100.0).max(0.0);
    let defense = params.compute_defense_line(meta);

    let (text, button_label) = match lang {
        AlertLang::En => {
            let line1 = format!(
                "<b>HF {:.2}</b> {MIDDLE_DOT} {} {} (below {:.2})",
                params.current_hf, meta.protocol_display, meta.pair_label, params.threshold_hf
            );
            let line2 =
                format!("{short_addr} {MIDDLE_DOT} {drop_pct:.1}% drop buffer to liquidation");
            let full = if let Some(def) = defense {
                let less_cap_rounded = def.less_capital_pct.round() as u64;
                let line3 = format!(
                    "Repay {} {} {RIGHT_ARROW} HF {:.2} ({less_cap_rounded}% less capital)",
                    format_usd_commas(def.repay_usd),
                    meta.debt_asset,
                    def.target_hf,
                );
                format!("{line1}\n{line2}\n{line3}")
            } else {
                format!("{line1}\n{line2}")
            };
            (full, "Open in SuperGuard".to_string())
        }
        AlertLang::Ko => {
            let line1 = format!(
                "<b>HF {:.2}</b> {MIDDLE_DOT} {} {} (기준 {:.2} 아래)",
                params.current_hf, meta.protocol_display, meta.pair_label, params.threshold_hf
            );
            let line2 = format!("{short_addr} {MIDDLE_DOT} 청산까지 하락 여유 {drop_pct:.1}%");
            let full = if let Some(def) = defense {
                let less_cap_rounded = def.less_capital_pct.round() as u64;
                let line3 = format!(
                    "{} {} 상환 {RIGHT_ARROW} HF {:.2} (필요 자본 {less_cap_rounded}% 적음)",
                    meta.debt_asset,
                    format_usd_commas(def.repay_usd),
                    def.target_hf,
                );
                format!("{line1}\n{line2}\n{line3}")
            } else {
                format!("{line1}\n{line2}")
            };
            (full, "SuperGuard에서 열기".to_string())
        }
    };

    Ok(TelegramSendMessagePayload {
        chat_id: params.chat_id.clone(),
        text,
        parse_mode: "HTML".to_string(),
        disable_web_page_preview: true,
        reply_markup: InlineKeyboardMarkup {
            inline_keyboard: vec![vec![InlineKeyboardButton {
                text: button_label,
                url: deep_link,
            }]],
        },
    })
}

/// Format neutral `/watch` confirmation text in EN or KO.
pub fn format_watch_confirmation(
    wallet_address: &str,
    market_slug: &str,
    threshold_hf: f64,
    current_hf: f64,
    lang: AlertLang,
) -> Result<String, TelegramFormatError> {
    let meta = find_alert_market(market_slug)
        .ok_or_else(|| TelegramFormatError::UnknownMarket(market_slug.to_string()))?;
    let short_addr = truncate_address(wallet_address)?;

    let text = match lang {
        AlertLang::En => format!(
            "Watching {short_addr} on {} {MIDDLE_DOT} {}. I'll message you if HF drops below {threshold_hf:.2}. Current HF {current_hf:.2}. /stop to stop.",
            meta.protocol_display, meta.pair_label
        ),
        AlertLang::Ko => format!(
            "{} {MIDDLE_DOT} {}에서 {short_addr} 포지션을 지켜보고 있어요. HF가 {threshold_hf:.2} 아래로 내려가면 알려 드릴게요. 현재 HF {current_hf:.2}. 중지하려면 /stop을 보내세요.",
            meta.protocol_display, meta.pair_label
        ),
    };
    Ok(text)
}

/// Format neutral Recovery message text in EN or KO.
pub fn format_recovery_message(
    market_slug: &str,
    current_hf: f64,
    reset_level: f64,
    lang: AlertLang,
) -> Result<String, TelegramFormatError> {
    let meta = find_alert_market(market_slug)
        .ok_or_else(|| TelegramFormatError::UnknownMarket(market_slug.to_string()))?;

    let text = match lang {
        AlertLang::En => format!(
            "HF back to {current_hf:.2} on {} {MIDDLE_DOT} {} (above your {reset_level:.2} reset level)",
            meta.protocol_display, meta.pair_label
        ),
        AlertLang::Ko => format!(
            "{} {MIDDLE_DOT} {} 포지션 HF가 {current_hf:.2}로 회복했어요 (해제 기준 {reset_level:.2} 위)",
            meta.protocol_display, meta.pair_label
        ),
    };
    Ok(text)
}

/// Parsed Telegram bot command (read-only 1-way setup only).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BotCommand {
    Watch {
        address: String,
        chain: ChainId,
        market_slug: String,
        custom_threshold_hf: Option<f64>,
    },
    Stop,
}

/// Parse `/watch <0x_address> <ink|base> <market_slug> [hf<threshold>]` and `/stop`.
pub fn parse_bot_command(input: &str) -> Result<BotCommand, TelegramFormatError> {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    if tokens.is_empty() {
        return Err(TelegramFormatError::UnsupportedCommand(String::new()));
    }

    // Allow optional @BotName suffix on slash commands (e.g. `/stop@SuperGuardAlertBot`).
    let cmd = tokens[0].split('@').next().unwrap_or(tokens[0]);

    if cmd.eq_ignore_ascii_case("/stop") {
        if tokens.len() != 1 {
            return Err(TelegramFormatError::UnsupportedCommand(input.to_string()));
        }
        return Ok(BotCommand::Stop);
    }

    if !cmd.eq_ignore_ascii_case("/watch") {
        return Err(TelegramFormatError::UnsupportedCommand(
            tokens[0].to_string(),
        ));
    }

    if tokens.len() < 4 || tokens.len() > 5 {
        return Err(TelegramFormatError::UnsupportedCommand(input.to_string()));
    }

    let address = tokens[1].trim();
    if !is_valid_evm_address(address) {
        return Err(TelegramFormatError::InvalidAddress);
    }

    let chain_raw = tokens[2].to_ascii_lowercase();
    let chain = match chain_raw.as_str() {
        "ink" => ChainId::Ink,
        "base" => ChainId::Base,
        _ => return Err(TelegramFormatError::UnknownChain(tokens[2].to_string())),
    };

    let market_raw = tokens[3].to_ascii_lowercase();
    let meta = find_alert_market(&market_raw)
        .ok_or_else(|| TelegramFormatError::UnknownMarket(tokens[3].to_string()))?;
    if meta.chain != chain {
        return Err(TelegramFormatError::ChainMarketMismatch {
            chain: chain_raw,
            market: market_raw,
        });
    }

    let custom_threshold_hf = if let Some(&raw_thresh) = tokens.get(4) {
        let lower = raw_thresh.to_ascii_lowercase();
        let num_str = lower
            .strip_prefix("hf<")
            .ok_or_else(|| TelegramFormatError::InvalidThreshold(raw_thresh.to_string()))?;
        let parsed: f64 = num_str
            .parse()
            .map_err(|_| TelegramFormatError::InvalidThreshold(raw_thresh.to_string()))?;
        if !parsed.is_finite() || !(1.01..=5.00).contains(&parsed) {
            return Err(TelegramFormatError::ThresholdOutOfRange(
                raw_thresh.to_string(),
            ));
        }
        Some(parsed)
    } else {
        None
    };

    Ok(BotCommand::Watch {
        address: address.to_string(),
        chain,
        market_slug: meta.slug.to_string(),
        custom_threshold_hf,
    })
}

/// Alias for `parse_bot_command`.
pub fn parse_telegram_command(input: &str) -> Result<BotCommand, TelegramFormatError> {
    parse_bot_command(input)
}

/// Compute a privacy-preserving Keccak-256 hash ID for a watched EVM address.
///
/// Normalizes the address to lowercase before hashing so EIP-55 checksum variants
/// map to the same opaque identifier without storing any raw wallet address.
pub fn hash_wallet_id(wallet_address: &str) -> Result<String, TelegramFormatError> {
    let trimmed = wallet_address.trim();
    if !is_valid_evm_address(trimmed) {
        return Err(TelegramFormatError::InvalidAddress);
    }
    let normalized = trimmed.to_ascii_lowercase();
    let digest = keccak256(normalized.as_bytes());
    Ok(format!("keccak256:{digest:x}"))
}

/// Serializable snapshot of privacy-preserving alert KPIs (never contains raw addresses).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyKpiSnapshot {
    pub watched_count: usize,
    pub alerts_sent: u64,
    pub false_alerts_blocked: u64,
    pub hashed_wallet_ids: Vec<String>,
}

/// Privacy-first KPI tracker that stores ONLY hashed wallet IDs, never raw wallet addresses.
#[derive(Debug, Clone, Default)]
pub struct PrivacyKpiTracker {
    watched_hashes: HashSet<String>,
    alerts_sent: u64,
    false_alerts_blocked: u64,
}

impl PrivacyKpiTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_watch(&mut self, wallet_address: &str) -> Result<String, TelegramFormatError> {
        let hash_id = hash_wallet_id(wallet_address)?;
        self.watched_hashes.insert(hash_id.clone());
        Ok(hash_id)
    }

    pub fn unregister_watch(&mut self, wallet_address: &str) -> Result<bool, TelegramFormatError> {
        let hash_id = hash_wallet_id(wallet_address)?;
        Ok(self.watched_hashes.remove(&hash_id))
    }

    pub fn record_alert_sent(&mut self) {
        self.alerts_sent = self.alerts_sent.saturating_add(1);
    }

    pub fn record_false_alert_blocked(&mut self) {
        self.false_alerts_blocked = self.false_alerts_blocked.saturating_add(1);
    }

    pub fn watched_count(&self) -> usize {
        self.watched_hashes.len()
    }

    pub fn alerts_sent(&self) -> u64 {
        self.alerts_sent
    }

    pub fn false_alerts_blocked(&self) -> u64 {
        self.false_alerts_blocked
    }

    pub fn snapshot(&self) -> PrivacyKpiSnapshot {
        let mut ids: Vec<String> = self.watched_hashes.iter().cloned().collect();
        ids.sort();
        PrivacyKpiSnapshot {
            watched_count: self.watched_hashes.len(),
            alerts_sent: self.alerts_sent,
            false_alerts_blocked: self.false_alerts_blocked,
            hashed_wallet_ids: ids,
        }
    }
}
