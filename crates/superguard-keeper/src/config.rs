use alloy::primitives::{address, Address};
use serde::{Deserialize, Serialize};

/// Supported SuperGuard Stage 1 chains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u64)]
pub enum ChainId {
    Ink = 57073,
    Base = 8453,
}

impl ChainId {
    pub const fn as_u64(self) -> u64 {
        self as u64
    }

    pub const fn default_rpc_url(self) -> &'static str {
        match self {
            Self::Ink => INK_DEFAULT_RPC_URL,
            Self::Base => BASE_DEFAULT_RPC_URL,
        }
    }
}

/// Canonical public read-only RPC endpoints.
pub const INK_DEFAULT_RPC_URL: &str = "https://rpc-gel.inkonchain.com";
pub const BASE_DEFAULT_RPC_URL: &str = "https://mainnet.base.org";

/// Ink (57073) Tydro (Aave V3 fork) canonical mainnet contract addresses.
pub const INK_TYDRO_POOL: Address = address!("BfF9343Df8680Fa4B7a04a3F0265965a5fEb60c4");
pub const INK_TYDRO_POOL_ADDRESSES_PROVIDER: Address =
    address!("971E5b3cD02E6cCB5C0F4dA3D165aC1d979499b8");
pub const INK_TYDRO_PROTOCOL_DATA_PROVIDER: Address =
    address!("91F1430839de4a8b53b9B1fd2A869F7aDAFdA803");

/// Base (8453) Morpho Blue singleton canonical mainnet contract address.
pub const BASE_MORPHO_BLUE: Address = address!("BBBBBbbBBb9cC5e90e3b3Af64bdAF62C37EEFFCb");

/// Lending protocol adapter type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProtocolKind {
    TydroAaveV3,
    MorphoBlue,
}

impl ProtocolKind {
    pub const fn chain_id(self) -> ChainId {
        match self {
            Self::TydroAaveV3 => ChainId::Ink,
            Self::MorphoBlue => ChainId::Base,
        }
    }

    pub const fn canonical_target(self) -> Address {
        match self {
            Self::TydroAaveV3 => INK_TYDRO_POOL,
            Self::MorphoBlue => BASE_MORPHO_BLUE,
        }
    }
}

/// Collateral correlation / efficiency mode for hysteresis thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MarketMode {
    Standard,
    EMode,
}

/// Tier thresholds for a given market mode.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TierThresholds {
    pub tier1_hf: f64,
    pub tier2_hf: f64,
    pub tier3_hf: f64,
    pub tier2_target_hf: f64,
    pub tier3_target_hf: f64,
}

/// Fable 5.2 Stage 1 keeper configuration (hysteresis + 5 hard guards + ERC-8021 codes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeeperConfig {
    pub standard: TierThresholds,
    pub e_mode: TierThresholds,
    /// Tier 1 alert probability trigger (5-day liquidation probability >= 10%).
    pub tier1_p_liq_5d: f64,
    /// Tier 2 hysteresis: minimum consecutive blocks below tier2_hf.
    pub tier2_min_consecutive_blocks: u32,
    /// Tier 2 hysteresis: minimum sustained duration in seconds below tier2_hf.
    pub tier2_min_duration_sec: u64,
    /// G1: max allowed |oracle - twap| / twap before halting (3.0%).
    pub max_oracle_divergence_ratio: f64,
    /// G2: max slippage in bps for Tier 2 Auto-Defend (50 bps).
    pub max_slippage_bps_t2: u32,
    /// G2: max slippage in bps for Tier 3 Emergency (100 bps).
    pub max_slippage_bps_t3: u32,
    /// G2: minimum required Health Factor improvement after eth_call pre-simulation (+0.10).
    pub min_hf_improvement: f64,
    /// G3: minimum interval between actions on the same position (180s; Tier 3 bypasses).
    pub min_action_interval_sec: u64,
    /// G3: maximum actions per 24h rolling window on the same position (6).
    pub max_actions_per_24h: usize,
    /// G4: hard USD gas ceiling for Tier 2.
    pub max_gas_usd_t2: f64,
    /// G4: relaxed USD gas ceiling for Tier 3 Emergency.
    pub max_gas_usd_t3: f64,
    /// G4: max ratio of tx gas cost to avoided liquidation penalty in Tier 2 (20%).
    pub max_gas_penalty_share: f64,
    /// G5: ERC-8021 Schema 0 builder attribution codes appended to defense calldata.
    pub builder_codes: Vec<String>,
}

impl Default for KeeperConfig {
    fn default() -> Self {
        Self {
            standard: TierThresholds {
                tier1_hf: 1.35,
                tier2_hf: 1.20,
                tier3_hf: 1.08,
                tier2_target_hf: 1.45,
                tier3_target_hf: 1.30,
            },
            e_mode: TierThresholds {
                tier1_hf: 1.07,
                tier2_hf: 1.04,
                tier3_hf: 1.02,
                tier2_target_hf: 1.10,
                tier3_target_hf: 1.08,
            },
            tier1_p_liq_5d: 0.10,
            tier2_min_consecutive_blocks: 2,
            tier2_min_duration_sec: 15,
            max_oracle_divergence_ratio: 0.03,
            max_slippage_bps_t2: 50,
            max_slippage_bps_t3: 100,
            min_hf_improvement: 0.10,
            min_action_interval_sec: 180,
            max_actions_per_24h: 6,
            max_gas_usd_t2: 25.0,
            max_gas_usd_t3: 150.0,
            max_gas_penalty_share: 0.20,
            builder_codes: vec!["superguard".to_string()],
        }
    }
}

impl KeeperConfig {
    pub const fn thresholds(&self, mode: MarketMode) -> TierThresholds {
        match mode {
            MarketMode::Standard => self.standard,
            MarketMode::EMode => self.e_mode,
        }
    }
}
