use serde::{Deserialize, Serialize};

use crate::config::{KeeperConfig, MarketMode};

/// Fable 5.2 3-tier defense classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefenseTier {
    Safe,
    Tier1Alert,
    Tier2AutoDefend,
    Tier3Emergency,
}

/// Reason a Tier 1 Alert was emitted.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AlertReason {
    HealthFactorThreshold { hf: f64, threshold: f64 },
    FiveDayLiqProbThreshold { p_liq_5d: f64, threshold: f64 },
}

/// Per-position hysteresis tracker for Tier 2 confirmation and recovery resets.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HysteresisState {
    pub tier2_streak_blocks: u32,
    pub tier2_first_seen_ts: Option<u64>,
    pub last_tier2_block: Option<u64>,
}

impl HysteresisState {
    pub fn reset(&mut self) {
        self.tier2_streak_blocks = 0;
        self.tier2_first_seen_ts = None;
        self.last_tier2_block = None;
    }
}

/// Observation fed into the 3-tier hysteresis state machine.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HysteresisInput {
    pub hf: f64,
    pub p_liq_5d: f64,
    pub mode: MarketMode,
    pub block_number: u64,
    pub timestamp_sec: u64,
}

/// Outcome of a single hysteresis evaluation step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HysteresisDecision {
    Safe,
    AlertOnly {
        reason: AlertReason,
    },
    PendingTier2 {
        streak_blocks: u32,
        elapsed_sec: u64,
    },
    Execute {
        tier: DefenseTier,
        target_hf: f64,
        relaxed_gas_cap: bool,
    },
}

/// Advance the per-position 3-tier Fable 5.2 hysteresis state machine.
///
/// Rules:
/// - Tier 3 Emergency (`HF <= 1.08`, E-Mode `<= 1.02`): immediate execute targeting `1.30` (`1.08` E-Mode) with relaxed gas cap.
/// - Tier 2 Auto-Defend (`HF <= 1.20`, E-Mode `<= 1.04`): requires 2 consecutive blocks or `>= 15s` sustained before executing towards `1.45` (`1.10` E-Mode).
/// - Recovery above Tier 2 threshold immediately resets the Tier 2 streak and timer.
/// - Tier 1 Alert (`HF <= 1.35`, E-Mode `<= 1.07`, or `P_liq(5d) >= 10%`): alert only, no tx.
pub fn evaluate_hysteresis(
    state: &mut HysteresisState,
    input: HysteresisInput,
    config: &KeeperConfig,
) -> HysteresisDecision {
    let thresholds = config.thresholds(input.mode);

    // Tier 3 Emergency: immediate action, relaxed gas cap.
    if input.hf <= thresholds.tier3_hf {
        return HysteresisDecision::Execute {
            tier: DefenseTier::Tier3Emergency,
            target_hf: thresholds.tier3_target_hf,
            relaxed_gas_cap: true,
        };
    }

    // Tier 2 Auto-Defend: hysteresis confirmation (2 consecutive blocks or >= 15s).
    if input.hf <= thresholds.tier2_hf {
        let first_seen = match state.tier2_first_seen_ts {
            None => {
                state.tier2_first_seen_ts = Some(input.timestamp_sec);
                state.tier2_streak_blocks = 1;
                state.last_tier2_block = Some(input.block_number);
                input.timestamp_sec
            }
            Some(ts) => {
                if state
                    .last_tier2_block
                    .is_none_or(|prev| input.block_number > prev)
                {
                    state.tier2_streak_blocks = state.tier2_streak_blocks.saturating_add(1);
                    state.last_tier2_block = Some(input.block_number);
                }
                ts
            }
        };

        let elapsed_sec = input.timestamp_sec.saturating_sub(first_seen);
        if state.tier2_streak_blocks >= config.tier2_min_consecutive_blocks
            || elapsed_sec >= config.tier2_min_duration_sec
        {
            return HysteresisDecision::Execute {
                tier: DefenseTier::Tier2AutoDefend,
                target_hf: thresholds.tier2_target_hf,
                relaxed_gas_cap: false,
            };
        }

        return HysteresisDecision::PendingTier2 {
            streak_blocks: state.tier2_streak_blocks,
            elapsed_sec,
        };
    }

    // Recovery above Tier 2 threshold resets streak and timer.
    state.reset();

    // Tier 1 Alert: HF <= 1.35 (E-Mode 1.07) or P_liq(5d) >= 10%.
    if input.hf <= thresholds.tier1_hf {
        return HysteresisDecision::AlertOnly {
            reason: AlertReason::HealthFactorThreshold {
                hf: input.hf,
                threshold: thresholds.tier1_hf,
            },
        };
    }

    if input.p_liq_5d >= config.tier1_p_liq_5d {
        return HysteresisDecision::AlertOnly {
            reason: AlertReason::FiveDayLiqProbThreshold {
                p_liq_5d: input.p_liq_5d,
                threshold: config.tier1_p_liq_5d,
            },
        };
    }

    HysteresisDecision::Safe
}
