use std::collections::HashMap;
use std::sync::Mutex as StdMutex;

use alloy::primitives::{Address, Bytes, U256};
use serde::{Deserialize, Serialize};

use crate::config::{KeeperConfig, MarketMode, ProtocolKind};
use crate::erc8021::{DefenseAction, MorphoMarketParams};
use crate::guards::{
    check_g1_oracle_twap, check_g2_pre_simulation, check_g2_slippage, check_g4_gas_economics,
    check_g5_build_calldata, check_g5_target_address, HaltReason, PositionGuardRegistry,
    SimulationClient, SimulationRequest,
};
use crate::hysteresis::{
    evaluate_hysteresis, AlertReason, DefenseTier, HysteresisDecision, HysteresisInput,
    HysteresisState,
};
use crate::math::{
    avoided_liquidation_penalty_usd, health_factor, liquidation_prob, min_repay_usd, min_supply_usd,
};

/// Preferred defense leg when building dry-run defense calldata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefenseStrategy {
    RepayDebt,
    SupplyCollateral,
}

/// Protocol-specific token parameters needed to encode the defense transaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ProtocolCallContext {
    TydroAaveV3 {
        pool: Address,
        debt_asset: Address,
        debt_asset_decimals: u8,
        debt_asset_price_usd: f64,
        collateral_asset: Address,
        collateral_asset_decimals: u8,
        collateral_asset_price_usd: f64,
        /// Aave V3 interestRateMode (2 = variable debt).
        interest_rate_mode: u64,
    },
    MorphoBlue {
        morpho: Address,
        market_params: MorphoMarketParams,
        loan_token_decimals: u8,
        loan_token_price_usd: f64,
        collateral_token_decimals: u8,
        collateral_token_price_usd: f64,
    },
}

impl ProtocolCallContext {
    pub const fn protocol(&self) -> ProtocolKind {
        match self {
            Self::TydroAaveV3 { .. } => ProtocolKind::TydroAaveV3,
            Self::MorphoBlue { .. } => ProtocolKind::MorphoBlue,
        }
    }

    pub const fn target_address(&self) -> Address {
        match self {
            Self::TydroAaveV3 { pool, .. } => *pool,
            Self::MorphoBlue { morpho, .. } => *morpho,
        }
    }
}

/// Complete read-only position observation passed to `KeeperEngine::evaluate`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionSnapshot {
    pub position_id: String,
    pub owner: Address,
    pub mode: MarketMode,
    pub strategy: DefenseStrategy,
    pub collateral_usd: f64,
    pub debt_usd: f64,
    pub liquidation_threshold: f64,
    pub penalty_rate: f64,
    pub sigma_ann: f64,
    pub oracle_price: f64,
    pub twap_price: f64,
    pub expected_slippage_bps: u32,
    pub estimated_gas_usd: f64,
    pub block_number: u64,
    pub timestamp_sec: u64,
    pub protocol_ctx: ProtocolCallContext,
}

/// Verified, non-custodial dry-run transaction plan (never signed or broadcast).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DryRunTxPlan {
    pub chain_id: u64,
    pub protocol: ProtocolKind,
    pub to: Address,
    pub on_behalf_of: Address,
    pub action_kind: String,
    pub selector_hex: String,
    pub calldata_hex: String,
    pub abi_prefix_bytes: usize,
    pub erc8021_codes: Vec<String>,
    pub target_hf: f64,
    pub repay_usd: f64,
    pub supply_usd: f64,
    pub gas_cap_usd: f64,
    pub simulated_hf_after: f64,
    pub simulated_gas_used: u64,
}

/// Structured dry-run decision emitted in the JSON audit log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DecisionOutcome {
    Safe,
    AlertOnly {
        reason: AlertReason,
    },
    PendingTier2 {
        streak_blocks: u32,
        elapsed_sec: u64,
    },
    Halted {
        tier: DefenseTier,
        reason: HaltReason,
    },
    DryRunReady {
        tier: DefenseTier,
        plan: DryRunTxPlan,
    },
}

/// Structured JSON audit log record for every keeper evaluation tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub position_id: String,
    pub chain_id: u64,
    pub protocol: ProtocolKind,
    pub block_number: u64,
    pub timestamp_sec: u64,
    pub dry_run: bool,
    pub hf_before: f64,
    pub p_liq_5d: f64,
    pub p_liq_20d: f64,
    pub outcome: DecisionOutcome,
}

impl AuditLogEntry {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

/// Dry-run SuperGuard Stage 1 Keeper Engine.
///
/// Orchestrates Fable 5.2 math, 3-tier hysteresis, all 5 hard safety guards,
/// ERC-8021 Schema 0 calldata construction, and JSON audit logging without
/// storing private keys or broadcasting live transactions.
pub struct KeeperEngine {
    config: KeeperConfig,
    hysteresis: StdMutex<HashMap<String, HysteresisState>>,
    guards: PositionGuardRegistry,
}

impl KeeperEngine {
    pub fn new(config: KeeperConfig) -> Self {
        Self {
            config,
            hysteresis: StdMutex::new(HashMap::new()),
            guards: PositionGuardRegistry::new(),
        }
    }

    pub fn config(&self) -> &KeeperConfig {
        &self.config
    }

    pub fn guard_registry(&self) -> &PositionGuardRegistry {
        &self.guards
    }

    pub fn hysteresis_state(&self, position_id: &str) -> HysteresisState {
        self.hysteresis
            .lock()
            .expect("hysteresis state poisoned")
            .get(position_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Evaluate a position snapshot in dry-run mode and produce a JSON-serializable audit record.
    pub async fn evaluate(
        &self,
        snapshot: &PositionSnapshot,
        sim: &dyn SimulationClient,
    ) -> AuditLogEntry {
        let protocol = snapshot.protocol_ctx.protocol();
        let chain_id = protocol.chain_id().as_u64();
        let hf_before = health_factor(
            snapshot.collateral_usd,
            snapshot.debt_usd,
            snapshot.liquidation_threshold,
        );
        let p_liq_5d = liquidation_prob(hf_before, snapshot.sigma_ann, 5.0);
        let p_liq_20d = liquidation_prob(hf_before, snapshot.sigma_ann, 20.0);

        let hysteresis_decision = {
            let mut map = self.hysteresis.lock().expect("hysteresis state poisoned");
            let state = map.entry(snapshot.position_id.clone()).or_default();
            evaluate_hysteresis(
                state,
                HysteresisInput {
                    hf: hf_before,
                    p_liq_5d,
                    mode: snapshot.mode,
                    block_number: snapshot.block_number,
                    timestamp_sec: snapshot.timestamp_sec,
                },
                &self.config,
            )
        };

        let (tier, target_hf) = match hysteresis_decision {
            HysteresisDecision::Safe => {
                return self.make_audit(
                    snapshot,
                    chain_id,
                    protocol,
                    hf_before,
                    p_liq_5d,
                    p_liq_20d,
                    DecisionOutcome::Safe,
                );
            }
            HysteresisDecision::AlertOnly { reason } => {
                return self.make_audit(
                    snapshot,
                    chain_id,
                    protocol,
                    hf_before,
                    p_liq_5d,
                    p_liq_20d,
                    DecisionOutcome::AlertOnly { reason },
                );
            }
            HysteresisDecision::PendingTier2 {
                streak_blocks,
                elapsed_sec,
            } => {
                return self.make_audit(
                    snapshot,
                    chain_id,
                    protocol,
                    hf_before,
                    p_liq_5d,
                    p_liq_20d,
                    DecisionOutcome::PendingTier2 {
                        streak_blocks,
                        elapsed_sec,
                    },
                );
            }
            HysteresisDecision::Execute {
                tier, target_hf, ..
            } => (tier, target_hf),
        };

        // G3a: Acquire exclusive per-position mutex for the duration of guard + sim checks.
        let _position_guard = match self.guards.try_acquire_lock(&snapshot.position_id) {
            Ok(guard) => guard,
            Err(reason) => {
                return self.make_audit(
                    snapshot,
                    chain_id,
                    protocol,
                    hf_before,
                    p_liq_5d,
                    p_liq_20d,
                    DecisionOutcome::Halted { tier, reason },
                );
            }
        };

        // G1: Oracle vs TWAP cross-check (>3.0% divergence halts).
        if let Err(reason) = check_g1_oracle_twap(
            snapshot.oracle_price,
            snapshot.twap_price,
            self.config.max_oracle_divergence_ratio,
        ) {
            return self.make_audit(
                snapshot,
                chain_id,
                protocol,
                hf_before,
                p_liq_5d,
                p_liq_20d,
                DecisionOutcome::Halted { tier, reason },
            );
        }

        // G3b: Cooldown (180s, T3 bypass) + 24h cap (6 actions).
        if let Err(reason) = self.guards.check_cooldown_and_cap(
            &snapshot.position_id,
            tier,
            snapshot.timestamp_sec,
            &self.config,
        ) {
            return self.make_audit(
                snapshot,
                chain_id,
                protocol,
                hf_before,
                p_liq_5d,
                p_liq_20d,
                DecisionOutcome::Halted { tier, reason },
            );
        }

        // G4: Gas economics cut (T2 <= min(max_gas_usd, 20% * avoided penalty), T3 relaxed).
        let avoided_penalty =
            avoided_liquidation_penalty_usd(snapshot.debt_usd, snapshot.penalty_rate);
        let gas_cap_usd = match check_g4_gas_economics(
            tier,
            snapshot.estimated_gas_usd,
            avoided_penalty,
            &self.config,
        ) {
            Ok(cap) => cap,
            Err(reason) => {
                return self.make_audit(
                    snapshot,
                    chain_id,
                    protocol,
                    hf_before,
                    p_liq_5d,
                    p_liq_20d,
                    DecisionOutcome::Halted { tier, reason },
                );
            }
        };

        // G2a: Slippage cap check (50 bps T2 / 100 bps T3).
        if let Err(reason) = check_g2_slippage(tier, snapshot.expected_slippage_bps, &self.config) {
            return self.make_audit(
                snapshot,
                chain_id,
                protocol,
                hf_before,
                p_liq_5d,
                p_liq_20d,
                DecisionOutcome::Halted { tier, reason },
            );
        }

        // Compute minimum repay (delta_D) and supply (delta_C) amounts in USD.
        let repay_usd = min_repay_usd(
            snapshot.collateral_usd,
            snapshot.debt_usd,
            snapshot.liquidation_threshold,
            target_hf,
        );
        let supply_usd = min_supply_usd(
            snapshot.collateral_usd,
            snapshot.debt_usd,
            snapshot.liquidation_threshold,
            target_hf,
        );

        let action = build_defense_action(snapshot, repay_usd, supply_usd);

        // G5a: Target contract address must match canonical protocol contract.
        if let Err(reason) =
            check_g5_target_address(protocol, snapshot.protocol_ctx.target_address())
        {
            return self.make_audit(
                snapshot,
                chain_id,
                protocol,
                hf_before,
                p_liq_5d,
                p_liq_20d,
                DecisionOutcome::Halted { tier, reason },
            );
        }

        // G5b: Scoped allowlist ABI encoding + ERC-8021 Schema 0 tail suffix + round-trip check.
        let guarded =
            match check_g5_build_calldata(&action, snapshot.owner, &self.config.builder_codes) {
                Ok(calldata) => calldata,
                Err(reason) => {
                    return self.make_audit(
                        snapshot,
                        chain_id,
                        protocol,
                        hf_before,
                        p_liq_5d,
                        p_liq_20d,
                        DecisionOutcome::Halted { tier, reason },
                    );
                }
            };

        // G2b: eth_call pre-simulation requiring HF_after >= HF_before + 0.10.
        let sim_req = SimulationRequest {
            position_id: snapshot.position_id.clone(),
            protocol,
            from: snapshot.owner,
            to: snapshot.protocol_ctx.target_address(),
            calldata: Bytes::from(guarded.full_calldata.clone()),
            hf_before,
            target_hf,
        };

        let sim_res =
            match check_g2_pre_simulation(sim, &sim_req, self.config.min_hf_improvement).await {
                Ok(res) => res,
                Err(reason) => {
                    return self.make_audit(
                        snapshot,
                        chain_id,
                        protocol,
                        hf_before,
                        p_liq_5d,
                        p_liq_20d,
                        DecisionOutcome::Halted { tier, reason },
                    );
                }
            };

        // All 5 hard guards passed; record action in G3 history and emit dry-run plan.
        self.guards
            .record_action(&snapshot.position_id, snapshot.timestamp_sec);

        let selector_hex = format!(
            "0x{:02x}{:02x}{:02x}{:02x}",
            guarded.selector[0], guarded.selector[1], guarded.selector[2], guarded.selector[3]
        );
        let calldata_hex = format!("0x{}", hex_encode(&guarded.full_calldata));

        let plan = DryRunTxPlan {
            chain_id,
            protocol,
            to: snapshot.protocol_ctx.target_address(),
            on_behalf_of: snapshot.owner,
            action_kind: action.kind_label().to_string(),
            selector_hex,
            calldata_hex,
            abi_prefix_bytes: guarded.abi_calldata.len(),
            erc8021_codes: guarded.codes,
            target_hf,
            repay_usd,
            supply_usd,
            gas_cap_usd,
            simulated_hf_after: sim_res.hf_after,
            simulated_gas_used: sim_res.gas_used,
        };

        self.make_audit(
            snapshot,
            chain_id,
            protocol,
            hf_before,
            p_liq_5d,
            p_liq_20d,
            DecisionOutcome::DryRunReady { tier, plan },
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn make_audit(
        &self,
        snapshot: &PositionSnapshot,
        chain_id: u64,
        protocol: ProtocolKind,
        hf_before: f64,
        p_liq_5d: f64,
        p_liq_20d: f64,
        outcome: DecisionOutcome,
    ) -> AuditLogEntry {
        AuditLogEntry {
            position_id: snapshot.position_id.clone(),
            chain_id,
            protocol,
            block_number: snapshot.block_number,
            timestamp_sec: snapshot.timestamp_sec,
            dry_run: true,
            hf_before,
            p_liq_5d,
            p_liq_20d,
            outcome,
        }
    }
}

fn build_defense_action(
    snapshot: &PositionSnapshot,
    repay_usd: f64,
    supply_usd: f64,
) -> DefenseAction {
    match (&snapshot.protocol_ctx, snapshot.strategy) {
        (
            ProtocolCallContext::TydroAaveV3 {
                debt_asset,
                debt_asset_decimals,
                debt_asset_price_usd,
                interest_rate_mode,
                ..
            },
            DefenseStrategy::RepayDebt,
        ) => DefenseAction::TydroRepay {
            asset: *debt_asset,
            amount: usd_to_token_units(repay_usd, *debt_asset_price_usd, *debt_asset_decimals),
            interest_rate_mode: U256::from(*interest_rate_mode),
            on_behalf_of: snapshot.owner,
        },
        (
            ProtocolCallContext::TydroAaveV3 {
                collateral_asset,
                collateral_asset_decimals,
                collateral_asset_price_usd,
                ..
            },
            DefenseStrategy::SupplyCollateral,
        ) => DefenseAction::TydroSupply {
            asset: *collateral_asset,
            amount: usd_to_token_units(
                supply_usd,
                *collateral_asset_price_usd,
                *collateral_asset_decimals,
            ),
            on_behalf_of: snapshot.owner,
            referral_code: 0,
        },
        (
            ProtocolCallContext::MorphoBlue {
                market_params,
                loan_token_decimals,
                loan_token_price_usd,
                ..
            },
            DefenseStrategy::RepayDebt,
        ) => DefenseAction::MorphoRepay {
            market_params: market_params.clone(),
            assets: usd_to_token_units(repay_usd, *loan_token_price_usd, *loan_token_decimals),
            shares: U256::ZERO,
            on_behalf_of: snapshot.owner,
        },
        (
            ProtocolCallContext::MorphoBlue {
                market_params,
                collateral_token_decimals,
                collateral_token_price_usd,
                ..
            },
            DefenseStrategy::SupplyCollateral,
        ) => DefenseAction::MorphoSupplyCollateral {
            market_params: market_params.clone(),
            assets: usd_to_token_units(
                supply_usd,
                *collateral_token_price_usd,
                *collateral_token_decimals,
            ),
            on_behalf_of: snapshot.owner,
        },
    }
}

/// Convert a USD amount to base token units (rounding up to cover the target HF safely).
pub fn usd_to_token_units(amount_usd: f64, token_price_usd: f64, decimals: u8) -> U256 {
    if !amount_usd.is_finite()
        || !token_price_usd.is_finite()
        || amount_usd <= 0.0
        || token_price_usd <= 0.0
    {
        return U256::ZERO;
    }
    let scale = 10_f64.powi(i32::from(decimals));
    let raw = ((amount_usd / token_price_usd) * scale).ceil();
    if !raw.is_finite() || raw <= 0.0 {
        return U256::ZERO;
    }
    U256::from(raw as u128)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}
