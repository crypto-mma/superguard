use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// 4-state Telegram alert severity tier.
///
/// Note: `Urgent` is a technical enum identifier matching the Fable 5.2 spec
/// and `utm_medium=urgent`; user-facing alert messages never display this word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AlertTier {
    Safe,
    Watch,
    Urgent,
    Critical,
}

impl AlertTier {
    pub const fn utm_medium(self) -> Option<&'static str> {
        match self {
            Self::Safe => None,
            Self::Watch => Some("watch"),
            Self::Urgent => Some("urgent"),
            Self::Critical => Some("critical"),
        }
    }
}

/// Canonical Fable 5.2 market threshold profile for Telegram HF alerts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlertProfile {
    /// kBTC/USDC (LT 0.87), cbBTC/USDC & WETH/USDC (LLTV 0.86).
    Standard,
    /// weETH/WETH (LT 0.95) and cbBTC/WETH (LLTV 0.915).
    EModeHighLltv,
}

/// Enter and recovery thresholds plus rapid-drop and polling boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AlertThresholds {
    pub watch_enter: f64,
    pub watch_recover: f64,
    pub urgent_enter: f64,
    pub urgent_recover: f64,
    pub critical_enter: f64,
    pub critical_recover: f64,
    pub rapid_drop_delta: f64,
    pub near_watch_hf: f64,
}

impl AlertThresholds {
    pub const STANDARD: Self = Self {
        watch_enter: 1.25,
        watch_recover: 1.32,
        urgent_enter: 1.15,
        urgent_recover: 1.22,
        critical_enter: 1.07,
        critical_recover: 1.13,
        rapid_drop_delta: 0.03,
        near_watch_hf: 1.50,
    };

    pub const E_MODE_HIGH_LLTV: Self = Self {
        watch_enter: 1.10,
        watch_recover: 1.15,
        urgent_enter: 1.05,
        urgent_recover: 1.09,
        critical_enter: 1.02,
        critical_recover: 1.05,
        rapid_drop_delta: 0.015,
        near_watch_hf: 1.20,
    };

    pub const fn for_profile(profile: AlertProfile) -> Self {
        match profile {
            AlertProfile::Standard => Self::STANDARD,
            AlertProfile::EModeHighLltv => Self::E_MODE_HIGH_LLTV,
        }
    }

    /// Derive thresholds honoring an optional user-specified `/watch ... hf<threshold>` level
    /// while preserving hysteresis deadbands and monotonic tier ordering.
    pub fn with_custom_watch_threshold(self, custom_watch_hf: f64) -> Self {
        if !custom_watch_hf.is_finite() || !(1.01..=5.00).contains(&custom_watch_hf) {
            return self;
        }
        let watch_band = (self.watch_recover - self.watch_enter).max(0.03);
        let watch_enter = custom_watch_hf;
        let watch_recover = watch_enter + watch_band;
        let urgent_enter = self.urgent_enter.min(watch_enter);
        let urgent_recover = self.urgent_recover.min(watch_recover);
        let critical_enter = self.critical_enter.min(urgent_enter);
        let critical_recover = self.critical_recover.min(urgent_recover);
        let near_margin = (self.near_watch_hf - self.watch_enter).max(0.10);
        let near_watch_hf = if watch_enter > self.watch_enter {
            self.near_watch_hf.max(watch_enter + near_margin)
        } else {
            self.near_watch_hf
        };
        Self {
            watch_enter,
            watch_recover,
            urgent_enter,
            urgent_recover,
            critical_enter,
            critical_recover,
            rapid_drop_delta: self.rapid_drop_delta,
            near_watch_hf,
        }
    }

    pub const fn enter_threshold(self, tier: AlertTier) -> f64 {
        match tier {
            AlertTier::Safe => f64::INFINITY,
            AlertTier::Watch => self.watch_enter,
            AlertTier::Urgent => self.urgent_enter,
            AlertTier::Critical => self.critical_enter,
        }
    }

    pub const fn recover_threshold(self, tier: AlertTier) -> f64 {
        match tier {
            AlertTier::Safe => 0.0,
            AlertTier::Watch => self.watch_recover,
            AlertTier::Urgent => self.urgent_recover,
            AlertTier::Critical => self.critical_recover,
        }
    }

    pub fn classify_raw_tier(self, hf: f64) -> AlertTier {
        if hf < self.critical_enter {
            AlertTier::Critical
        } else if hf < self.urgent_enter {
            AlertTier::Urgent
        } else if hf < self.watch_enter {
            AlertTier::Watch
        } else {
            AlertTier::Safe
        }
    }
}

/// Configuration for the 4-state hysteresis, anti-spam, and fail-closed engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramAlertConfig {
    pub watch_debounce_polls: u32,
    pub urgent_debounce_polls: u32,
    pub critical_debounce_polls: u32,
    pub recovery_debounce_polls: u32,
    pub watch_cooldown_sec: u64,
    pub urgent_cooldown_sec: u64,
    pub critical_cooldown_sec: u64,
    pub daily_cap_watch_urgent: usize,
    pub daily_cap_window_sec: u64,
    pub max_block_age_sec: u64,
    pub max_oracle_jump_ratio: f64,
    pub oracle_jump_window_sec: u64,
    pub cross_check_tolerance_ratio: f64,
    pub max_reasonable_hf: f64,
}

impl Default for TelegramAlertConfig {
    fn default() -> Self {
        Self {
            watch_debounce_polls: 2,
            urgent_debounce_polls: 2,
            critical_debounce_polls: 1,
            recovery_debounce_polls: 2,
            watch_cooldown_sec: 21_600,
            urgent_cooldown_sec: 3_600,
            critical_cooldown_sec: 900,
            daily_cap_watch_urgent: 12,
            daily_cap_window_sec: 86_400,
            max_block_age_sec: 120,
            max_oracle_jump_ratio: 0.35,
            oracle_jump_window_sec: 15,
            cross_check_tolerance_ratio: 0.05,
            max_reasonable_hf: 1e12,
        }
    }
}

impl TelegramAlertConfig {
    pub const fn debounce_polls(&self, tier: AlertTier) -> u32 {
        match tier {
            AlertTier::Safe => 0,
            AlertTier::Watch => self.watch_debounce_polls,
            AlertTier::Urgent => self.urgent_debounce_polls,
            AlertTier::Critical => self.critical_debounce_polls,
        }
    }

    pub const fn cooldown_sec(&self, tier: AlertTier) -> u64 {
        match tier {
            AlertTier::Safe => 0,
            AlertTier::Watch => self.watch_cooldown_sec,
            AlertTier::Urgent => self.urgent_cooldown_sec,
            AlertTier::Critical => self.critical_cooldown_sec,
        }
    }
}

/// Adaptive polling interval in seconds based on HF and explicit thresholds.
///
/// Honors custom thresholds higher than the default `watch_enter` so approaching a custom
/// threshold transitions into the `60s` cadence rather than staying at `300s`.
pub fn recommended_poll_interval_sec_for_thresholds(hf: f64, thresholds: AlertThresholds) -> u64 {
    if hf.is_nan() || hf <= 0.0 {
        return 300;
    }
    if hf >= thresholds.near_watch_hf {
        300
    } else if hf >= thresholds.urgent_enter {
        60
    } else {
        15
    }
}

/// Adaptive polling interval in seconds based on HF, market profile, and optional custom threshold.
pub fn recommended_poll_interval_sec_with_custom(
    hf: f64,
    profile: AlertProfile,
    custom_threshold_hf: Option<f64>,
) -> u64 {
    let base = AlertThresholds::for_profile(profile);
    let thresholds = match custom_threshold_hf {
        Some(custom) => base.with_custom_watch_threshold(custom),
        None => base,
    };
    recommended_poll_interval_sec_for_thresholds(hf, thresholds)
}

/// Adaptive polling interval in seconds based on HF and market profile.
///
/// - Safe (`>= 1.50` Standard / `>= 1.20` E-Mode): `300s`
/// - Watch or near-Watch (`< 1.50` Standard / `< 1.20` E-Mode): `60s`
/// - Urgent / Critical (`< 1.15` Standard / `< 1.05` E-Mode): `15s`
pub fn recommended_poll_interval_sec(hf: f64, profile: AlertProfile) -> u64 {
    recommended_poll_interval_sec_for_thresholds(hf, AlertThresholds::for_profile(profile))
}

/// Single read-only on-chain poll sample fed into the alert engine.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AlertPollSample {
    pub hf: f64,
    pub collateral_usd: f64,
    pub debt_usd: f64,
    pub oracle_price: f64,
    pub block_number: u64,
    pub block_timestamp: u64,
    pub now_ts: u64,
    /// Optional secondary public RPC oracle price used when primary jumps >35% in <=15s.
    pub secondary_oracle_price: Option<f64>,
}

/// Reason a sample was rejected by Fail-Closed metric guard #1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvalidMetricReason {
    ZeroOrInvalidDebt,
    ZeroOrInvalidCollateral,
    ZeroOrInvalidOraclePrice,
    InvalidOrSentinelHf,
}

/// Reason a sample was rejected by Fail-Closed freshness/reorg guard #2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StaleOrReorgReason {
    BlockRegressed {
        block_number: u64,
        last_block_number: u64,
    },
    BlockStale {
        block_age_sec: u64,
        max_block_age_sec: u64,
    },
}

/// Why an alert emission was authorized.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AlertTriggerReason {
    InitialEntry,
    Escalation { from: AlertTier },
    CooldownElapsed,
    RapidDrop { prev_hf: f64, current_hf: f64 },
}

/// Result of evaluating a single poll or RPC failure against a watched position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AlertDecision {
    SendAlert {
        tier: AlertTier,
        trigger: AlertTriggerReason,
        threshold_hf: f64,
        current_hf: f64,
        next_poll_sec: u64,
    },
    SendRecovery {
        from_tier: AlertTier,
        reset_level: f64,
        current_hf: f64,
        next_poll_sec: u64,
    },
    SilentRecoveryReset {
        current_hf: f64,
        next_poll_sec: u64,
    },
    SilentStepDown {
        from_tier: AlertTier,
        to_tier: AlertTier,
        current_hf: f64,
        next_poll_sec: u64,
    },
    NoAlertSafe {
        next_poll_sec: u64,
    },
    PendingDebounce {
        target_tier: AlertTier,
        streak: u32,
        required: u32,
        next_poll_sec: u64,
    },
    PendingRecovery {
        active_tier: AlertTier,
        streak: u32,
        required: u32,
        next_poll_sec: u64,
    },
    HoldHysteresisBand {
        active_tier: AlertTier,
        next_poll_sec: u64,
    },
    SuppressedCooldown {
        tier: AlertTier,
        remaining_sec: u64,
        next_poll_sec: u64,
    },
    SuppressedDailyCap {
        tier: AlertTier,
        sent_in_24h: usize,
        max_per_24h: usize,
        next_poll_sec: u64,
    },
    BlockedInvalidMetrics {
        reason: InvalidMetricReason,
    },
    BlockedStaleOrReorg {
        reason: StaleOrReorgReason,
    },
    NeedsCrossCheck {
        prev_price: f64,
        primary_price: f64,
        pct_change: f64,
        elapsed_sec: u64,
    },
    RpcFailureHeld {
        consecutive_failures: u32,
    },
}

impl AlertDecision {
    pub const fn is_alert_sent(&self) -> bool {
        matches!(self, Self::SendAlert { .. } | Self::SendRecovery { .. })
    }

    pub const fn is_blocked_false_alert(&self) -> bool {
        matches!(
            self,
            Self::BlockedInvalidMetrics { .. }
                | Self::BlockedStaleOrReorg { .. }
                | Self::NeedsCrossCheck { .. }
                | Self::RpcFailureHeld { .. }
        )
    }
}

/// Per-position state machine for 4-state hysteresis, anti-spam, and fail-closed guards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionAlertState {
    pub profile: AlertProfile,
    pub active_tier: AlertTier,
    pub highest_alerted_tier: Option<AlertTier>,
    pub pending_tier: Option<AlertTier>,
    pub pending_streak: u32,
    pub recovery_streak: u32,
    pub step_down_streak: u32,
    pub last_alert_ts: Option<u64>,
    pub last_alert_hf: Option<f64>,
    pub daily_watch_urgent_ts: VecDeque<u64>,
    pub last_block_number: Option<u64>,
    pub last_oracle_sample: Option<(f64, u64)>,
    pub consecutive_rpc_failures: u32,
}

impl PositionAlertState {
    pub fn new(profile: AlertProfile) -> Self {
        Self {
            profile,
            active_tier: AlertTier::Safe,
            highest_alerted_tier: None,
            pending_tier: None,
            pending_streak: 0,
            recovery_streak: 0,
            step_down_streak: 0,
            last_alert_ts: None,
            last_alert_hf: None,
            daily_watch_urgent_ts: VecDeque::new(),
            last_block_number: None,
            last_oracle_sample: None,
            consecutive_rpc_failures: 0,
        }
    }

    /// Record an RPC transport or decoding failure.
    ///
    /// Fail-Closed Guard #4: emits zero alerts and NEVER resets existing
    /// hysteresis, cooldown, debounce, or daily-cap state.
    pub fn record_rpc_failure(&mut self) -> AlertDecision {
        self.consecutive_rpc_failures = self.consecutive_rpc_failures.saturating_add(1);
        AlertDecision::RpcFailureHeld {
            consecutive_failures: self.consecutive_rpc_failures,
        }
    }

    /// Evaluate a read-only poll sample through all 4 Fail-Closed guards and
    /// the 4-state hysteresis + anti-spam engine.
    pub fn evaluate_poll(
        &mut self,
        sample: &AlertPollSample,
        config: &TelegramAlertConfig,
    ) -> AlertDecision {
        let thresholds = AlertThresholds::for_profile(self.profile);
        self.evaluate_poll_with_thresholds(sample, config, thresholds)
    }

    /// Evaluate a read-only poll sample with explicit thresholds (for custom `/watch` levels).
    pub fn evaluate_poll_with_thresholds(
        &mut self,
        sample: &AlertPollSample,
        config: &TelegramAlertConfig,
        thresholds: AlertThresholds,
    ) -> AlertDecision {
        // Fail-Closed Guard #1: zero/NaN/infinite/sentinel metrics.
        if !sample.debt_usd.is_finite() || sample.debt_usd <= 0.0 {
            return AlertDecision::BlockedInvalidMetrics {
                reason: InvalidMetricReason::ZeroOrInvalidDebt,
            };
        }
        if !sample.collateral_usd.is_finite() || sample.collateral_usd <= 0.0 {
            return AlertDecision::BlockedInvalidMetrics {
                reason: InvalidMetricReason::ZeroOrInvalidCollateral,
            };
        }
        if !sample.oracle_price.is_finite() || sample.oracle_price <= 0.0 {
            return AlertDecision::BlockedInvalidMetrics {
                reason: InvalidMetricReason::ZeroOrInvalidOraclePrice,
            };
        }
        if !sample.hf.is_finite() || sample.hf <= 0.0 || sample.hf > config.max_reasonable_hf {
            return AlertDecision::BlockedInvalidMetrics {
                reason: InvalidMetricReason::InvalidOrSentinelHf,
            };
        }

        // Fail-Closed Guard #2: block regression (reorg) or stale block (> 120s).
        if let Some(last_block) = self.last_block_number {
            if sample.block_number < last_block {
                return AlertDecision::BlockedStaleOrReorg {
                    reason: StaleOrReorgReason::BlockRegressed {
                        block_number: sample.block_number,
                        last_block_number: last_block,
                    },
                };
            }
        }
        let block_age_sec = sample.now_ts.saturating_sub(sample.block_timestamp);
        if block_age_sec > config.max_block_age_sec {
            return AlertDecision::BlockedStaleOrReorg {
                reason: StaleOrReorgReason::BlockStale {
                    block_age_sec,
                    max_block_age_sec: config.max_block_age_sec,
                },
            };
        }

        // Fail-Closed Guard #3: >35% oracle price jump within <=15s requires secondary RPC agreement.
        if let Some((prev_price, prev_ts)) = self.last_oracle_sample {
            let elapsed_sec = sample.now_ts.saturating_sub(prev_ts);
            if elapsed_sec <= config.oracle_jump_window_sec && prev_price > 0.0 {
                let pct_change = (sample.oracle_price - prev_price).abs() / prev_price;
                if pct_change > config.max_oracle_jump_ratio {
                    let cross_check_agrees = sample.secondary_oracle_price.is_some_and(|sec| {
                        sec.is_finite()
                            && sec > 0.0
                            && (sample.oracle_price - sec).abs() / sec
                                <= config.cross_check_tolerance_ratio
                    });
                    if !cross_check_agrees {
                        return AlertDecision::NeedsCrossCheck {
                            prev_price,
                            primary_price: sample.oracle_price,
                            pct_change,
                            elapsed_sec,
                        };
                    }
                }
            }
        }

        // Sample passed all Fail-Closed guards: advance chain freshness markers.
        self.consecutive_rpc_failures = 0;
        self.last_block_number = Some(sample.block_number);
        self.last_oracle_sample = Some((sample.oracle_price, sample.now_ts));
        self.prune_daily_window(sample.now_ts, config.daily_cap_window_sec);

        let raw_tier = thresholds.classify_raw_tier(sample.hf);
        let next_poll_sec = recommended_poll_interval_sec_for_thresholds(sample.hf, thresholds);

        // Case A: Currently Safe (no active alert).
        if self.active_tier == AlertTier::Safe {
            self.recovery_streak = 0;
            self.step_down_streak = 0;
            if raw_tier == AlertTier::Safe {
                self.pending_tier = None;
                self.pending_streak = 0;
                return AlertDecision::NoAlertSafe { next_poll_sec };
            }
            return self.try_enter_or_escalate(
                raw_tier,
                AlertTriggerReason::InitialEntry,
                sample.hf,
                sample.now_ts,
                thresholds,
                config,
                next_poll_sec,
            );
        }

        // Case B: Escalation to a strictly higher tier (Watch -> Urgent -> Critical).
        // Escalation bypasses cooldown, still respects debounce and daily cap (Critical exempt).
        if raw_tier > self.active_tier {
            self.recovery_streak = 0;
            self.step_down_streak = 0;
            let from = self.active_tier;
            return self.try_enter_or_escalate(
                raw_tier,
                AlertTriggerReason::Escalation { from },
                sample.hf,
                sample.now_ts,
                thresholds,
                config,
                next_poll_sec,
            );
        }

        // Not escalating: clear any pending escalation streak.
        self.pending_tier = None;
        self.pending_streak = 0;

        // Case C1: Full recovery to Safe ONLY when HF >= watch_recover (1.32 Std / 1.15 E-Mode)
        // is sustained for 2 consecutive polls. Emits SendRecovery once only if Urgent or Critical
        // was alerted since last Safe; Watch-only resets silently with 0 alert.
        if sample.hf >= thresholds.watch_recover {
            self.step_down_streak = 0;
            self.recovery_streak = self.recovery_streak.saturating_add(1);
            if self.recovery_streak >= config.recovery_debounce_polls {
                let peak_tier = self.highest_alerted_tier.unwrap_or(self.active_tier);
                let should_emit_recovery =
                    matches!(peak_tier, AlertTier::Urgent | AlertTier::Critical);
                self.reset_active_state();
                if should_emit_recovery {
                    return AlertDecision::SendRecovery {
                        from_tier: peak_tier,
                        reset_level: thresholds.watch_recover,
                        current_hf: sample.hf,
                        next_poll_sec,
                    };
                }
                return AlertDecision::SilentRecoveryReset {
                    current_hf: sample.hf,
                    next_poll_sec,
                };
            }
            return AlertDecision::PendingRecovery {
                active_tier: self.active_tier,
                streak: self.recovery_streak,
                required: config.recovery_debounce_polls,
                next_poll_sec,
            };
        }

        // Below watch_recover: clear full-recovery streak.
        self.recovery_streak = 0;

        // Case C2: Intermediate recovery step-down (Critical -> Urgent/Watch, Urgent -> Watch)
        // while still below watch_recover. Silently steps down after 2 consecutive polls with
        // NO Safe reset, NO SendRecovery, and preserving highest_alerted_tier + cooldown state.
        let active_recover = thresholds.recover_threshold(self.active_tier);
        if matches!(self.active_tier, AlertTier::Critical | AlertTier::Urgent)
            && sample.hf >= active_recover
        {
            self.step_down_streak = self.step_down_streak.saturating_add(1);
            if self.step_down_streak >= config.recovery_debounce_polls {
                let from_tier = self.active_tier;
                let to_tier = match from_tier {
                    AlertTier::Critical => {
                        if sample.hf >= thresholds.urgent_recover {
                            AlertTier::Watch
                        } else {
                            AlertTier::Urgent
                        }
                    }
                    AlertTier::Urgent => AlertTier::Watch,
                    _ => self.active_tier,
                };
                self.active_tier = to_tier;
                self.step_down_streak = 0;
                return AlertDecision::SilentStepDown {
                    from_tier,
                    to_tier,
                    current_hf: sample.hf,
                    next_poll_sec,
                };
            }
            return AlertDecision::HoldHysteresisBand {
                active_tier: self.active_tier,
                next_poll_sec,
            };
        }

        // Below intermediate recovery level: clear step-down streak.
        self.step_down_streak = 0;

        // Case D: Still within active tier entry condition -> check rapid drop or same-tier cooldown.
        let active_enter = thresholds.enter_threshold(self.active_tier);
        if sample.hf < active_enter {
            let rapid_drop = self.last_alert_hf.and_then(|prev_hf| {
                if prev_hf - sample.hf + 1e-12 >= thresholds.rapid_drop_delta {
                    Some(prev_hf)
                } else {
                    None
                }
            });

            if let Some(prev_hf) = rapid_drop {
                return self.emit_if_under_daily_cap(
                    self.active_tier,
                    AlertTriggerReason::RapidDrop {
                        prev_hf,
                        current_hf: sample.hf,
                    },
                    sample.hf,
                    sample.now_ts,
                    thresholds,
                    config,
                    next_poll_sec,
                );
            }

            let cooldown = config.cooldown_sec(self.active_tier);
            let elapsed = self
                .last_alert_ts
                .map_or(cooldown, |last_ts| sample.now_ts.saturating_sub(last_ts));
            if elapsed >= cooldown {
                return self.emit_if_under_daily_cap(
                    self.active_tier,
                    AlertTriggerReason::CooldownElapsed,
                    sample.hf,
                    sample.now_ts,
                    thresholds,
                    config,
                    next_poll_sec,
                );
            }

            return AlertDecision::SuppressedCooldown {
                tier: self.active_tier,
                remaining_sec: cooldown.saturating_sub(elapsed),
                next_poll_sec,
            };
        }

        // Case E: Between enter threshold and recovery threshold (hysteresis deadband).
        AlertDecision::HoldHysteresisBand {
            active_tier: self.active_tier,
            next_poll_sec,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn try_enter_or_escalate(
        &mut self,
        target_tier: AlertTier,
        trigger: AlertTriggerReason,
        current_hf: f64,
        now_ts: u64,
        thresholds: AlertThresholds,
        config: &TelegramAlertConfig,
        next_poll_sec: u64,
    ) -> AlertDecision {
        let required = config.debounce_polls(target_tier);
        if self.pending_tier == Some(target_tier) {
            self.pending_streak = self.pending_streak.saturating_add(1);
        } else {
            self.pending_tier = Some(target_tier);
            self.pending_streak = 1;
        }

        if self.pending_streak < required {
            return AlertDecision::PendingDebounce {
                target_tier,
                streak: self.pending_streak,
                required,
                next_poll_sec,
            };
        }

        self.emit_if_under_daily_cap(
            target_tier,
            trigger,
            current_hf,
            now_ts,
            thresholds,
            config,
            next_poll_sec,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_if_under_daily_cap(
        &mut self,
        tier: AlertTier,
        trigger: AlertTriggerReason,
        current_hf: f64,
        now_ts: u64,
        thresholds: AlertThresholds,
        config: &TelegramAlertConfig,
        next_poll_sec: u64,
    ) -> AlertDecision {
        // Daily cap applies to Watch + Urgent combined (max 12 per rolling 24h);
        // Critical is exempt.
        if matches!(tier, AlertTier::Watch | AlertTier::Urgent)
            && self.daily_watch_urgent_ts.len() >= config.daily_cap_watch_urgent
        {
            return AlertDecision::SuppressedDailyCap {
                tier,
                sent_in_24h: self.daily_watch_urgent_ts.len(),
                max_per_24h: config.daily_cap_watch_urgent,
                next_poll_sec,
            };
        }

        if matches!(tier, AlertTier::Watch | AlertTier::Urgent) {
            self.daily_watch_urgent_ts.push_back(now_ts);
        }
        self.active_tier = tier;
        self.highest_alerted_tier = Some(match self.highest_alerted_tier {
            Some(prev) if prev > tier => prev,
            _ => tier,
        });
        self.pending_tier = None;
        self.pending_streak = 0;
        self.recovery_streak = 0;
        self.step_down_streak = 0;
        self.last_alert_ts = Some(now_ts);
        self.last_alert_hf = Some(current_hf);

        AlertDecision::SendAlert {
            tier,
            trigger,
            threshold_hf: thresholds.enter_threshold(tier),
            current_hf,
            next_poll_sec,
        }
    }

    fn prune_daily_window(&mut self, now_ts: u64, window_sec: u64) {
        while let Some(&oldest) = self.daily_watch_urgent_ts.front() {
            if now_ts.saturating_sub(oldest) >= window_sec {
                self.daily_watch_urgent_ts.pop_front();
            } else {
                break;
            }
        }
    }

    fn reset_active_state(&mut self) {
        self.active_tier = AlertTier::Safe;
        self.highest_alerted_tier = None;
        self.pending_tier = None;
        self.pending_streak = 0;
        self.recovery_streak = 0;
        self.step_down_streak = 0;
        self.last_alert_ts = None;
        self.last_alert_hf = None;
    }

    /// Cleanly reset active alert tiers/streaks when a previously active position is fully repaid,
    /// preserving block freshness and oracle baseline markers.
    pub fn reset_for_zero_debt(&mut self, block_number: u64, oracle_price: f64, now_ts: u64) {
        self.reset_active_state();
        self.consecutive_rpc_failures = 0;
        self.last_block_number = Some(block_number);
        if oracle_price.is_finite() && oracle_price > 0.0 {
            self.last_oracle_sample = Some((oracle_price, now_ts));
        }
    }

    pub fn watch_urgent_sent_in_window(&self, now_ts: u64, window_sec: u64) -> usize {
        self.daily_watch_urgent_ts
            .iter()
            .filter(|&&ts| now_ts.saturating_sub(ts) < window_sec)
            .count()
    }
}

/// Reusable 4-state hysteresis + 4 Fail-Closed guard evaluation engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramAlertEngine {
    config: TelegramAlertConfig,
}

impl Default for TelegramAlertEngine {
    fn default() -> Self {
        Self::new(TelegramAlertConfig::default())
    }
}

impl TelegramAlertEngine {
    pub fn new(config: TelegramAlertConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &TelegramAlertConfig {
        &self.config
    }

    /// Evaluate a poll sample using the position's profile thresholds and optional custom threshold.
    pub fn evaluate(
        &self,
        state: &mut PositionAlertState,
        sample: &AlertPollSample,
        custom_threshold_hf: Option<f64>,
    ) -> AlertDecision {
        let base = AlertThresholds::for_profile(state.profile);
        let thresholds = match custom_threshold_hf {
            Some(custom) => base.with_custom_watch_threshold(custom),
            None => base,
        };
        state.evaluate_poll_with_thresholds(sample, &self.config, thresholds)
    }

    /// Record an RPC failure (Fail-Closed Guard #4: preserves state, emits zero alerts).
    pub fn record_rpc_failure(&self, state: &mut PositionAlertState) -> AlertDecision {
        state.record_rpc_failure()
    }
}
