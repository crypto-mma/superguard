//! SuperGuard Stage 1 dry-run collateral defense keeper.
//!
//! Implements Fable 5.2 3-tier hysteresis, 5 hard safety guards (G1-G5),
//! ERC-8021 Schema 0 calldata attribution, and strictly read-only Alloy RPC
//! interfaces for Ink Tydro (57073) and Base Morpho Blue (8453).

pub mod config;
pub mod erc8021;
pub mod guards;
pub mod hysteresis;
pub mod keeper;
pub mod math;
pub mod rpc;

pub use config::{
    ChainId, KeeperConfig, MarketMode, ProtocolKind, TierThresholds, BASE_DEFAULT_RPC_URL,
    BASE_MORPHO_BLUE, INK_DEFAULT_RPC_URL, INK_TYDRO_POOL, INK_TYDRO_POOL_ADDRESSES_PROVIDER,
    INK_TYDRO_PROTOCOL_DATA_PROVIDER,
};
pub use erc8021::{
    append_erc8021_schema0, build_guarded_calldata, decode_erc8021_schema0, encode_allowlisted_abi,
    encode_erc8021_schema0_suffix, validate_allowlisted_selector, DecodedErc8021Calldata,
    DefenseAction, Erc8021Error, GuardedCalldata, MorphoMarketParams, ERC8021_MARKER,
    ERC8021_SCHEMA_ID_CANONICAL,
};
pub use guards::{
    CooldownOrCapKind, HaltReason, PositionGuardRegistry, SimulationClient, SimulationRequest,
    SimulationResult,
};
pub use hysteresis::{
    evaluate_hysteresis, AlertReason, DefenseTier, HysteresisDecision, HysteresisInput,
    HysteresisState,
};
pub use keeper::{
    AuditLogEntry, DecisionOutcome, DefenseStrategy, DryRunTxPlan, KeeperEngine,
    ProtocolCallContext, PositionSnapshot,
};
pub use rpc::{
    verify_live_canonical_addresses, MorphoMarketSnapshot, MorphoPositionSnapshot,
    OnChainAddressReport, ReadOnlyRpcClient, RpcError, TydroAccountSnapshot,
};
