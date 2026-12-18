use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex as StdMutex};

use alloy::primitives::{Address, Bytes};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

use crate::config::{KeeperConfig, ProtocolKind};
use crate::erc8021::{
    build_guarded_calldata, validate_allowlisted_selector, DefenseAction, Erc8021Error,
    GuardedCalldata,
};
use crate::hysteresis::DefenseTier;

/// Rolling window for G3 daily action cap (24 hours in seconds).
pub const SECONDS_PER_24H: u64 = 86_400;

/// Specific G3 guard violation detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CooldownOrCapKind {
    PositionMutexLocked,
    CooldownActive {
        elapsed_sec: u64,
        min_interval_sec: u64,
    },
    DailyCapReached {
        actions_in_24h: usize,
        max_per_24h: usize,
    },
}

/// Hard safety guard halt reasons (G1 through G5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HaltReason {
    /// G1: |oracle - twap| / twap > max_oracle_divergence_ratio (3.0%).
    OracleDivergence {
        oracle_price: f64,
        twap_price: f64,
        divergence_ratio: f64,
        max_ratio: f64,
    },
    /// G2a: expected slippage exceeds tier cap (50 bps T2 / 100 bps T3).
    SlippageExceeded {
        expected_slippage_bps: u32,
        max_slippage_bps: u32,
        tier: DefenseTier,
    },
    /// G2b: eth_call pre-simulation did not achieve HF_after >= HF_before + 0.10.
    InsufficientHfImprovement {
        hf_before: f64,
        hf_after: f64,
        min_improvement: f64,
    },
    /// G2c: eth_call pre-simulation reverted or failed to execute.
    SimulationFailed { message: String },
    /// G3: per-position mutex locked, cooldown (<180s on T2), or 24h cap (6 actions) reached.
    CooldownOrCap {
        position_id: String,
        kind: CooldownOrCapKind,
    },
    /// G4: Tier 2 gas exceeds min(max_gas_usd, 0.20 * avoided_liquidation_penalty_usd) or T3 ceiling.
    UneconomicGas {
        tx_gas_usd: f64,
        gas_cap_usd: f64,
        avoided_liquidation_penalty_usd: f64,
        tier: DefenseTier,
    },
    /// G5a: selector rejected by scoped allowlist or non-custodial owner mismatch.
    ForbiddenSelector { reason: String },
    /// G5b: ERC-8021 Schema 0 suffix encoding or verification failed.
    InvalidErc8021Suffix { reason: String },
    /// G5c: target contract address does not match the canonical protocol contract.
    UnexpectedTargetContract {
        protocol: ProtocolKind,
        actual: Address,
        expected: Address,
    },
}

impl From<Erc8021Error> for HaltReason {
    fn from(err: Erc8021Error) -> Self {
        match err {
            Erc8021Error::CalldataTooShort { .. }
            | Erc8021Error::ForbiddenSelector { .. }
            | Erc8021Error::UnknownSelector { .. }
            | Erc8021Error::OwnerMismatch { .. }
            | Erc8021Error::ZeroAmount => Self::ForbiddenSelector {
                reason: err.to_string(),
            },
            Erc8021Error::EmptyCodes
            | Erc8021Error::InvalidBuilderCode { .. }
            | Erc8021Error::CodesTooLong { .. }
            | Erc8021Error::MissingOrTruncatedSuffix
            | Erc8021Error::InvalidMarker
            | Erc8021Error::UnsupportedSchemaId { .. }
            | Erc8021Error::InvalidCodesLength { .. }
            | Erc8021Error::InvalidCodesEncoding => Self::InvalidErc8021Suffix {
                reason: err.to_string(),
            },
        }
    }
}

/// Request passed to a G2 `SimulationClient` (`eth_call` dry-run pre-simulation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationRequest {
    pub position_id: String,
    pub protocol: ProtocolKind,
    pub from: Address,
    pub to: Address,
    pub calldata: Bytes,
    pub hf_before: f64,
    pub target_hf: f64,
}

/// Outcome returned by a G2 `SimulationClient`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub hf_before: f64,
    pub hf_after: f64,
    pub gas_used: u64,
    pub revert_reason: Option<String>,
}

/// Trait abstracting `eth_call` pre-simulation for G2.
#[async_trait]
pub trait SimulationClient: Send + Sync {
    async fn simulate_defense(&self, req: &SimulationRequest) -> Result<SimulationResult, String>;
}

/// G1: Oracle vs TWAP divergence cross-check.
/// Halts if `|oracle - twap| / twap > max_oracle_divergence_ratio` (default 3.0%).
pub fn check_g1_oracle_twap(
    oracle_price: f64,
    twap_price: f64,
    max_divergence_ratio: f64,
) -> Result<f64, HaltReason> {
    if !oracle_price.is_finite()
        || !twap_price.is_finite()
        || oracle_price <= 0.0
        || twap_price <= 0.0
    {
        return Err(HaltReason::OracleDivergence {
            oracle_price,
            twap_price,
            divergence_ratio: f64::INFINITY,
            max_ratio: max_divergence_ratio,
        });
    }

    let divergence = (oracle_price - twap_price).abs() / twap_price;
    if divergence > max_divergence_ratio {
        return Err(HaltReason::OracleDivergence {
            oracle_price,
            twap_price,
            divergence_ratio: divergence,
            max_ratio: max_divergence_ratio,
        });
    }
    Ok(divergence)
}

/// G2a: Slippage cap check (50 bps for Tier 2, 100 bps for Tier 3).
pub fn check_g2_slippage(
    tier: DefenseTier,
    expected_slippage_bps: u32,
    config: &KeeperConfig,
) -> Result<(), HaltReason> {
    let max_slippage_bps = match tier {
        DefenseTier::Tier3Emergency => config.max_slippage_bps_t3,
        _ => config.max_slippage_bps_t2,
    };
    if expected_slippage_bps > max_slippage_bps {
        return Err(HaltReason::SlippageExceeded {
            expected_slippage_bps,
            max_slippage_bps,
            tier,
        });
    }
    Ok(())
}

/// G2b: Run `eth_call` pre-simulation and enforce `HF_after >= HF_before + min_hf_improvement`.
pub async fn check_g2_pre_simulation(
    sim: &dyn SimulationClient,
    req: &SimulationRequest,
    min_hf_improvement: f64,
) -> Result<SimulationResult, HaltReason> {
    let result = sim
        .simulate_defense(req)
        .await
        .map_err(|message| HaltReason::SimulationFailed { message })?;

    if let Some(reason) = result.revert_reason {
        return Err(HaltReason::SimulationFailed { message: reason });
    }

    // Small epsilon (1e-12) prevents IEEE-754 boundary rounding artifacts such as 1.25 - 1.15.
    if !result.hf_after.is_finite()
        || result.hf_after + 1e-12 < result.hf_before + min_hf_improvement
    {
        return Err(HaltReason::InsufficientHfImprovement {
            hf_before: result.hf_before,
            hf_after: result.hf_after,
            min_improvement: min_hf_improvement,
        });
    }

    Ok(result)
}

/// G3: Per-position mutex + 180s cooldown (T3 bypass) + 6 actions / 24h cap.
#[derive(Debug, Default)]
pub struct PositionGuardRegistry {
    locks: StdMutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    action_history: StdMutex<HashMap<String, VecDeque<u64>>>,
}

impl PositionGuardRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Try to acquire the exclusive per-position mutex without blocking.
    /// Returns `HaltReason::CooldownOrCap(PositionMutexLocked)` if another task holds it.
    pub fn try_acquire_lock(&self, position_id: &str) -> Result<OwnedMutexGuard<()>, HaltReason> {
        let lock_arc = {
            let mut locks = self.locks.lock().expect("position lock table poisoned");
            locks
                .entry(position_id.to_string())
                .or_insert_with(|| Arc::new(AsyncMutex::new(())))
                .clone()
        };

        lock_arc
            .try_lock_owned()
            .map_err(|_| HaltReason::CooldownOrCap {
                position_id: position_id.to_string(),
                kind: CooldownOrCapKind::PositionMutexLocked,
            })
    }

    /// Check cooldown (`min_action_interval_sec = 180`, bypassed on Tier 3) and 24h cap (`6`).
    pub fn check_cooldown_and_cap(
        &self,
        position_id: &str,
        tier: DefenseTier,
        now_ts: u64,
        config: &KeeperConfig,
    ) -> Result<(), HaltReason> {
        let mut history_map = self
            .action_history
            .lock()
            .expect("action history table poisoned");
        let entries = history_map.entry(position_id.to_string()).or_default();

        // Prune timestamps strictly older than 24h rolling window.
        while let Some(&oldest) = entries.front() {
            if now_ts.saturating_sub(oldest) >= SECONDS_PER_24H {
                entries.pop_front();
            } else {
                break;
            }
        }

        // Daily cap applies to both Tier 2 and Tier 3.
        if entries.len() >= config.max_actions_per_24h {
            return Err(HaltReason::CooldownOrCap {
                position_id: position_id.to_string(),
                kind: CooldownOrCapKind::DailyCapReached {
                    actions_in_24h: entries.len(),
                    max_per_24h: config.max_actions_per_24h,
                },
            });
        }

        // Cooldown applies to Tier 2; Tier 3 Emergency bypasses cooldown.
        if tier != DefenseTier::Tier3Emergency {
            if let Some(&last_ts) = entries.back() {
                let elapsed_sec = now_ts.saturating_sub(last_ts);
                if elapsed_sec < config.min_action_interval_sec {
                    return Err(HaltReason::CooldownOrCap {
                        position_id: position_id.to_string(),
                        kind: CooldownOrCapKind::CooldownActive {
                            elapsed_sec,
                            min_interval_sec: config.min_action_interval_sec,
                        },
                    });
                }
            }
        }

        Ok(())
    }

    /// Record a completed dry-run defense action timestamp for rolling cooldown/cap checks.
    pub fn record_action(&self, position_id: &str, now_ts: u64) {
        let mut history_map = self
            .action_history
            .lock()
            .expect("action history table poisoned");
        let entries = history_map.entry(position_id.to_string()).or_default();
        while let Some(&oldest) = entries.front() {
            if now_ts.saturating_sub(oldest) >= SECONDS_PER_24H {
                entries.pop_front();
            } else {
                break;
            }
        }
        entries.push_back(now_ts);
    }

    /// Return current count of actions within the 24h window relative to `now_ts`.
    pub fn actions_in_24h(&self, position_id: &str, now_ts: u64) -> usize {
        let history_map = self
            .action_history
            .lock()
            .expect("action history table poisoned");
        history_map.get(position_id).map_or(0, |entries| {
            entries
                .iter()
                .filter(|&&ts| now_ts.saturating_sub(ts) < SECONDS_PER_24H)
                .count()
        })
    }
}

/// G4: Gas economics cut.
/// - Tier 2: `tx_gas_usd <= min(max_gas_usd_t2, 0.20 * avoided_liquidation_penalty_usd)`.
/// - Tier 3 Emergency: relaxed gas cap (`max_gas_usd_t3`).
pub fn check_g4_gas_economics(
    tier: DefenseTier,
    tx_gas_usd: f64,
    avoided_liquidation_penalty_usd: f64,
    config: &KeeperConfig,
) -> Result<f64, HaltReason> {
    let gas_cap_usd = match tier {
        DefenseTier::Tier3Emergency => config.max_gas_usd_t3,
        _ => config
            .max_gas_usd_t2
            .min(config.max_gas_penalty_share * avoided_liquidation_penalty_usd.max(0.0)),
    };

    if !tx_gas_usd.is_finite() || tx_gas_usd < 0.0 || tx_gas_usd > gas_cap_usd {
        return Err(HaltReason::UneconomicGas {
            tx_gas_usd,
            gas_cap_usd,
            avoided_liquidation_penalty_usd,
            tier,
        });
    }

    Ok(gas_cap_usd)
}

/// G5: Enforce target contract matches the canonical protocol address.
pub fn check_g5_target_address(protocol: ProtocolKind, target: Address) -> Result<(), HaltReason> {
    let expected = protocol.canonical_target();
    if target != expected {
        return Err(HaltReason::UnexpectedTargetContract {
            protocol,
            actual: target,
            expected,
        });
    }
    Ok(())
}

/// G5: Build scoped allowlisted calldata with ERC-8021 Schema 0 tail suffix.
pub fn check_g5_build_calldata(
    action: &DefenseAction,
    expected_owner: Address,
    builder_codes: &[String],
) -> Result<GuardedCalldata, HaltReason> {
    build_guarded_calldata(action, expected_owner, builder_codes).map_err(HaltReason::from)
}

/// G5 helper: Validate arbitrary raw calldata against the scoped protocol allowlist.
pub fn check_g5_raw_calldata(
    protocol: ProtocolKind,
    raw_calldata: &[u8],
) -> Result<[u8; 4], HaltReason> {
    validate_allowlisted_selector(protocol, raw_calldata).map_err(HaltReason::from)
}
