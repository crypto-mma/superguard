use alloy::primitives::{address, Address, U256};
use alloy::sol_types::SolCall;
use async_trait::async_trait;

use superguard_keeper::erc8021::{
    append_erc8021_schema0, decode_erc8021_schema0, encode_erc8021_schema0_suffix, IMorphoBlue,
    ITydroPool, FORBIDDEN_AAVE_WITHDRAW, FORBIDDEN_ERC20_TRANSFER, FORBIDDEN_ERC20_TRANSFER_FROM,
    FORBIDDEN_MORPHO_WITHDRAW, FORBIDDEN_MORPHO_WITHDRAW_COLLATERAL, SELECTOR_MORPHO_REPAY,
    SELECTOR_MORPHO_SUPPLY_COLLATERAL, SELECTOR_TYDRO_REPAY, SELECTOR_TYDRO_SUPPLY,
};
use superguard_keeper::guards::{
    check_g1_oracle_twap, check_g2_pre_simulation, check_g2_slippage, check_g4_gas_economics,
    check_g5_raw_calldata, SECONDS_PER_24H,
};
use superguard_keeper::math::{
    drop_buffer, health_factor, liquidation_prob, min_repay_usd, min_supply_usd, morpho_lif,
};
use superguard_keeper::{
    build_guarded_calldata, check_g5_target_address, evaluate_hysteresis,
    validate_allowlisted_selector, AlertReason, ChainId, CooldownOrCapKind, DecisionOutcome,
    DefenseAction, DefenseStrategy, DefenseTier, Erc8021Error, HaltReason, HysteresisDecision,
    HysteresisInput, HysteresisState, KeeperConfig, KeeperEngine, MarketMode, MorphoMarketParams,
    PositionGuardRegistry, PositionSnapshot, ProtocolCallContext, ProtocolKind, ReadOnlyRpcClient,
    SimulationClient, SimulationRequest, SimulationResult, BASE_CBBTC, BASE_MORPHO_ADAPTIVE_IRM,
    BASE_MORPHO_BLUE, BASE_MORPHO_MARKET_ID_CBBTC_WETH, BASE_MORPHO_ORACLE_CBBTC_USDC,
    BASE_MORPHO_ORACLE_CBBTC_WETH, BASE_USDC, BASE_WETH, ERC8021_MARKER,
    ERC8021_SCHEMA_ID_CANONICAL, INK_KBTC, INK_TYDRO_POOL, INK_TYDRO_POOL_ADDRESSES_PROVIDER,
    INK_TYDRO_PROTOCOL_DATA_PROVIDER, INK_USDC, INK_WEETH, INK_WETH,
};

struct FixedSimClient {
    hf_delta: f64,
    gas_used: u64,
    revert_reason: Option<String>,
}

impl FixedSimClient {
    fn improving(hf_delta: f64) -> Self {
        Self {
            hf_delta,
            gas_used: 185_000,
            revert_reason: None,
        }
    }

    fn reverting(reason: &str) -> Self {
        Self {
            hf_delta: 0.0,
            gas_used: 0,
            revert_reason: Some(reason.to_string()),
        }
    }
}

#[async_trait]
impl SimulationClient for FixedSimClient {
    async fn simulate_defense(&self, req: &SimulationRequest) -> Result<SimulationResult, String> {
        Ok(SimulationResult {
            hf_before: req.hf_before,
            hf_after: req.hf_before + self.hf_delta,
            gas_used: self.gas_used,
            revert_reason: self.revert_reason.clone(),
        })
    }
}

fn sample_owner() -> Address {
    address!("1111111111111111111111111111111111111111")
}

fn sample_other_user() -> Address {
    address!("2222222222222222222222222222222222222222")
}

fn sample_usdc() -> Address {
    INK_USDC
}

fn sample_kbtc() -> Address {
    INK_KBTC
}

fn sample_morpho_params() -> MorphoMarketParams {
    MorphoMarketParams {
        loan_token: BASE_USDC,
        collateral_token: BASE_CBBTC,
        oracle: BASE_MORPHO_ORACLE_CBBTC_USDC,
        irm: BASE_MORPHO_ADAPTIVE_IRM,
        lltv: U256::from(860_000_000_000_000_000_u128),
    }
}

fn sample_tydro_snapshot(
    position_id: &str,
    collateral_usd: f64,
    debt_usd: f64,
    block_number: u64,
    timestamp_sec: u64,
) -> PositionSnapshot {
    PositionSnapshot {
        position_id: position_id.to_string(),
        owner: sample_owner(),
        mode: MarketMode::Standard,
        strategy: DefenseStrategy::RepayDebt,
        collateral_usd,
        debt_usd,
        liquidation_threshold: 0.87,
        penalty_rate: 0.05,
        sigma_ann: 0.50,
        oracle_price: 95_000.0,
        twap_price: 95_500.0,
        expected_slippage_bps: 25,
        estimated_gas_usd: 1.50,
        block_number,
        timestamp_sec,
        protocol_ctx: ProtocolCallContext::TydroAaveV3 {
            pool: INK_TYDRO_POOL,
            debt_asset: sample_usdc(),
            debt_asset_decimals: 6,
            debt_asset_price_usd: 1.0,
            collateral_asset: sample_kbtc(),
            collateral_asset_decimals: 8,
            collateral_asset_price_usd: 95_000.0,
            interest_rate_mode: 2,
        },
    }
}

fn sample_morpho_snapshot(
    position_id: &str,
    collateral_usd: f64,
    debt_usd: f64,
    block_number: u64,
    timestamp_sec: u64,
) -> PositionSnapshot {
    PositionSnapshot {
        position_id: position_id.to_string(),
        owner: sample_owner(),
        mode: MarketMode::Standard,
        strategy: DefenseStrategy::SupplyCollateral,
        collateral_usd,
        debt_usd,
        liquidation_threshold: 0.86,
        penalty_rate: morpho_lif(0.86),
        sigma_ann: 0.50,
        oracle_price: 95_000.0,
        twap_price: 94_800.0,
        expected_slippage_bps: 30,
        estimated_gas_usd: 0.80,
        block_number,
        timestamp_sec,
        protocol_ctx: ProtocolCallContext::MorphoBlue {
            morpho: BASE_MORPHO_BLUE,
            market_params: sample_morpho_params(),
            loan_token_decimals: 6,
            loan_token_price_usd: 1.0,
            collateral_token_decimals: 8,
            collateral_token_price_usd: 95_000.0,
        },
    }
}

#[test]
fn test_fable52_math_matches_stage0_reference() {
    let hf = health_factor(10_000.0, 7_200.0, 0.87);
    assert!((hf - 1.208_333_333_3).abs() < 1e-6);

    let d_liq = drop_buffer(hf);
    assert!((d_liq - (1.0 - 1.0 / hf)).abs() < 1e-12);

    let p5d_normal = liquidation_prob(hf, 0.50, 5.0);
    let p20d_normal = liquidation_prob(hf, 0.50, 20.0);
    assert!((p5d_normal - 0.007_94).abs() < 1e-4);
    assert!((p20d_normal - 0.184_3).abs() < 1e-3);

    let p5d_high = liquidation_prob(hf, 0.80, 5.0);
    let p20d_high = liquidation_prob(hf, 0.80, 20.0);
    assert!(p5d_high > 0.05 && p5d_high < 0.20);
    assert!(p20d_high > 0.25 && p20d_high < 0.60);

    let repay = min_repay_usd(10_000.0, 7_200.0, 0.87, 1.45);
    let supply = min_supply_usd(10_000.0, 7_200.0, 0.87, 1.45);
    assert!((repay - 1_200.0).abs() < 1e-6);
    assert!((supply - 2_000.0).abs() < 1e-6);
    assert!(((1.0 - repay / supply) - (1.0 - 0.87 / 1.45)).abs() < 1e-9);

    let lif_86 = morpho_lif(0.86);
    assert!((lif_86 - 0.043_841_336).abs() < 1e-5);
    let lif_915 = morpho_lif(0.915);
    assert!((lif_915 - 0.026_167_265).abs() < 1e-5);
}

#[test]
fn test_tier1_alert_standard_emode_and_prob_trigger() {
    let cfg = KeeperConfig::default();
    let mut state = HysteresisState::default();

    // Standard HF <= 1.35 -> AlertOnly
    let d1 = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.34,
            p_liq_5d: 0.02,
            mode: MarketMode::Standard,
            block_number: 100,
            timestamp_sec: 1_000,
        },
        &cfg,
    );
    assert!(matches!(
        d1,
        HysteresisDecision::AlertOnly {
            reason: AlertReason::HealthFactorThreshold { .. }
        }
    ));

    // Standard HF > 1.35 but P_liq(5d) >= 10% -> AlertOnly
    let d2 = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.42,
            p_liq_5d: 0.11,
            mode: MarketMode::Standard,
            block_number: 101,
            timestamp_sec: 1_002,
        },
        &cfg,
    );
    assert!(matches!(
        d2,
        HysteresisDecision::AlertOnly {
            reason: AlertReason::FiveDayLiqProbThreshold { .. }
        }
    ));

    // E-Mode HF <= 1.07 -> AlertOnly
    let d3 = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.06,
            p_liq_5d: 0.01,
            mode: MarketMode::EMode,
            block_number: 102,
            timestamp_sec: 1_004,
        },
        &cfg,
    );
    assert!(matches!(
        d3,
        HysteresisDecision::AlertOnly {
            reason: AlertReason::HealthFactorThreshold { .. }
        }
    ));

    // E-Mode safe HF > 1.07 and low prob -> Safe
    let d4 = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.12,
            p_liq_5d: 0.01,
            mode: MarketMode::EMode,
            block_number: 103,
            timestamp_sec: 1_006,
        },
        &cfg,
    );
    assert_eq!(d4, HysteresisDecision::Safe);
}

#[test]
fn test_tier2_hysteresis_two_blocks_and_recovery_resets_streak() {
    let cfg = KeeperConfig::default();
    let mut state = HysteresisState::default();

    // Block 100: first Tier 2 observation -> pending (streak = 1)
    let b1 = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.18,
            p_liq_5d: 0.12,
            mode: MarketMode::Standard,
            block_number: 100,
            timestamp_sec: 1_000,
        },
        &cfg,
    );
    assert_eq!(
        b1,
        HysteresisDecision::PendingTier2 {
            streak_blocks: 1,
            elapsed_sec: 0
        }
    );

    // Block 101: HF recovers above 1.20 -> streak resets to 0
    let recovery = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.25,
            p_liq_5d: 0.06,
            mode: MarketMode::Standard,
            block_number: 101,
            timestamp_sec: 1_002,
        },
        &cfg,
    );
    assert!(matches!(recovery, HysteresisDecision::AlertOnly { .. }));
    assert_eq!(state.tier2_streak_blocks, 0);
    assert_eq!(state.tier2_first_seen_ts, None);

    // Block 102: drops back to Tier 2 -> starts fresh at streak = 1 (must NOT execute immediately)
    let b2 = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.19,
            p_liq_5d: 0.12,
            mode: MarketMode::Standard,
            block_number: 102,
            timestamp_sec: 1_004,
        },
        &cfg,
    );
    assert_eq!(
        b2,
        HysteresisDecision::PendingTier2 {
            streak_blocks: 1,
            elapsed_sec: 0
        }
    );

    // Block 103: second consecutive block in Tier 2 -> Execute targeting HF 1.45
    let b3 = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.17,
            p_liq_5d: 0.14,
            mode: MarketMode::Standard,
            block_number: 103,
            timestamp_sec: 1_006,
        },
        &cfg,
    );
    assert_eq!(
        b3,
        HysteresisDecision::Execute {
            tier: DefenseTier::Tier2AutoDefend,
            target_hf: 1.45,
            relaxed_gas_cap: false,
        }
    );
}

#[test]
fn test_tier2_hysteresis_sustained_15s_and_emode_target() {
    let cfg = KeeperConfig::default();
    let mut state = HysteresisState::default();

    // E-Mode Tier 2 at t=2000 (HF <= 1.04)
    let first = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.035,
            p_liq_5d: 0.05,
            mode: MarketMode::EMode,
            block_number: 500,
            timestamp_sec: 2_000,
        },
        &cfg,
    );
    assert_eq!(
        first,
        HysteresisDecision::PendingTier2 {
            streak_blocks: 1,
            elapsed_sec: 0
        }
    );

    // Same block observed again at t=2015 (>= 15s sustained) -> executes targeting E-Mode 1.10
    let sustained = evaluate_hysteresis(
        &mut state,
        HysteresisInput {
            hf: 1.035,
            p_liq_5d: 0.05,
            mode: MarketMode::EMode,
            block_number: 500,
            timestamp_sec: 2_015,
        },
        &cfg,
    );
    assert_eq!(
        sustained,
        HysteresisDecision::Execute {
            tier: DefenseTier::Tier2AutoDefend,
            target_hf: 1.10,
            relaxed_gas_cap: false,
        }
    );
}

#[test]
fn test_tier3_emergency_immediate_standard_and_emode() {
    let cfg = KeeperConfig::default();
    let mut std_state = HysteresisState::default();
    let std_exec = evaluate_hysteresis(
        &mut std_state,
        HysteresisInput {
            hf: 1.07,
            p_liq_5d: 0.45,
            mode: MarketMode::Standard,
            block_number: 10,
            timestamp_sec: 100,
        },
        &cfg,
    );
    assert_eq!(
        std_exec,
        HysteresisDecision::Execute {
            tier: DefenseTier::Tier3Emergency,
            target_hf: 1.30,
            relaxed_gas_cap: true,
        }
    );

    let mut emode_state = HysteresisState::default();
    let emode_exec = evaluate_hysteresis(
        &mut emode_state,
        HysteresisInput {
            hf: 1.02,
            p_liq_5d: 0.30,
            mode: MarketMode::EMode,
            block_number: 10,
            timestamp_sec: 100,
        },
        &cfg,
    );
    assert_eq!(
        emode_exec,
        HysteresisDecision::Execute {
            tier: DefenseTier::Tier3Emergency,
            target_hf: 1.08,
            relaxed_gas_cap: true,
        }
    );
}

#[test]
fn test_g1_oracle_twap_divergence_halts() {
    let cfg = KeeperConfig::default();

    // 2.5% divergence passes
    let ok = check_g1_oracle_twap(102.5, 100.0, cfg.max_oracle_divergence_ratio);
    assert!(ok.is_ok());

    // 3.5% divergence (> 3.0%) halts with OracleDivergence
    let err = check_g1_oracle_twap(103.5, 100.0, cfg.max_oracle_divergence_ratio).unwrap_err();
    assert!(matches!(err, HaltReason::OracleDivergence { .. }));

    // Zero or negative TWAP also halts
    let zero_err = check_g1_oracle_twap(100.0, 0.0, cfg.max_oracle_divergence_ratio).unwrap_err();
    assert!(matches!(zero_err, HaltReason::OracleDivergence { .. }));
}

#[test]
fn test_g2_slippage_caps_t2_and_t3_halt() {
    let cfg = KeeperConfig::default();

    assert!(check_g2_slippage(DefenseTier::Tier2AutoDefend, 50, &cfg).is_ok());
    let t2_err = check_g2_slippage(DefenseTier::Tier2AutoDefend, 51, &cfg).unwrap_err();
    assert!(matches!(
        t2_err,
        HaltReason::SlippageExceeded {
            expected_slippage_bps: 51,
            max_slippage_bps: 50,
            tier: DefenseTier::Tier2AutoDefend,
        }
    ));

    // Tier 3 allows up to 100 bps
    assert!(check_g2_slippage(DefenseTier::Tier3Emergency, 85, &cfg).is_ok());
    let t3_err = check_g2_slippage(DefenseTier::Tier3Emergency, 101, &cfg).unwrap_err();
    assert!(matches!(
        t3_err,
        HaltReason::SlippageExceeded {
            expected_slippage_bps: 101,
            max_slippage_bps: 100,
            tier: DefenseTier::Tier3Emergency,
        }
    ));
}

#[tokio::test]
async fn test_g2_pre_sim_insufficient_hf_improvement_and_revert_halt() {
    let req = SimulationRequest {
        position_id: "pos-g2".to_string(),
        protocol: ProtocolKind::TydroAaveV3,
        from: sample_owner(),
        to: INK_TYDRO_POOL,
        calldata: Default::default(),
        hf_before: 1.15,
        target_hf: 1.45,
    };

    // Only +0.05 improvement (< +0.10) halts
    let weak_sim = FixedSimClient::improving(0.05);
    let err = check_g2_pre_simulation(&weak_sim, &req, 0.10)
        .await
        .unwrap_err();
    assert!(matches!(err, HaltReason::InsufficientHfImprovement { .. }));

    // Reverted eth_call halts
    let rev_sim = FixedSimClient::reverting("execution reverted: insufficient allowance");
    let rev_err = check_g2_pre_simulation(&rev_sim, &req, 0.10)
        .await
        .unwrap_err();
    assert!(matches!(rev_err, HaltReason::SimulationFailed { .. }));

    // Exact +0.10 improvement passes
    let ok_sim = FixedSimClient::improving(0.10);
    let ok = check_g2_pre_simulation(&ok_sim, &req, 0.10).await;
    assert!(ok.is_ok());
}

#[tokio::test]
async fn test_g3_position_mutex_contention_halts() {
    let registry = PositionGuardRegistry::new();
    let _held = registry.try_acquire_lock("pos-lock-1").unwrap();

    // Concurrent acquisition on the same position halts immediately
    let err = registry.try_acquire_lock("pos-lock-1").unwrap_err();
    assert!(matches!(
        err,
        HaltReason::CooldownOrCap {
            kind: CooldownOrCapKind::PositionMutexLocked,
            ..
        }
    ));

    // Different position is isolated and acquires cleanly
    assert!(registry.try_acquire_lock("pos-lock-2").is_ok());
}

#[test]
fn test_g3_cooldown_180s_halts_t2_and_t3_bypasses() {
    let cfg = KeeperConfig::default();
    let registry = PositionGuardRegistry::new();

    registry.record_action("pos-cd", 1_000);

    // 179s later -> Tier 2 halts with CooldownActive
    let t2_err = registry
        .check_cooldown_and_cap("pos-cd", DefenseTier::Tier2AutoDefend, 1_179, &cfg)
        .unwrap_err();
    assert!(matches!(
        t2_err,
        HaltReason::CooldownOrCap {
            kind: CooldownOrCapKind::CooldownActive {
                elapsed_sec: 179,
                min_interval_sec: 180
            },
            ..
        }
    ));

    // Same timestamp -> Tier 3 Emergency bypasses cooldown
    assert!(registry
        .check_cooldown_and_cap("pos-cd", DefenseTier::Tier3Emergency, 1_179, &cfg)
        .is_ok());

    // 180s later -> Tier 2 passes
    assert!(registry
        .check_cooldown_and_cap("pos-cd", DefenseTier::Tier2AutoDefend, 1_180, &cfg)
        .is_ok());
}

#[test]
fn test_g3_daily_cap_6_actions_per_24h_halts() {
    let cfg = KeeperConfig::default();
    let registry = PositionGuardRegistry::new();

    // Record 6 actions spaced 1,000s apart
    for i in 0..6_u64 {
        registry.record_action("pos-cap", 10_000 + i * 1_000);
    }

    // 7th action within 24h halts even for Tier 3 Emergency
    let err = registry
        .check_cooldown_and_cap("pos-cap", DefenseTier::Tier3Emergency, 20_000, &cfg)
        .unwrap_err();
    assert!(matches!(
        err,
        HaltReason::CooldownOrCap {
            kind: CooldownOrCapKind::DailyCapReached {
                actions_in_24h: 6,
                max_per_24h: 6
            },
            ..
        }
    ));

    // Once oldest action ages past 24h (10_000 + 86_400 = 96_400), cap drops to 5 and passes
    assert!(registry
        .check_cooldown_and_cap(
            "pos-cap",
            DefenseTier::Tier2AutoDefend,
            10_000 + SECONDS_PER_24H,
            &cfg
        )
        .is_ok());
}

#[test]
fn test_g4_uneconomic_gas_halts_t2_and_relaxed_t3() {
    let cfg = KeeperConfig::default();

    // Avoided penalty = $50 -> 20% share = $10 (below $25 max_gas_usd_t2)
    let err = check_g4_gas_economics(DefenseTier::Tier2AutoDefend, 10.50, 50.0, &cfg).unwrap_err();
    assert!(matches!(err, HaltReason::UneconomicGas { .. }));

    // $9.50 passes Tier 2
    assert!(check_g4_gas_economics(DefenseTier::Tier2AutoDefend, 9.50, 50.0, &cfg).is_ok());

    // Even when avoided penalty is large ($1000 -> 20% = $200), hard max_gas_usd_t2 ($25) caps T2
    let hard_cap_err =
        check_g4_gas_economics(DefenseTier::Tier2AutoDefend, 26.0, 1_000.0, &cfg).unwrap_err();
    assert!(matches!(hard_cap_err, HaltReason::UneconomicGas { .. }));

    // Tier 3 Emergency relaxes the 20% cut up to max_gas_usd_t3 ($150)
    assert!(check_g4_gas_economics(DefenseTier::Tier3Emergency, 80.0, 50.0, &cfg).is_ok());
}

#[test]
fn test_g5_allowlist_rejects_forbidden_and_unknown_selectors_and_wrong_owner() {
    // Reject ERC-20 transfer
    let mut transfer_data = FORBIDDEN_ERC20_TRANSFER.to_vec();
    transfer_data.extend_from_slice(&[0u8; 64]);
    let err_transfer =
        validate_allowlisted_selector(ProtocolKind::TydroAaveV3, &transfer_data).unwrap_err();
    assert!(matches!(err_transfer, Erc8021Error::ForbiddenSelector { .. }));

    // Reject ERC-20 transferFrom
    let mut tf_data = FORBIDDEN_ERC20_TRANSFER_FROM.to_vec();
    tf_data.extend_from_slice(&[0u8; 96]);
    let err_tf = check_g5_raw_calldata(ProtocolKind::MorphoBlue, &tf_data).unwrap_err();
    assert!(matches!(err_tf, HaltReason::ForbiddenSelector { .. }));

    // Reject Aave withdraw
    let mut aave_wd = FORBIDDEN_AAVE_WITHDRAW.to_vec();
    aave_wd.extend_from_slice(&[0u8; 96]);
    let err_wd = validate_allowlisted_selector(ProtocolKind::TydroAaveV3, &aave_wd).unwrap_err();
    assert!(matches!(err_wd, Erc8021Error::ForbiddenSelector { .. }));

    // Reject Morpho withdraw & withdrawCollateral
    let mut morpho_wd = FORBIDDEN_MORPHO_WITHDRAW.to_vec();
    morpho_wd.extend_from_slice(&[0u8; 64]);
    assert!(matches!(
        validate_allowlisted_selector(ProtocolKind::MorphoBlue, &morpho_wd),
        Err(Erc8021Error::ForbiddenSelector { .. })
    ));

    let mut morpho_wc = FORBIDDEN_MORPHO_WITHDRAW_COLLATERAL.to_vec();
    morpho_wc.extend_from_slice(&[0u8; 64]);
    assert!(matches!(
        validate_allowlisted_selector(ProtocolKind::MorphoBlue, &morpho_wc),
        Err(Erc8021Error::ForbiddenSelector { .. })
    ));

    // Reject unknown selector
    let unknown = vec![0xde, 0xad, 0xbe, 0xef, 0x00, 0x01];
    assert!(matches!(
        validate_allowlisted_selector(ProtocolKind::TydroAaveV3, &unknown),
        Err(Erc8021Error::UnknownSelector { .. })
    ));

    // Reject cross-protocol selector (Morpho repay selector submitted to Tydro)
    let mut cross = SELECTOR_MORPHO_REPAY.to_vec();
    cross.extend_from_slice(&[0u8; 32]);
    assert!(matches!(
        validate_allowlisted_selector(ProtocolKind::TydroAaveV3, &cross),
        Err(Erc8021Error::UnknownSelector { .. })
    ));

    // Reject non-custodial owner mismatch (onBehalfOf != expected owner)
    let bad_owner_action = DefenseAction::TydroRepay {
        asset: sample_usdc(),
        amount: U256::from(1_000_000_u64),
        interest_rate_mode: U256::from(2_u64),
        on_behalf_of: sample_other_user(),
    };
    let owner_err =
        build_guarded_calldata(&bad_owner_action, sample_owner(), &["superguard".into()])
            .unwrap_err();
    assert!(matches!(owner_err, Erc8021Error::OwnerMismatch { .. }));
}

#[test]
fn test_g5_alloy_sol_abi_and_erc8021_schema0_roundtrip_tydro() {
    let codes = vec!["superguard".to_string()];

    // Tydro repay
    let repay_action = DefenseAction::TydroRepay {
        asset: sample_usdc(),
        amount: U256::from(1_200_000_000_u64),
        interest_rate_mode: U256::from(2_u64),
        on_behalf_of: sample_owner(),
    };
    let guarded = build_guarded_calldata(&repay_action, sample_owner(), &codes).unwrap();
    assert_eq!(guarded.selector, SELECTOR_TYDRO_REPAY);
    assert_eq!(&guarded.full_calldata[..4], &SELECTOR_TYDRO_REPAY);

    // Verify exact tail binary layout: [codes][len:1B][schema:1B=0x00][marker:16B]
    let total = guarded.full_calldata.len();
    assert_eq!(&guarded.full_calldata[total - 16..], &ERC8021_MARKER);
    assert_eq!(
        guarded.full_calldata[total - 17],
        ERC8021_SCHEMA_ID_CANONICAL
    );
    assert_eq!(guarded.full_calldata[total - 18], b"superguard".len() as u8);
    assert_eq!(
        &guarded.full_calldata[total - 18 - 10..total - 18],
        b"superguard"
    );

    // Round-trip decode verifies bit-exact ABI prefix and decodes with alloy::sol!
    let decoded = decode_erc8021_schema0(&guarded.full_calldata).unwrap();
    assert_eq!(decoded.abi_prefix, guarded.abi_calldata);
    assert_eq!(decoded.codes, codes);
    assert_eq!(decoded.schema_id, 0x00);

    let abi_decoded = ITydroPool::repayCall::abi_decode(&decoded.abi_prefix).unwrap();
    assert_eq!(abi_decoded.asset, sample_usdc());
    assert_eq!(abi_decoded.amount, U256::from(1_200_000_000_u64));
    assert_eq!(abi_decoded.interestRateMode, U256::from(2_u64));
    assert_eq!(abi_decoded.onBehalfOf, sample_owner());

    // Tydro supply
    let supply_action = DefenseAction::TydroSupply {
        asset: sample_kbtc(),
        amount: U256::from(2_105_264_u64),
        on_behalf_of: sample_owner(),
        referral_code: 0,
    };
    let guarded_supply = build_guarded_calldata(&supply_action, sample_owner(), &codes).unwrap();
    assert_eq!(guarded_supply.selector, SELECTOR_TYDRO_SUPPLY);
    let dec_supply = decode_erc8021_schema0(&guarded_supply.full_calldata).unwrap();
    let abi_supply = ITydroPool::supplyCall::abi_decode(&dec_supply.abi_prefix).unwrap();
    assert_eq!(abi_supply.asset, sample_kbtc());
    assert_eq!(abi_supply.amount, U256::from(2_105_264_u64));
    assert_eq!(abi_supply.onBehalfOf, sample_owner());
    assert_eq!(abi_supply.referralCode, 0);
}

#[test]
fn test_g5_alloy_sol_abi_and_erc8021_schema0_roundtrip_morpho() {
    let codes = vec!["superguard".to_string(), "base".to_string()];
    let params = sample_morpho_params();

    // Morpho Blue repay
    let repay_action = DefenseAction::MorphoRepay {
        market_params: params.clone(),
        assets: U256::from(1_500_000_000_u64),
        shares: U256::ZERO,
        on_behalf_of: sample_owner(),
    };
    let guarded_repay = build_guarded_calldata(&repay_action, sample_owner(), &codes).unwrap();
    assert_eq!(guarded_repay.selector, SELECTOR_MORPHO_REPAY);
    let dec_repay = decode_erc8021_schema0(&guarded_repay.full_calldata).unwrap();
    assert_eq!(dec_repay.abi_prefix, guarded_repay.abi_calldata);
    assert_eq!(dec_repay.codes, codes);

    let abi_repay = IMorphoBlue::repayCall::abi_decode(&dec_repay.abi_prefix).unwrap();
    assert_eq!(abi_repay.marketParams.loanToken, params.loan_token);
    assert_eq!(
        abi_repay.marketParams.collateralToken,
        params.collateral_token
    );
    assert_eq!(abi_repay.marketParams.lltv, params.lltv);
    assert_eq!(abi_repay.assets, U256::from(1_500_000_000_u64));
    assert_eq!(abi_repay.onBehalfOf, sample_owner());

    // Morpho Blue supplyCollateral
    let supply_action = DefenseAction::MorphoSupplyCollateral {
        market_params: params.clone(),
        assets: U256::from(3_000_000_u64),
        on_behalf_of: sample_owner(),
    };
    let guarded_supply = build_guarded_calldata(&supply_action, sample_owner(), &codes).unwrap();
    assert_eq!(guarded_supply.selector, SELECTOR_MORPHO_SUPPLY_COLLATERAL);
    let dec_supply = decode_erc8021_schema0(&guarded_supply.full_calldata).unwrap();
    assert_eq!(dec_supply.abi_prefix, guarded_supply.abi_calldata);
    assert_eq!(dec_supply.codes, codes);

    let abi_supply = IMorphoBlue::supplyCollateralCall::abi_decode(&dec_supply.abi_prefix).unwrap();
    assert_eq!(abi_supply.assets, U256::from(3_000_000_u64));
    assert_eq!(abi_supply.onBehalfOf, sample_owner());
}

#[test]
fn test_erc8021_decoder_rejects_invalid_suffixes() {
    let base_abi = vec![0x57, 0x3a, 0xde, 0x81, 0x01, 0x02, 0x03, 0x04];
    let valid = append_erc8021_schema0(&base_abi, &["superguard".into()]).unwrap();

    // Tampered marker
    let mut bad_marker = valid.clone();
    *bad_marker.last_mut().unwrap() ^= 0xff;
    assert_eq!(
        decode_erc8021_schema0(&bad_marker),
        Err(Erc8021Error::InvalidMarker)
    );

    // Unsupported schema_id (0x01 instead of 0x00)
    let mut bad_schema = valid.clone();
    let idx = bad_schema.len() - 17;
    bad_schema[idx] = 0x01;
    assert_eq!(
        decode_erc8021_schema0(&bad_schema),
        Err(Erc8021Error::UnsupportedSchemaId { schema_id: 0x01 })
    );

    // Invalid codes_len (0)
    let mut zero_len = valid.clone();
    let len_idx = zero_len.len() - 18;
    zero_len[len_idx] = 0;
    assert!(matches!(
        decode_erc8021_schema0(&zero_len),
        Err(Erc8021Error::InvalidCodesLength { .. })
    ));

    // Empty codes rejected by encoder
    assert_eq!(
        encode_erc8021_schema0_suffix(&[]),
        Err(Erc8021Error::EmptyCodes)
    );

    // Comma inside a single builder code rejected
    assert!(matches!(
        encode_erc8021_schema0_suffix(&["bad,code".into()]),
        Err(Erc8021Error::InvalidBuilderCode { .. })
    ));
}

#[tokio::test]
async fn test_end_to_end_keeper_dry_run_tydro_and_morpho_json_audit_log() {
    let engine = KeeperEngine::new(KeeperConfig::default());
    let sim = FixedSimClient::improving(0.28);

    // 1. Ink Tydro kBTC/USDC position: HF = (10000 * 0.87) / 7400 = 1.1757 (Tier 2)
    let tydro_b1 = sample_tydro_snapshot("ink-kbtc-1", 10_000.0, 7_400.0, 1000, 10_000);
    let r1 = engine.evaluate(&tydro_b1, &sim).await;
    assert!(r1.dry_run);
    assert!(matches!(
        r1.outcome,
        DecisionOutcome::PendingTier2 {
            streak_blocks: 1,
            ..
        }
    ));

    // Block 1001: 2nd consecutive Tier 2 block -> DryRunReady with ERC-8021 calldata
    let tydro_b2 = sample_tydro_snapshot("ink-kbtc-1", 10_000.0, 7_400.0, 1001, 10_002);
    let r2 = engine.evaluate(&tydro_b2, &sim).await;
    let json_tydro = r2.to_json().unwrap();
    assert!(json_tydro.contains("\"dry_run\":true"));
    assert!(json_tydro.contains("\"chain_id\":57073"));
    assert!(json_tydro.contains("\"action_kind\":\"tydro_repay\""));

    match &r2.outcome {
        DecisionOutcome::DryRunReady { tier, plan } => {
            assert_eq!(*tier, DefenseTier::Tier2AutoDefend);
            assert_eq!(plan.to, INK_TYDRO_POOL);
            assert_eq!(plan.erc8021_codes, vec!["superguard".to_string()]);
            assert!(plan.repay_usd > 1_390.0 && plan.repay_usd < 1_410.0);
            assert!(plan.simulated_hf_after >= r2.hf_before + 0.10);
        }
        other => panic!("expected DryRunReady for Tydro, got {other:?}"),
    }

    // 2. Base Morpho Blue cbBTC/USDC emergency position: HF = (10000 * 0.86) / 8100 = 1.0617 (Tier 3)
    let morpho_t3 = sample_morpho_snapshot("base-cbbtc-1", 10_000.0, 8_100.0, 5000, 20_000);
    let rm = engine.evaluate(&morpho_t3, &sim).await;
    let json_morpho = rm.to_json().unwrap();
    assert!(json_morpho.contains("\"chain_id\":8453"));
    assert!(json_morpho.contains("\"action_kind\":\"morpho_supply_collateral\""));

    match &rm.outcome {
        DecisionOutcome::DryRunReady { tier, plan } => {
            assert_eq!(*tier, DefenseTier::Tier3Emergency);
            assert_eq!(plan.to, BASE_MORPHO_BLUE);
            assert_eq!(plan.target_hf, 1.30);
            assert!(plan.supply_usd > 2_200.0);
        }
        other => panic!("expected DryRunReady for Morpho Blue, got {other:?}"),
    }
}

#[tokio::test]
async fn test_g5_rejects_spoofed_target_contract_address() {
    let spoofed = address!("dead00000000000000000000000000000000beef");

    // Direct G5 target check rejects spoofed addresses for both protocols.
    assert!(matches!(
        check_g5_target_address(ProtocolKind::TydroAaveV3, spoofed),
        Err(HaltReason::UnexpectedTargetContract {
            protocol: ProtocolKind::TydroAaveV3,
            actual,
            expected,
        }) if actual == spoofed && expected == INK_TYDRO_POOL
    ));
    assert!(matches!(
        check_g5_target_address(ProtocolKind::MorphoBlue, spoofed),
        Err(HaltReason::UnexpectedTargetContract {
            protocol: ProtocolKind::MorphoBlue,
            actual,
            expected,
        }) if actual == spoofed && expected == BASE_MORPHO_BLUE
    ));

    // End-to-end KeeperEngine::evaluate halts on spoofed Tydro pool even in Tier 3 Emergency.
    let engine = KeeperEngine::new(KeeperConfig::default());
    let sim = FixedSimClient::improving(0.30);

    let mut spoofed_tydro = sample_tydro_snapshot("ink-spoof-1", 10_000.0, 8_200.0, 100, 1_000);
    if let ProtocolCallContext::TydroAaveV3 { ref mut pool, .. } = spoofed_tydro.protocol_ctx {
        *pool = spoofed;
    }
    let res_tydro = engine.evaluate(&spoofed_tydro, &sim).await;
    assert!(matches!(
        res_tydro.outcome,
        DecisionOutcome::Halted {
            tier: DefenseTier::Tier3Emergency,
            reason: HaltReason::UnexpectedTargetContract {
                protocol: ProtocolKind::TydroAaveV3,
                actual,
                expected,
            },
        } if actual == spoofed && expected == INK_TYDRO_POOL
    ));

    // End-to-end KeeperEngine::evaluate halts on spoofed Morpho Blue singleton too.
    let mut spoofed_morpho = sample_morpho_snapshot("base-spoof-1", 10_000.0, 8_100.0, 100, 1_000);
    if let ProtocolCallContext::MorphoBlue { ref mut morpho, .. } = spoofed_morpho.protocol_ctx {
        *morpho = spoofed;
    }
    let res_morpho = engine.evaluate(&spoofed_morpho, &sim).await;
    assert!(matches!(
        res_morpho.outcome,
        DecisionOutcome::Halted {
            tier: DefenseTier::Tier3Emergency,
            reason: HaltReason::UnexpectedTargetContract {
                protocol: ProtocolKind::MorphoBlue,
                actual,
                expected,
            },
        } if actual == spoofed && expected == BASE_MORPHO_BLUE
    ));
}

#[tokio::test]
async fn test_canonical_chain_and_contract_constants_and_rpc_url_validation() {
    assert_eq!(ChainId::Ink.as_u64(), 57073);
    assert_eq!(ChainId::Base.as_u64(), 8453);
    assert_eq!(
        INK_TYDRO_POOL,
        address!("2816cf15F6d2A220E789aA011D5EE4eB6c47FEbA")
    );
    assert_eq!(
        INK_TYDRO_POOL_ADDRESSES_PROVIDER,
        address!("4172E6aAEC070ACB31aaCE343A58c93E4C70f44D")
    );
    assert_eq!(
        INK_TYDRO_PROTOCOL_DATA_PROVIDER,
        address!("96086C25d13943C80Ff9a19791a40Df6aFC08328")
    );
    assert_eq!(
        INK_KBTC,
        address!("73E0C0d45E048D25Fc26Fa3159b0aA04BfA4Db98")
    );
    assert_eq!(
        INK_USDC,
        address!("2D270e6886d130D724215A266106e6832161EAEd")
    );
    assert_eq!(
        INK_WETH,
        address!("4200000000000000000000000000000000000006")
    );
    assert_eq!(
        INK_WEETH,
        address!("A3D68b74bF0528fdD07263c60d6488749044914b")
    );
    assert_eq!(
        BASE_MORPHO_BLUE,
        address!("BBBBBbbBBb9cC5e90e3b3Af64bdAF62C37EEFFCb")
    );
    assert_eq!(
        BASE_MORPHO_ORACLE_CBBTC_WETH,
        address!("10b95702a0ce895972C91e432C4f7E19811D320E")
    );

    // Verify Base Morpho Blue cbBTC/WETH marketId matches canonical verified ID.
    let cbbtc_weth = MorphoMarketParams {
        loan_token: BASE_WETH,
        collateral_token: BASE_CBBTC,
        oracle: BASE_MORPHO_ORACLE_CBBTC_WETH,
        irm: BASE_MORPHO_ADAPTIVE_IRM,
        lltv: U256::from(915_000_000_000_000_000_u128),
    };
    assert_eq!(cbbtc_weth.market_id(), BASE_MORPHO_MARKET_ID_CBBTC_WETH);

    // Invalid RPC URL fails cleanly before network I/O
    let bad_client = ReadOnlyRpcClient::new("not-a-valid-url");
    let err = bad_client.verify_chain_id(ChainId::Ink).await.unwrap_err();
    assert!(err.to_string().contains("invalid RPC URL"));
}
