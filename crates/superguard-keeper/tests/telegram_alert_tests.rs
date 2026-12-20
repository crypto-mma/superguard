use superguard_keeper::telegram_alert::{
    recommended_poll_interval_sec, AlertDecision, AlertPollSample, AlertProfile, AlertTier,
    AlertTriggerReason, InvalidMetricReason, PositionAlertState, StaleOrReorgReason,
    TelegramAlertConfig,
};
use superguard_keeper::telegram_format::{
    build_deep_link_url, format_alert_message, format_recovery_message, format_usd_commas,
    format_watch_confirmation, hash_wallet_id, is_valid_evm_address, is_valid_utc_hhmm,
    parse_bot_command, parse_telegram_command, truncate_address, AlertLang, AlertMessageParams,
    BotCommand, DeepLinkParams, DefenseComparisonLine, PrivacyKpiTracker, TelegramFormatError,
    MIDDLE_DOT, RIGHT_ARROW, UNICODE_ELLIPSIS, ZERO_EVM_ADDRESS,
};
use superguard_keeper::ChainId;

const SAMPLE_ADDR: &str = "0xAb1234567890abcdef1234567890abcdef129F3c";
const SAMPLE_ADDR_LOWER: &str = "0xab1234567890abcdef1234567890abcdef129f3c";

fn sample(hf: f64, block: u64, now_ts: u64) -> AlertPollSample {
    AlertPollSample {
        hf,
        collateral_usd: 10_000.0,
        debt_usd: 7_200.0,
        oracle_price: 95_000.0,
        block_number: block,
        block_timestamp: now_ts.saturating_sub(4),
        now_ts,
        secondary_oracle_price: None,
    }
}

fn assert_text_hygiene(text: &str) {
    assert!(!text.contains('\u{2014}'), "em dash found in: {text}");
    assert!(!text.contains('\u{2013}'), "en dash found in: {text}");
    let lower = text.to_lowercase();
    for forbidden in [
        "urgent",
        "danger",
        "act now",
        "you will be liquidated",
        "save",
        "recommended",
        "추천",
        "절약",
    ] {
        assert!(
            !lower.contains(forbidden),
            "forbidden word '{forbidden}' found in: {text}"
        );
    }
    for ch in text.chars() {
        let cp = ch as u32;
        assert!(
            !(0x1F300..=0x1FAFF).contains(&cp) && !(0x2600..=0x27BF).contains(&cp),
            "emoji U+{cp:04X} found in: {text}"
        );
    }
}

#[test]
fn test_adaptive_polling_intervals_standard_and_emode() {
    // Standard: >= 1.50 -> 300s, [1.15, 1.50) -> 60s, < 1.15 -> 15s
    assert_eq!(
        recommended_poll_interval_sec(1.50, AlertProfile::Standard),
        300
    );
    assert_eq!(
        recommended_poll_interval_sec(2.10, AlertProfile::Standard),
        300
    );
    assert_eq!(
        recommended_poll_interval_sec(1.49, AlertProfile::Standard),
        60
    );
    assert_eq!(
        recommended_poll_interval_sec(1.25, AlertProfile::Standard),
        60
    );
    assert_eq!(
        recommended_poll_interval_sec(1.15, AlertProfile::Standard),
        60
    );
    assert_eq!(
        recommended_poll_interval_sec(1.14, AlertProfile::Standard),
        15
    );
    assert_eq!(
        recommended_poll_interval_sec(1.04, AlertProfile::Standard),
        15
    );

    // E-Mode / High-LLTV: >= 1.20 -> 300s, [1.05, 1.20) -> 60s, < 1.05 -> 15s
    assert_eq!(
        recommended_poll_interval_sec(1.20, AlertProfile::EModeHighLltv),
        300
    );
    assert_eq!(
        recommended_poll_interval_sec(1.19, AlertProfile::EModeHighLltv),
        60
    );
    assert_eq!(
        recommended_poll_interval_sec(1.05, AlertProfile::EModeHighLltv),
        60
    );
    assert_eq!(
        recommended_poll_interval_sec(1.049, AlertProfile::EModeHighLltv),
        15
    );
    assert_eq!(
        recommended_poll_interval_sec(1.01, AlertProfile::EModeHighLltv),
        15
    );
}

#[test]
fn test_debounce_watch_urgent_two_polls_critical_one_poll() {
    let cfg = TelegramAlertConfig::default();

    // Watch requires 2 consecutive polls; a single wick resets cleanly
    let mut state = PositionAlertState::new(AlertProfile::Standard);
    let p1 = state.evaluate_poll(&sample(1.22, 100, 1_000), &cfg);
    assert!(matches!(
        p1,
        AlertDecision::PendingDebounce {
            target_tier: AlertTier::Watch,
            streak: 1,
            required: 2,
            ..
        }
    ));
    let wick_reset = state.evaluate_poll(&sample(1.30, 101, 1_060), &cfg);
    assert!(matches!(wick_reset, AlertDecision::NoAlertSafe { .. }));
    assert_eq!(state.pending_streak, 0);

    // Fresh 2 consecutive Watch polls -> sends Watch alert
    assert!(matches!(
        state.evaluate_poll(&sample(1.23, 102, 1_120), &cfg),
        AlertDecision::PendingDebounce {
            target_tier: AlertTier::Watch,
            streak: 1,
            ..
        }
    ));
    let watch_sent = state.evaluate_poll(&sample(1.22, 103, 1_180), &cfg);
    assert!(matches!(
        watch_sent,
        AlertDecision::SendAlert {
            tier: AlertTier::Watch,
            trigger: AlertTriggerReason::InitialEntry,
            ..
        }
    ));

    // Critical requires only 1 qualifying poll after Fail-Closed guards pass
    let mut crit_state = PositionAlertState::new(AlertProfile::Standard);
    let crit_sent = crit_state.evaluate_poll(&sample(1.06, 200, 2_000), &cfg);
    assert!(matches!(
        crit_sent,
        AlertDecision::SendAlert {
            tier: AlertTier::Critical,
            trigger: AlertTriggerReason::InitialEntry,
            next_poll_sec: 15,
            ..
        }
    ));
}

#[test]
fn test_escalation_bypasses_cooldown_and_same_tier_respects_cooldown() {
    let cfg = TelegramAlertConfig::default();
    let mut state = PositionAlertState::new(AlertProfile::Standard);

    // Enter Watch (2 polls) at t = 1_060
    let _ = state.evaluate_poll(&sample(1.22, 100, 1_000), &cfg);
    let w = state.evaluate_poll(&sample(1.22, 101, 1_060), &cfg);
    assert!(matches!(
        w,
        AlertDecision::SendAlert {
            tier: AlertTier::Watch,
            ..
        }
    ));

    // Same-tier Watch 100s later (< 21_600s cooldown, drop 0.01 < 0.03) -> suppressed
    let sup = state.evaluate_poll(&sample(1.21, 102, 1_160), &cfg);
    assert!(matches!(
        sup,
        AlertDecision::SuppressedCooldown {
            tier: AlertTier::Watch,
            ..
        }
    ));

    // Escalate Watch -> Urgent immediately inside Watch cooldown (2 Urgent polls)
    let u1 = state.evaluate_poll(&sample(1.13, 103, 1_175), &cfg);
    assert!(matches!(
        u1,
        AlertDecision::PendingDebounce {
            target_tier: AlertTier::Urgent,
            streak: 1,
            required: 2,
            ..
        }
    ));
    let u2 = state.evaluate_poll(&sample(1.12, 104, 1_190), &cfg);
    assert!(matches!(
        u2,
        AlertDecision::SendAlert {
            tier: AlertTier::Urgent,
            trigger: AlertTriggerReason::Escalation {
                from: AlertTier::Watch
            },
            ..
        }
    ));

    // Same-tier Urgent inside 3_600s cooldown -> suppressed
    let u_sup = state.evaluate_poll(&sample(1.11, 105, 1_250), &cfg);
    assert!(matches!(
        u_sup,
        AlertDecision::SuppressedCooldown {
            tier: AlertTier::Urgent,
            ..
        }
    ));

    // Same-tier Urgent after 3_600s -> re-alerts via CooldownElapsed
    let u_cd = state.evaluate_poll(&sample(1.11, 200, 1_190 + 3_600), &cfg);
    assert!(matches!(
        u_cd,
        AlertDecision::SendAlert {
            tier: AlertTier::Urgent,
            trigger: AlertTriggerReason::CooldownElapsed,
            ..
        }
    ));

    // Escalate Urgent -> Critical 15s later (1 poll) -> bypasses cooldown immediately
    let c1 = state.evaluate_poll(&sample(1.06, 201, 1_190 + 3_615), &cfg);
    assert!(matches!(
        c1,
        AlertDecision::SendAlert {
            tier: AlertTier::Critical,
            trigger: AlertTriggerReason::Escalation {
                from: AlertTier::Urgent
            },
            ..
        }
    ));

    // Same-tier Critical inside 900s cooldown (drop 0.01 < 0.03) -> suppressed; after 900s -> sent
    assert!(matches!(
        state.evaluate_poll(&sample(1.05, 202, 1_190 + 3_615 + 899), &cfg),
        AlertDecision::SuppressedCooldown {
            tier: AlertTier::Critical,
            ..
        }
    ));
    assert!(matches!(
        state.evaluate_poll(&sample(1.05, 203, 1_190 + 3_615 + 900), &cfg),
        AlertDecision::SendAlert {
            tier: AlertTier::Critical,
            trigger: AlertTriggerReason::CooldownElapsed,
            ..
        }
    ));
}

#[test]
fn test_rapid_drop_exception_standard_and_emode() {
    let cfg = TelegramAlertConfig::default();

    // Standard: drop >= 0.03 below last alerted HF bypasses same-tier cooldown
    let mut std_state = PositionAlertState::new(AlertProfile::Standard);
    let _ = std_state.evaluate_poll(&sample(1.23, 100, 1_000), &cfg);
    let _ = std_state.evaluate_poll(&sample(1.23, 101, 1_060), &cfg);
    // 30s later (well within 21_600s Watch cooldown), HF drops 0.03 to 1.20 -> re-alerts Watch
    let rapid = std_state.evaluate_poll(&sample(1.20, 102, 1_090), &cfg);
    assert!(matches!(
        rapid,
        AlertDecision::SendAlert {
            tier: AlertTier::Watch,
            trigger: AlertTriggerReason::RapidDrop { .. },
            ..
        }
    ));

    // E-Mode / High-LLTV: drop >= 0.015 bypasses same-tier cooldown
    let mut emode_state = PositionAlertState::new(AlertProfile::EModeHighLltv);
    let _ = emode_state.evaluate_poll(&sample(1.09, 100, 1_000), &cfg);
    let _ = emode_state.evaluate_poll(&sample(1.09, 101, 1_060), &cfg);
    // Drop of 0.010 (< 0.015) stays suppressed
    assert!(matches!(
        emode_state.evaluate_poll(&sample(1.08, 102, 1_090), &cfg),
        AlertDecision::SuppressedCooldown {
            tier: AlertTier::Watch,
            ..
        }
    ));
    // Drop of 0.015 (1.09 -> 1.075) re-alerts Watch immediately
    let emode_rapid = emode_state.evaluate_poll(&sample(1.075, 103, 1_105), &cfg);
    assert!(matches!(
        emode_rapid,
        AlertDecision::SendAlert {
            tier: AlertTier::Watch,
            trigger: AlertTriggerReason::RapidDrop { .. },
            ..
        }
    ));
}

#[test]
fn test_recovery_alert_only_for_urgent_or_critical_and_silent_for_watch() {
    let cfg = TelegramAlertConfig::default();

    // Case 1: Watch-only -> recovery >= 1.32 for 2 polls resets silently (0 recovery alert)
    let mut watch_state = PositionAlertState::new(AlertProfile::Standard);
    let _ = watch_state.evaluate_poll(&sample(1.22, 10, 1_000), &cfg);
    let _ = watch_state.evaluate_poll(&sample(1.22, 11, 1_060), &cfg);
    assert_eq!(watch_state.active_tier, AlertTier::Watch);

    // Deadband 1.28 (< 1.32) holds
    assert!(matches!(
        watch_state.evaluate_poll(&sample(1.28, 12, 1_120), &cfg),
        AlertDecision::HoldHysteresisBand {
            active_tier: AlertTier::Watch,
            ..
        }
    ));

    // Poll 1 at 1.32 -> PendingRecovery; Poll 2 at 1.33 -> SilentRecoveryReset
    assert!(matches!(
        watch_state.evaluate_poll(&sample(1.32, 13, 1_180), &cfg),
        AlertDecision::PendingRecovery { streak: 1, .. }
    ));
    let silent = watch_state.evaluate_poll(&sample(1.33, 14, 1_240), &cfg);
    assert!(matches!(silent, AlertDecision::SilentRecoveryReset { .. }));
    assert!(!silent.is_alert_sent());
    assert_eq!(watch_state.active_tier, AlertTier::Safe);

    // Case 2: Urgent -> recovery >= watch_recover (1.32) for 2 consecutive polls emits 1 SendRecovery
    let mut urgent_state = PositionAlertState::new(AlertProfile::Standard);
    let _ = urgent_state.evaluate_poll(&sample(1.12, 20, 2_000), &cfg);
    let _ = urgent_state.evaluate_poll(&sample(1.12, 21, 2_015), &cfg);
    assert_eq!(urgent_state.active_tier, AlertTier::Urgent);

    // 1 poll at 1.33 then dip to 1.20 resets recovery streak
    assert!(matches!(
        urgent_state.evaluate_poll(&sample(1.33, 22, 2_030), &cfg),
        AlertDecision::PendingRecovery { streak: 1, .. }
    ));
    assert!(matches!(
        urgent_state.evaluate_poll(&sample(1.20, 23, 2_045), &cfg),
        AlertDecision::HoldHysteresisBand {
            active_tier: AlertTier::Urgent,
            ..
        }
    ));
    assert_eq!(urgent_state.recovery_streak, 0);

    // 2 consecutive polls at 1.32 -> emits SendRecovery with reset_level 1.32 and resets to Safe
    assert!(matches!(
        urgent_state.evaluate_poll(&sample(1.32, 24, 2_060), &cfg),
        AlertDecision::PendingRecovery { streak: 1, .. }
    ));
    let rec = urgent_state.evaluate_poll(&sample(1.32, 25, 2_120), &cfg);
    assert!(matches!(
        rec,
        AlertDecision::SendRecovery {
            from_tier: AlertTier::Urgent,
            reset_level,
            ..
        } if (reset_level - 1.32).abs() < 1e-9
    ));
    assert_eq!(urgent_state.active_tier, AlertTier::Safe);

    // Case 3: E-Mode Critical -> recovery >= watch_recover (1.15) for 2 polls emits SendRecovery
    let mut crit_emode = PositionAlertState::new(AlertProfile::EModeHighLltv);
    let _ = crit_emode.evaluate_poll(&sample(1.01, 30, 3_000), &cfg);
    assert_eq!(crit_emode.active_tier, AlertTier::Critical);
    assert!(matches!(
        crit_emode.evaluate_poll(&sample(1.15, 31, 3_015), &cfg),
        AlertDecision::PendingRecovery { streak: 1, .. }
    ));
    let crit_rec = crit_emode.evaluate_poll(&sample(1.16, 32, 3_030), &cfg);
    assert!(matches!(
        crit_rec,
        AlertDecision::SendRecovery {
            from_tier: AlertTier::Critical,
            reset_level,
            ..
        } if (reset_level - 1.15).abs() < 1e-9
    ));
    assert_eq!(crit_emode.active_tier, AlertTier::Safe);
}

#[test]
fn test_jury_p1_1_standard_critical_to_1_14_no_oscillation_or_false_recovery() {
    let cfg = TelegramAlertConfig::default();
    let mut state = PositionAlertState::new(AlertProfile::Standard);

    let crit = state.evaluate_poll(&sample(1.05, 100, 1_000), &cfg);
    assert!(matches!(
        crit,
        AlertDecision::SendAlert {
            tier: AlertTier::Critical,
            ..
        }
    ));

    // Hold HF 1.14 (above critical_recover 1.13, still < urgent_enter 1.15 and < watch_recover 1.32)
    // for 4 consecutive polls -> 0 SendRecovery and 0 Urgent re-alerts!
    for idx in 1..=4_u64 {
        let dec = state.evaluate_poll(&sample(1.14, 100 + idx, 1_000 + idx * 15), &cfg);
        assert!(
            !dec.is_alert_sent(),
            "unexpected alert on poll {idx} at HF 1.14: {dec:?}"
        );
        assert!(
            !matches!(dec, AlertDecision::SendRecovery { .. }),
            "false SendRecovery on poll {idx} at HF 1.14"
        );
    }

    // Active tier stepped down silently to Urgent while preserving highest_alerted_tier = Critical
    assert_eq!(state.active_tier, AlertTier::Urgent);
    assert_eq!(state.highest_alerted_tier, Some(AlertTier::Critical));
}

#[test]
fn test_jury_p1_1_standard_urgent_to_1_23_no_oscillation_or_false_recovery() {
    let cfg = TelegramAlertConfig::default();
    let mut state = PositionAlertState::new(AlertProfile::Standard);

    let _ = state.evaluate_poll(&sample(1.12, 200, 2_000), &cfg);
    let urg = state.evaluate_poll(&sample(1.12, 201, 2_015), &cfg);
    assert!(matches!(
        urg,
        AlertDecision::SendAlert {
            tier: AlertTier::Urgent,
            ..
        }
    ));

    // Hold HF 1.23 (above urgent_recover 1.22, still < watch_enter 1.25 and < watch_recover 1.32)
    // for 4 consecutive polls -> 0 SendRecovery and 0 Watch re-alerts!
    for idx in 1..=4_u64 {
        let dec = state.evaluate_poll(&sample(1.23, 201 + idx, 2_015 + idx * 60), &cfg);
        assert!(
            !dec.is_alert_sent(),
            "unexpected alert on poll {idx} at HF 1.23: {dec:?}"
        );
        assert!(
            !matches!(dec, AlertDecision::SendRecovery { .. }),
            "false SendRecovery on poll {idx} at HF 1.23"
        );
    }

    assert_eq!(state.active_tier, AlertTier::Watch);
    assert_eq!(state.highest_alerted_tier, Some(AlertTier::Urgent));
}

#[test]
fn test_jury_p1_1_emode_critical_to_1_06_no_oscillation_then_recovers_above_1_15() {
    let cfg = TelegramAlertConfig::default();
    let mut state = PositionAlertState::new(AlertProfile::EModeHighLltv);

    let crit = state.evaluate_poll(&sample(1.01, 300, 3_000), &cfg);
    assert!(matches!(
        crit,
        AlertDecision::SendAlert {
            tier: AlertTier::Critical,
            ..
        }
    ));

    // Hold HF 1.06 (above critical_recover 1.05, < watch_recover 1.15) for 4 consecutive polls
    for idx in 1..=4_u64 {
        let dec = state.evaluate_poll(&sample(1.06, 300 + idx, 3_000 + idx * 15), &cfg);
        assert!(
            !dec.is_alert_sent(),
            "unexpected alert on poll {idx} at E-Mode HF 1.06: {dec:?}"
        );
    }
    assert_eq!(state.active_tier, AlertTier::Urgent);
    assert_eq!(state.highest_alerted_tier, Some(AlertTier::Critical));

    // Now hold HF >= 1.15 for 2 consecutive polls -> emits exactly 1 SendRecovery and resets to Safe
    let p1 = state.evaluate_poll(&sample(1.15, 305, 3_120), &cfg);
    assert!(matches!(p1, AlertDecision::PendingRecovery { streak: 1, .. }));
    let p2 = state.evaluate_poll(&sample(1.16, 306, 3_180), &cfg);
    assert!(matches!(
        p2,
        AlertDecision::SendRecovery {
            from_tier: AlertTier::Critical,
            reset_level,
            ..
        } if (reset_level - 1.15).abs() < 1e-9
    ));
    assert_eq!(state.active_tier, AlertTier::Safe);
    assert_eq!(state.highest_alerted_tier, None);
}

#[test]
fn test_daily_cap_12_for_watch_urgent_and_critical_exempt() {
    let cfg = TelegramAlertConfig::default();
    let mut state = PositionAlertState::new(AlertProfile::Standard);

    let mut block = 1_000_u64;
    let mut ts = 100_000_u64;

    // Trigger 12 Urgent alerts spaced 3_700s apart (all within 24h = 86_400s: 11 * 3700 = 40_700s)
    let _ = state.evaluate_poll(&sample(1.12, block, ts), &cfg);
    block += 1;
    ts += 15;
    let first = state.evaluate_poll(&sample(1.12, block, ts), &cfg);
    assert!(matches!(
        first,
        AlertDecision::SendAlert {
            tier: AlertTier::Urgent,
            ..
        }
    ));

    for _ in 1..12 {
        block += 10;
        ts += 3_700;
        let dec = state.evaluate_poll(&sample(1.12, block, ts), &cfg);
        assert!(matches!(
            dec,
            AlertDecision::SendAlert {
                tier: AlertTier::Urgent,
                ..
            }
        ));
    }
    assert_eq!(state.watch_urgent_sent_in_window(ts, 86_400), 12);

    // 13th Urgent alert within 24h is suppressed by daily cap
    block += 10;
    ts += 3_700;
    let capped = state.evaluate_poll(&sample(1.12, block, ts), &cfg);
    assert!(matches!(
        capped,
        AlertDecision::SuppressedDailyCap {
            tier: AlertTier::Urgent,
            sent_in_24h: 12,
            max_per_24h: 12,
            ..
        }
    ));

    // Critical is EXEMPT from the 12/24h daily cap and sends immediately!
    block += 1;
    ts += 15;
    let crit = state.evaluate_poll(&sample(1.05, block, ts), &cfg);
    assert!(matches!(
        crit,
        AlertDecision::SendAlert {
            tier: AlertTier::Critical,
            ..
        }
    ));
}

#[test]
fn test_fail_closed_guard1_invalid_metrics_blocked() {
    let cfg = TelegramAlertConfig::default();
    let mut state = PositionAlertState::new(AlertProfile::Standard);

    // 1) debt == 0
    let mut s = sample(1.05, 100, 1_000);
    s.debt_usd = 0.0;
    assert_eq!(
        state.evaluate_poll(&s, &cfg),
        AlertDecision::BlockedInvalidMetrics {
            reason: InvalidMetricReason::ZeroOrInvalidDebt
        }
    );

    // 2) collateral == 0
    let mut s = sample(1.05, 101, 1_015);
    s.collateral_usd = 0.0;
    assert_eq!(
        state.evaluate_poll(&s, &cfg),
        AlertDecision::BlockedInvalidMetrics {
            reason: InvalidMetricReason::ZeroOrInvalidCollateral
        }
    );

    // 3) oracle_price == 0
    let mut s = sample(1.05, 102, 1_030);
    s.oracle_price = 0.0;
    assert_eq!(
        state.evaluate_poll(&s, &cfg),
        AlertDecision::BlockedInvalidMetrics {
            reason: InvalidMetricReason::ZeroOrInvalidOraclePrice
        }
    );

    // 4) NaN, negative, zero, Infinity, and uint256.max-like HF (> 1e12)
    for bad_hf in [f64::NAN, f64::INFINITY, 0.0, -1.0, 1e13, 1.15e59] {
        let s = sample(bad_hf, 103, 1_045);
        assert_eq!(
            state.evaluate_poll(&s, &cfg),
            AlertDecision::BlockedInvalidMetrics {
                reason: InvalidMetricReason::InvalidOrSentinelHf
            }
        );
    }

    assert_eq!(state.active_tier, AlertTier::Safe);
}

#[test]
fn test_fail_closed_guard2_stale_block_and_reorg_blocked() {
    let cfg = TelegramAlertConfig::default();
    let mut state = PositionAlertState::new(AlertProfile::Standard);

    // Establish valid block 500
    let _ = state.evaluate_poll(&sample(1.40, 500, 10_000), &cfg);
    assert_eq!(state.last_block_number, Some(500));

    // Reorg: block_number < last_block_number (499 < 500) -> blocked even at Critical HF!
    let reorg = state.evaluate_poll(&sample(1.02, 499, 10_010), &cfg);
    assert_eq!(
        reorg,
        AlertDecision::BlockedStaleOrReorg {
            reason: StaleOrReorgReason::BlockRegressed {
                block_number: 499,
                last_block_number: 500,
            }
        }
    );
    assert_eq!(state.active_tier, AlertTier::Safe);

    // Stale block: now_ts - block_timestamp = 121 (> 120) -> blocked even at Critical HF!
    let stale = AlertPollSample {
        hf: 1.02,
        collateral_usd: 10_000.0,
        debt_usd: 8_400.0,
        oracle_price: 95_000.0,
        block_number: 501,
        block_timestamp: 10_000,
        now_ts: 10_121,
        secondary_oracle_price: None,
    };
    assert_eq!(
        state.evaluate_poll(&stale, &cfg),
        AlertDecision::BlockedStaleOrReorg {
            reason: StaleOrReorgReason::BlockStale {
                block_age_sec: 121,
                max_block_age_sec: 120,
            }
        }
    );
    assert_eq!(state.active_tier, AlertTier::Safe);
}

#[test]
fn test_fail_closed_guard3_oracle_spike_needs_crosscheck_and_passes_when_agreed() {
    let cfg = TelegramAlertConfig::default();
    let mut state = PositionAlertState::new(AlertProfile::Standard);

    // Baseline oracle = $100,000 at t = 1_000
    let mut base = sample(1.40, 100, 1_000);
    base.oracle_price = 100_000.0;
    let _ = state.evaluate_poll(&base, &cfg);

    // 40% drop to $60,000 within 10s (<= 15s) with NO secondary RPC -> NeedsCrossCheck
    let mut spike_no_sec = sample(1.03, 101, 1_010);
    spike_no_sec.oracle_price = 60_000.0;
    let held = state.evaluate_poll(&spike_no_sec, &cfg);
    assert!(matches!(held, AlertDecision::NeedsCrossCheck { .. }));
    assert!(!held.is_alert_sent());
    assert_eq!(state.active_tier, AlertTier::Safe);

    // Secondary RPC DISAGREES ($98,000 vs $60,000) -> still NeedsCrossCheck
    let mut spike_disagree = spike_no_sec;
    spike_disagree.secondary_oracle_price = Some(98_000.0);
    assert!(matches!(
        state.evaluate_poll(&spike_disagree, &cfg),
        AlertDecision::NeedsCrossCheck { .. }
    ));
    assert_eq!(state.active_tier, AlertTier::Safe);

    // Secondary RPC AGREES ($60,500 vs $60,000, < 5% tolerance) -> Critical alert passes!
    let mut spike_agree = spike_no_sec;
    spike_agree.secondary_oracle_price = Some(60_500.0);
    let sent = state.evaluate_poll(&spike_agree, &cfg);
    assert!(matches!(
        sent,
        AlertDecision::SendAlert {
            tier: AlertTier::Critical,
            ..
        }
    ));
}

#[test]
fn test_fail_closed_guard4_three_rpc_failures_zero_alerts_and_preserves_state() {
    let cfg = TelegramAlertConfig::default();
    let mut state = PositionAlertState::new(AlertProfile::Standard);

    // Establish active Urgent state with cooldown & 1 daily alert recorded
    let _ = state.evaluate_poll(&sample(1.12, 100, 1_000), &cfg);
    let sent = state.evaluate_poll(&sample(1.12, 101, 1_015), &cfg);
    assert!(matches!(
        sent,
        AlertDecision::SendAlert {
            tier: AlertTier::Urgent,
            ..
        }
    ));

    let snapshot_tier = state.active_tier;
    let snapshot_last_ts = state.last_alert_ts;
    let snapshot_last_hf = state.last_alert_hf;
    let snapshot_block = state.last_block_number;
    let snapshot_daily = state.daily_watch_urgent_ts.len();

    // 3 consecutive RPC failures -> 0 alerts AND state machine is preserved intact
    for expected in 1..=3 {
        let dec = state.record_rpc_failure();
        assert_eq!(
            dec,
            AlertDecision::RpcFailureHeld {
                consecutive_failures: expected
            }
        );
        assert!(!dec.is_alert_sent());
        assert!(dec.is_blocked_false_alert());
    }

    assert_eq!(state.consecutive_rpc_failures, 3);
    assert_eq!(state.active_tier, snapshot_tier);
    assert_eq!(state.last_alert_ts, snapshot_last_ts);
    assert_eq!(state.last_alert_hf, snapshot_last_hf);
    assert_eq!(state.last_block_number, snapshot_block);
    assert_eq!(state.daily_watch_urgent_ts.len(), snapshot_daily);

    // Next valid poll inside Urgent cooldown is still properly suppressed (cooldown NOT wiped!)
    let next = state.evaluate_poll(&sample(1.12, 105, 1_500), &cfg);
    assert!(matches!(
        next,
        AlertDecision::SuppressedCooldown {
            tier: AlertTier::Urgent,
            ..
        }
    ));
    assert_eq!(state.consecutive_rpc_failures, 0);
}

#[test]
fn test_formatter_en_ko_compact_positive_buffer_single_button_and_hygiene() {
    assert_eq!(
        truncate_address(SAMPLE_ADDR).unwrap(),
        format!("0xAb12{UNICODE_ELLIPSIS}9F3c")
    );
    assert_eq!(format_usd_commas(1_639.0), "$1,639");
    assert_eq!(format_usd_commas(2_996.2), "$2,996");

    let params = AlertMessageParams {
        chat_id: "12345".to_string(),
        wallet_address: SAMPLE_ADDR.to_string(),
        market_slug: "morpho-cbbtc-usdc".to_string(),
        tier: AlertTier::Urgent,
        current_hf: 1.12,
        threshold_hf: 1.15,
        collateral_usd: 10_000.0,
        debt_usd: 7_680.0,
        target_hf: 1.45,
        alert_at_utc: "14:05".to_string(),
        defense_override: Some(DefenseComparisonLine {
            target_hf: 1.45,
            repay_usd: 1_749.0,
            add_collateral_usd: 2_949.0,
            less_capital_pct: 40.7,
        }),
    };

    let en = format_alert_message(&params, AlertLang::En).unwrap();
    assert_eq!(en.parse_mode, "HTML");
    assert_eq!(en.reply_markup.inline_keyboard.len(), 1);
    assert_eq!(en.reply_markup.inline_keyboard[0].len(), 1);
    assert_eq!(
        en.reply_markup.inline_keyboard[0][0].text,
        "Open in SuperGuard"
    );
    assert!(!en.reply_markup.inline_keyboard[0][0].url.contains("&lang=ko"));
    assert_eq!(
        en.text,
        format!(
            "<b>HF 1.12</b> {MIDDLE_DOT} Base Morpho cbBTC/USDC (below 1.15)\n\
             0xAb12{UNICODE_ELLIPSIS}9F3c {MIDDLE_DOT} 10.7% drop buffer to liquidation\n\
             Repay $1,749 USDC {RIGHT_ARROW} HF 1.45 (41% less capital)"
        )
    );
    assert!(!en.text.contains('\u{2212}'));
    assert_text_hygiene(&en.text);

    let ko = format_alert_message(&params, AlertLang::Ko).unwrap();
    assert_eq!(ko.reply_markup.inline_keyboard.len(), 1);
    assert_eq!(ko.reply_markup.inline_keyboard[0].len(), 1);
    assert_eq!(
        ko.reply_markup.inline_keyboard[0][0].text,
        "SuperGuard에서 열기"
    );
    assert!(ko.reply_markup.inline_keyboard[0][0].url.ends_with("&lang=ko"));
    assert_eq!(
        ko.text,
        format!(
            "<b>HF 1.12</b> {MIDDLE_DOT} Base Morpho cbBTC/USDC (기준 1.15 아래)\n\
             0xAb12{UNICODE_ELLIPSIS}9F3c {MIDDLE_DOT} 청산까지 하락 여유 10.7%\n\
             USDC $1,749 상환 {RIGHT_ARROW} HF 1.45 (필요 자본 41% 적음)"
        )
    );
    assert!(!ko.text.contains('\u{2212}'));
    assert_text_hygiene(&ko.text);

    // Omit 3rd line when repay <= 0
    let no_repay = AlertMessageParams {
        defense_override: Some(DefenseComparisonLine {
            target_hf: 1.45,
            repay_usd: 0.0,
            add_collateral_usd: 0.0,
            less_capital_pct: 0.0,
        }),
        ..params.clone()
    };
    let en_two_lines = format_alert_message(&no_repay, AlertLang::En).unwrap();
    assert_eq!(en_two_lines.text.lines().count(), 2);

    // /watch confirmation & Recovery (EN + KO)
    let watch_en =
        format_watch_confirmation(SAMPLE_ADDR, "morpho-cbbtc-usdc", 1.15, 1.21, AlertLang::En)
            .unwrap();
    assert_eq!(
        watch_en,
        format!(
            "Watching 0xAb12{UNICODE_ELLIPSIS}9F3c on Base Morpho {MIDDLE_DOT} cbBTC/USDC. I'll message you if HF drops below 1.15. Current HF 1.21. /stop to stop."
        )
    );
    assert_text_hygiene(&watch_en);

    let watch_ko =
        format_watch_confirmation(SAMPLE_ADDR, "morpho-cbbtc-usdc", 1.15, 1.21, AlertLang::Ko)
            .unwrap();
    assert_text_hygiene(&watch_ko);

    let rec_en = format_recovery_message("morpho-cbbtc-usdc", 1.32, 1.32, AlertLang::En).unwrap();
    assert_eq!(
        rec_en,
        format!(
            "HF back to 1.32 on Base Morpho {MIDDLE_DOT} cbBTC/USDC (above your 1.32 reset level)"
        )
    );
    assert_text_hygiene(&rec_en);

    let rec_ko = format_recovery_message("morpho-cbbtc-usdc", 1.32, 1.32, AlertLang::Ko).unwrap();
    assert_text_hygiene(&rec_ko);
}

#[test]
fn test_deep_link_url_builder_validates_hhmm_and_appends_lang_ko() {
    assert!(is_valid_utc_hhmm("00:00"));
    assert!(is_valid_utc_hhmm("14:05"));
    assert!(is_valid_utc_hhmm("23:59"));
    assert!(!is_valid_utc_hhmm("24:00"));
    assert!(!is_valid_utc_hhmm("99:99"));
    assert!(!is_valid_utc_hhmm("14:60"));
    assert!(!is_valid_utc_hhmm("1:05"));
    assert!(!is_valid_utc_hhmm(""));

    let url_en = build_deep_link_url(&DeepLinkParams {
        chain_slug: "base".to_string(),
        market_slug: "morpho-cbbtc-usdc".to_string(),
        collateral_usd: 10_000.0,
        debt_usd: 7_680.0,
        target_hf: 1.45,
        alert_hf: 1.12,
        alert_at_utc: "14:05".to_string(),
        tier: AlertTier::Urgent,
        lang: AlertLang::En,
    })
    .unwrap();

    assert_eq!(
        url_en,
        "https://crypto-mma.github.io/superguard/?chain=base&market=morpho-cbbtc-usdc&collateral=10000&debt=7680&targetHf=1.45&source=tg-alert&alertHf=1.12&alertAt=14:05&utm_source=tg_alert&utm_medium=urgent&utm_campaign=hf_loop"
    );
    for forbidden_param in ["privateKey", "privkey", "sign", "tx=", "calldata", "token="] {
        assert!(!url_en.contains(forbidden_param));
    }

    // Invalid alert_at_utc omitted, AlertLang::Ko appends &lang=ko
    let url_ko_bad_time = build_deep_link_url(&DeepLinkParams {
        chain_slug: "ink".to_string(),
        market_slug: "tydro-kbtc-usdc".to_string(),
        collateral_usd: 10_000.0,
        debt_usd: 7_200.0,
        target_hf: 1.45,
        alert_hf: 1.21,
        alert_at_utc: "99:99".to_string(),
        tier: AlertTier::Watch,
        lang: AlertLang::Ko,
    })
    .unwrap();
    assert!(!url_ko_bad_time.contains("alertAt="));
    assert!(url_ko_bad_time.ends_with("&utm_source=tg_alert&utm_medium=watch&utm_campaign=hf_loop&lang=ko"));
}

#[test]
fn test_command_parser_valid_invalid_and_rejects_zero_address() {
    assert_eq!(parse_bot_command("/stop").unwrap(), BotCommand::Stop);
    assert_eq!(
        parse_telegram_command("  /stop@SuperGuardAlertBot  ").unwrap(),
        BotCommand::Stop
    );

    let w1 = parse_bot_command(&format!(
        "/watch {SAMPLE_ADDR} base morpho-cbbtc-usdc hf<1.15"
    ))
    .unwrap();
    assert_eq!(
        w1,
        BotCommand::Watch {
            address: SAMPLE_ADDR.to_string(),
            chain: ChainId::Base,
            market_slug: "morpho-cbbtc-usdc".to_string(),
            custom_threshold_hf: Some(1.15),
        }
    );

    let w2 = parse_bot_command(&format!("/watch {SAMPLE_ADDR} ink tydro-kbtc-usdc")).unwrap();
    assert_eq!(
        w2,
        BotCommand::Watch {
            address: SAMPLE_ADDR.to_string(),
            chain: ChainId::Ink,
            market_slug: "tydro-kbtc-usdc".to_string(),
            custom_threshold_hf: None,
        }
    );

    // Reject zero address across validator, parser, truncator, and hasher (JURY P2-1)
    assert!(!is_valid_evm_address(ZERO_EVM_ADDRESS));
    assert_eq!(
        parse_telegram_command(&format!("/watch {ZERO_EVM_ADDRESS} base morpho-cbbtc-usdc"))
            .unwrap_err(),
        TelegramFormatError::InvalidAddress
    );
    assert_eq!(
        truncate_address(ZERO_EVM_ADDRESS).unwrap_err(),
        TelegramFormatError::InvalidAddress
    );
    assert_eq!(
        hash_wallet_id(ZERO_EVM_ADDRESS).unwrap_err(),
        TelegramFormatError::InvalidAddress
    );

    // Invalid address (too short / non-hex / no 0x)
    assert_eq!(
        parse_bot_command("/watch 0x1234 base morpho-cbbtc-usdc").unwrap_err(),
        TelegramFormatError::InvalidAddress
    );
    assert_eq!(
        parse_bot_command("/watch 0xGGGG34567890abcdef1234567890abcdef129F3c base morpho-cbbtc-usdc")
            .unwrap_err(),
        TelegramFormatError::InvalidAddress
    );

    // Unknown chain
    assert!(matches!(
        parse_bot_command(&format!("/watch {SAMPLE_ADDR} arbitrum morpho-cbbtc-usdc")),
        Err(TelegramFormatError::UnknownChain(_))
    ));

    // Unknown market slug
    assert!(matches!(
        parse_bot_command(&format!("/watch {SAMPLE_ADDR} base morpho-doge-usdc")),
        Err(TelegramFormatError::UnknownMarket(_))
    ));

    // Chain/market mismatch
    assert!(matches!(
        parse_bot_command(&format!("/watch {SAMPLE_ADDR} ink morpho-cbbtc-usdc")),
        Err(TelegramFormatError::ChainMarketMismatch { .. })
    ));

    // Out-of-range or malformed thresholds
    assert!(matches!(
        parse_bot_command(&format!("/watch {SAMPLE_ADDR} base morpho-cbbtc-usdc hf<0.95")),
        Err(TelegramFormatError::ThresholdOutOfRange(_))
    ));
    assert!(matches!(
        parse_bot_command(&format!("/watch {SAMPLE_ADDR} base morpho-cbbtc-usdc hf<9.99")),
        Err(TelegramFormatError::ThresholdOutOfRange(_))
    ));
    assert!(matches!(
        parse_bot_command(&format!(
            "/watch {SAMPLE_ADDR} base morpho-cbbtc-usdc below1.15"
        )),
        Err(TelegramFormatError::InvalidThreshold(_))
    ));
}

#[test]
fn test_privacy_kpi_tracker_stores_only_hashed_ids_never_raw_wallet() {
    let mut kpis = PrivacyKpiTracker::new();
    let h1 = kpis.register_watch(SAMPLE_ADDR).unwrap();
    let h2 = kpis.register_watch(SAMPLE_ADDR_LOWER).unwrap();
    assert_eq!(h1, h2);
    assert_eq!(h1, hash_wallet_id(SAMPLE_ADDR).unwrap());
    assert!(h1.starts_with("keccak256:"));
    assert_eq!(kpis.watched_count(), 1);

    kpis.record_alert_sent();
    kpis.record_alert_sent();
    kpis.record_false_alert_blocked();

    let snap = kpis.snapshot();
    assert_eq!(snap.watched_count, 1);
    assert_eq!(snap.alerts_sent, 2);
    assert_eq!(snap.false_alerts_blocked, 1);

    let json = serde_json::to_string(&snap).unwrap();
    let lower_json = json.to_lowercase();
    assert!(!lower_json.contains("ab1234567890"));
    assert!(!lower_json.contains("abcdef129f3c"));
    assert!(!lower_json.contains(&SAMPLE_ADDR_LOWER[2..]));

    assert!(kpis.unregister_watch(SAMPLE_ADDR).unwrap());
    assert_eq!(kpis.watched_count(), 0);
}
