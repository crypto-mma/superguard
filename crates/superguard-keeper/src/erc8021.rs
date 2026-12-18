use alloy::primitives::{keccak256, Address, Bytes, FixedBytes, U256};
use alloy::sol;
use alloy::sol_types::{SolCall, SolValue};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::ProtocolKind;

/// ERC-8021 canonical 16-byte marker: `0x8021` repeated 8 times.
pub const ERC8021_MARKER: [u8; 16] = [
    0x80, 0x21, 0x80, 0x21, 0x80, 0x21, 0x80, 0x21, 0x80, 0x21, 0x80, 0x21, 0x80, 0x21, 0x80, 0x21,
];

/// ERC-8021 Schema 0 identifier (canonical builder codes).
pub const ERC8021_SCHEMA_ID_CANONICAL: u8 = 0x00;

/// Minimum ERC-8021 Schema 0 suffix length: codes_len(1) + schema_id(1) + marker(16).
pub const ERC8021_MIN_SUFFIX_LEN: usize = 18;

// Scoped allowlist ONLY: Aave V3 / Tydro repay & supply, Morpho Blue repay & supplyCollateral.
// Zero withdrawal or arbitrary transfer encoders exist in this crate.
sol! {
    #[derive(Debug, PartialEq, Eq)]
    interface ITydroPool {
        function repay(
            address asset,
            uint256 amount,
            uint256 interestRateMode,
            address onBehalfOf
        ) external returns (uint256);

        function supply(
            address asset,
            uint256 amount,
            address onBehalfOf,
            uint16 referralCode
        ) external;
    }

    #[derive(Debug, PartialEq, Eq)]
    interface IMorphoBlue {
        struct MarketParams {
            address loanToken;
            address collateralToken;
            address oracle;
            address irm;
            uint256 lltv;
        }

        function repay(
            MarketParams memory marketParams,
            uint256 assets,
            uint256 shares,
            address onBehalfOf,
            bytes memory data
        ) external returns (uint256 assetsRepaid, uint256 sharesRepaid);

        function supplyCollateral(
            MarketParams memory marketParams,
            uint256 assets,
            address onBehalfOf,
            bytes memory data
        ) external;
    }
}

/// Allowlisted 4-byte selectors derived directly from `alloy::sol!`.
pub const SELECTOR_TYDRO_REPAY: [u8; 4] = ITydroPool::repayCall::SELECTOR;
pub const SELECTOR_TYDRO_SUPPLY: [u8; 4] = ITydroPool::supplyCall::SELECTOR;
pub const SELECTOR_MORPHO_REPAY: [u8; 4] = IMorphoBlue::repayCall::SELECTOR;
pub const SELECTOR_MORPHO_SUPPLY_COLLATERAL: [u8; 4] = IMorphoBlue::supplyCollateralCall::SELECTOR;

/// Well-known forbidden selectors explicitly identified on rejection.
/// Note: these are selector constants ONLY; no encoder exists for any of them.
pub const FORBIDDEN_ERC20_TRANSFER: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb]; // transfer(address,uint256)
pub const FORBIDDEN_ERC20_TRANSFER_FROM: [u8; 4] = [0x23, 0xb8, 0x72, 0xdd]; // transferFrom(address,address,uint256)
pub const FORBIDDEN_AAVE_WITHDRAW: [u8; 4] = [0x69, 0x32, 0x8d, 0xec]; // withdraw(address,uint256,address)
pub const FORBIDDEN_MORPHO_WITHDRAW: [u8; 4] = [0x5c, 0x2b, 0xea, 0x49]; // withdraw(MarketParams,uint256,uint256,address,address)
pub const FORBIDDEN_MORPHO_WITHDRAW_COLLATERAL: [u8; 4] = [0x87, 0x20, 0x31, 0x6d]; // withdrawCollateral(MarketParams,uint256,address,address)

/// Morpho Blue market identifier tuple for ABI encoding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MorphoMarketParams {
    pub loan_token: Address,
    pub collateral_token: Address,
    pub oracle: Address,
    pub irm: Address,
    pub lltv: U256,
}

impl MorphoMarketParams {
    /// Computes the canonical Morpho Blue market ID (`keccak256(abi.encode(MarketParams))`).
    pub fn market_id(&self) -> FixedBytes<32> {
        let encoded = IMorphoBlue::MarketParams::from(self).abi_encode();
        keccak256(encoded)
    }
}

impl From<&MorphoMarketParams> for IMorphoBlue::MarketParams {
    fn from(params: &MorphoMarketParams) -> Self {
        Self {
            loanToken: params.loan_token,
            collateralToken: params.collateral_token,
            oracle: params.oracle,
            irm: params.irm,
            lltv: params.lltv,
        }
    }
}

/// Strictly scoped non-custodial defense actions permitted by G5.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefenseAction {
    TydroRepay {
        asset: Address,
        amount: U256,
        interest_rate_mode: U256,
        on_behalf_of: Address,
    },
    TydroSupply {
        asset: Address,
        amount: U256,
        on_behalf_of: Address,
        referral_code: u16,
    },
    MorphoRepay {
        market_params: MorphoMarketParams,
        assets: U256,
        shares: U256,
        on_behalf_of: Address,
    },
    MorphoSupplyCollateral {
        market_params: MorphoMarketParams,
        assets: U256,
        on_behalf_of: Address,
    },
}

impl DefenseAction {
    pub const fn protocol(&self) -> ProtocolKind {
        match self {
            Self::TydroRepay { .. } | Self::TydroSupply { .. } => ProtocolKind::TydroAaveV3,
            Self::MorphoRepay { .. } | Self::MorphoSupplyCollateral { .. } => {
                ProtocolKind::MorphoBlue
            }
        }
    }

    pub const fn on_behalf_of(&self) -> Address {
        match self {
            Self::TydroRepay { on_behalf_of, .. }
            | Self::TydroSupply { on_behalf_of, .. }
            | Self::MorphoRepay { on_behalf_of, .. }
            | Self::MorphoSupplyCollateral { on_behalf_of, .. } => *on_behalf_of,
        }
    }

    pub const fn kind_label(&self) -> &'static str {
        match self {
            Self::TydroRepay { .. } => "tydro_repay",
            Self::TydroSupply { .. } => "tydro_supply",
            Self::MorphoRepay { .. } => "morpho_repay",
            Self::MorphoSupplyCollateral { .. } => "morpho_supply_collateral",
        }
    }
}

/// Errors raised by G5 allowlist verification or ERC-8021 Schema 0 encoding/decoding.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum Erc8021Error {
    #[error("calldata too short ({len} bytes, need at least 4)")]
    CalldataTooShort { len: usize },
    #[error("forbidden selector 0x{selector_hex}: {reason}")]
    ForbiddenSelector {
        selector: [u8; 4],
        selector_hex: String,
        reason: String,
    },
    #[error("selector 0x{selector_hex} is not in allowlist for {protocol:?}")]
    UnknownSelector {
        selector: [u8; 4],
        selector_hex: String,
        protocol: ProtocolKind,
    },
    #[error("non-custodial owner mismatch: onBehalfOf {actual} != position owner {expected}")]
    OwnerMismatch { actual: Address, expected: Address },
    #[error("defense action amount must be non-zero")]
    ZeroAmount,
    #[error("ERC-8021 builder codes list cannot be empty")]
    EmptyCodes,
    #[error("ERC-8021 builder code '{code}' is invalid (must be non-empty printable ASCII without commas)")]
    InvalidBuilderCode { code: String },
    #[error("ERC-8021 encoded codes length {len} exceeds 255 bytes")]
    CodesTooLong { len: usize },
    #[error("ERC-8021 suffix missing or truncated")]
    MissingOrTruncatedSuffix,
    #[error("ERC-8021 marker mismatch")]
    InvalidMarker,
    #[error("unsupported ERC-8021 schema_id 0x{schema_id:02x} (expected 0x00)")]
    UnsupportedSchemaId { schema_id: u8 },
    #[error("ERC-8021 codes_len {codes_len} invalid for payload length {total_len}")]
    InvalidCodesLength { codes_len: usize, total_len: usize },
    #[error("ERC-8021 codes bytes are not valid ASCII")]
    InvalidCodesEncoding,
}

/// Result of decoding an ERC-8021 Schema 0 suffixed calldata payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedErc8021Calldata {
    pub abi_prefix: Vec<u8>,
    pub codes: Vec<String>,
    pub schema_id: u8,
    pub suffix_len: usize,
}

/// Verified allowlisted defense calldata with ERC-8021 Schema 0 tail suffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardedCalldata {
    pub protocol: ProtocolKind,
    pub selector: [u8; 4],
    pub abi_calldata: Vec<u8>,
    pub full_calldata: Vec<u8>,
    pub codes: Vec<String>,
}

fn hex_selector(selector: [u8; 4]) -> String {
    format!(
        "{:02x}{:02x}{:02x}{:02x}",
        selector[0], selector[1], selector[2], selector[3]
    )
}

/// Identify explicitly forbidden asset-draining selectors.
pub fn describe_forbidden_selector(selector: [u8; 4]) -> Option<&'static str> {
    match selector {
        FORBIDDEN_ERC20_TRANSFER => Some("ERC-20 transfer(address,uint256) is forbidden"),
        FORBIDDEN_ERC20_TRANSFER_FROM => {
            Some("ERC-20 transferFrom(address,address,uint256) is forbidden")
        }
        FORBIDDEN_AAVE_WITHDRAW => Some("Aave/Tydro withdraw(address,uint256,address) is forbidden"),
        FORBIDDEN_MORPHO_WITHDRAW => Some("Morpho Blue withdraw(...) is forbidden"),
        FORBIDDEN_MORPHO_WITHDRAW_COLLATERAL => {
            Some("Morpho Blue withdrawCollateral(...) is forbidden")
        }
        _ => None,
    }
}

/// Validate that raw calldata starts with an allowlisted selector for `protocol`.
///
/// Rejects transfer, transferFrom, withdraw, withdrawCollateral, and any unknown selector.
pub fn validate_allowlisted_selector(
    protocol: ProtocolKind,
    calldata: &[u8],
) -> Result<[u8; 4], Erc8021Error> {
    if calldata.len() < 4 {
        return Err(Erc8021Error::CalldataTooShort {
            len: calldata.len(),
        });
    }
    let selector: [u8; 4] = [calldata[0], calldata[1], calldata[2], calldata[3]];

    if let Some(reason) = describe_forbidden_selector(selector) {
        return Err(Erc8021Error::ForbiddenSelector {
            selector,
            selector_hex: hex_selector(selector),
            reason: reason.to_string(),
        });
    }

    let allowed = match protocol {
        ProtocolKind::TydroAaveV3 => {
            selector == SELECTOR_TYDRO_REPAY || selector == SELECTOR_TYDRO_SUPPLY
        }
        ProtocolKind::MorphoBlue => {
            selector == SELECTOR_MORPHO_REPAY || selector == SELECTOR_MORPHO_SUPPLY_COLLATERAL
        }
    };

    if !allowed {
        return Err(Erc8021Error::UnknownSelector {
            selector,
            selector_hex: hex_selector(selector),
            protocol,
        });
    }

    Ok(selector)
}

/// Encode an allowlisted defense action using real `alloy::sol!` ABI encoding.
pub fn encode_allowlisted_abi(
    action: &DefenseAction,
    expected_owner: Address,
) -> Result<Vec<u8>, Erc8021Error> {
    let actual_owner = action.on_behalf_of();
    if actual_owner != expected_owner {
        return Err(Erc8021Error::OwnerMismatch {
            actual: actual_owner,
            expected: expected_owner,
        });
    }

    let encoded = match action {
        DefenseAction::TydroRepay {
            asset,
            amount,
            interest_rate_mode,
            on_behalf_of,
        } => {
            if amount.is_zero() {
                return Err(Erc8021Error::ZeroAmount);
            }
            ITydroPool::repayCall {
                asset: *asset,
                amount: *amount,
                interestRateMode: *interest_rate_mode,
                onBehalfOf: *on_behalf_of,
            }
            .abi_encode()
        }
        DefenseAction::TydroSupply {
            asset,
            amount,
            on_behalf_of,
            referral_code,
        } => {
            if amount.is_zero() {
                return Err(Erc8021Error::ZeroAmount);
            }
            ITydroPool::supplyCall {
                asset: *asset,
                amount: *amount,
                onBehalfOf: *on_behalf_of,
                referralCode: *referral_code,
            }
            .abi_encode()
        }
        DefenseAction::MorphoRepay {
            market_params,
            assets,
            shares,
            on_behalf_of,
        } => {
            if assets.is_zero() && shares.is_zero() {
                return Err(Erc8021Error::ZeroAmount);
            }
            IMorphoBlue::repayCall {
                marketParams: IMorphoBlue::MarketParams::from(market_params),
                assets: *assets,
                shares: *shares,
                onBehalfOf: *on_behalf_of,
                data: Bytes::new(),
            }
            .abi_encode()
        }
        DefenseAction::MorphoSupplyCollateral {
            market_params,
            assets,
            on_behalf_of,
        } => {
            if assets.is_zero() {
                return Err(Erc8021Error::ZeroAmount);
            }
            IMorphoBlue::supplyCollateralCall {
                marketParams: IMorphoBlue::MarketParams::from(market_params),
                assets: *assets,
                onBehalfOf: *on_behalf_of,
                data: Bytes::new(),
            }
            .abi_encode()
        }
    };

    validate_allowlisted_selector(action.protocol(), &encoded)?;
    Ok(encoded)
}

/// Encode ERC-8021 Schema 0 tail suffix:
/// `[codes_ascii_comma][codes_len:1B][schema_id:1B=0x00][marker:16B=0x8021*8]`.
pub fn encode_erc8021_schema0_suffix(codes: &[String]) -> Result<Vec<u8>, Erc8021Error> {
    if codes.is_empty() {
        return Err(Erc8021Error::EmptyCodes);
    }

    for code in codes {
        if code.is_empty()
            || code.contains(',')
            || !code.bytes().all(|b| (0x20..=0x7E).contains(&b))
        {
            return Err(Erc8021Error::InvalidBuilderCode { code: code.clone() });
        }
    }

    let joined = codes.join(",");
    let joined_bytes = joined.as_bytes();
    if joined_bytes.len() > u8::MAX as usize {
        return Err(Erc8021Error::CodesTooLong {
            len: joined_bytes.len(),
        });
    }

    let mut suffix = Vec::with_capacity(joined_bytes.len() + ERC8021_MIN_SUFFIX_LEN);
    suffix.extend_from_slice(joined_bytes);
    suffix.push(joined_bytes.len() as u8);
    suffix.push(ERC8021_SCHEMA_ID_CANONICAL);
    suffix.extend_from_slice(&ERC8021_MARKER);
    Ok(suffix)
}

/// Append ERC-8021 Schema 0 tail suffix to the end of `abi_calldata` ONLY.
pub fn append_erc8021_schema0(
    abi_calldata: &[u8],
    codes: &[String],
) -> Result<Vec<u8>, Erc8021Error> {
    let suffix = encode_erc8021_schema0_suffix(codes)?;
    let mut full = Vec::with_capacity(abi_calldata.len() + suffix.len());
    full.extend_from_slice(abi_calldata);
    full.extend_from_slice(&suffix);
    Ok(full)
}

/// Decode ERC-8021 Schema 0 tail suffix from calldata and return the exact ABI prefix.
pub fn decode_erc8021_schema0(full_calldata: &[u8]) -> Result<DecodedErc8021Calldata, Erc8021Error> {
    let total_len = full_calldata.len();
    if total_len < ERC8021_MIN_SUFFIX_LEN {
        return Err(Erc8021Error::MissingOrTruncatedSuffix);
    }

    let marker_start = total_len - 16;
    if full_calldata[marker_start..] != ERC8021_MARKER {
        return Err(Erc8021Error::InvalidMarker);
    }

    let schema_id = full_calldata[marker_start - 1];
    if schema_id != ERC8021_SCHEMA_ID_CANONICAL {
        return Err(Erc8021Error::UnsupportedSchemaId { schema_id });
    }

    let codes_len = full_calldata[marker_start - 2] as usize;
    let suffix_len = codes_len + ERC8021_MIN_SUFFIX_LEN;
    if codes_len == 0 || suffix_len > total_len {
        return Err(Erc8021Error::InvalidCodesLength {
            codes_len,
            total_len,
        });
    }

    let codes_start = total_len - suffix_len;
    let codes_slice = &full_calldata[codes_start..marker_start - 2];
    if !codes_slice.iter().all(|b| (0x20..=0x7E).contains(b)) {
        return Err(Erc8021Error::InvalidCodesEncoding);
    }

    let codes_str =
        std::str::from_utf8(codes_slice).map_err(|_| Erc8021Error::InvalidCodesEncoding)?;
    let codes: Vec<String> = codes_str.split(',').map(str::to_string).collect();
    if codes.iter().any(|c| c.is_empty()) {
        return Err(Erc8021Error::InvalidCodesEncoding);
    }

    Ok(DecodedErc8021Calldata {
        abi_prefix: full_calldata[..codes_start].to_vec(),
        codes,
        schema_id,
        suffix_len,
    })
}

/// G5 full pipeline: encode allowlisted ABI call, append ERC-8021 Schema 0 suffix,
/// and verify round-trip decode + bit-exact ABI prefix preservation.
pub fn build_guarded_calldata(
    action: &DefenseAction,
    expected_owner: Address,
    builder_codes: &[String],
) -> Result<GuardedCalldata, Erc8021Error> {
    let abi_calldata = encode_allowlisted_abi(action, expected_owner)?;
    let selector = validate_allowlisted_selector(action.protocol(), &abi_calldata)?;
    let full_calldata = append_erc8021_schema0(&abi_calldata, builder_codes)?;

    // Self-check round-trip integrity before returning.
    let decoded = decode_erc8021_schema0(&full_calldata)?;
    debug_assert_eq!(decoded.abi_prefix, abi_calldata);
    debug_assert_eq!(decoded.codes, builder_codes);
    if decoded.abi_prefix != abi_calldata || decoded.codes != builder_codes {
        return Err(Erc8021Error::InvalidCodesEncoding);
    }

    Ok(GuardedCalldata {
        protocol: action.protocol(),
        selector,
        abi_calldata,
        full_calldata,
        codes: decoded.codes,
    })
}
