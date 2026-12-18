/// Fable 5.2 liquidation barrier math and defense capital formulas.
///
/// Mirrors Stage 0 (`src/lib/math.ts`) so keeper trigger calculations match
/// the public calculator bit-for-bit within floating-point precision.
pub const BGK_CONSTANT: f64 = 0.5826;
pub const TAIL_MULTIPLIER: f64 = 1.12;
pub const DAYS_PER_YEAR: f64 = 365.0;

/// Complementary error function approximation for x >= 0
/// (Abramowitz & Stegun 7.1.26, max error 1.5e-7).
fn erfc_positive(abs_x: f64) -> f64 {
    let a1 = 0.254_829_592;
    let a2 = -0.284_496_736;
    let a3 = 1.421_413_741;
    let a4 = -1.453_152_027;
    let a5 = 1.061_405_429;
    let p = 0.327_591_1;

    let t = 1.0 / (1.0 + p * abs_x);
    let poly = ((((a5 * t + a4) * t + a3) * t + a2) * t + a1) * t;
    poly * (-abs_x * abs_x).exp()
}

/// Standard normal cumulative distribution function Phi(x).
pub fn normal_cdf(x: f64) -> f64 {
    if x == 0.0 {
        return 0.5;
    }
    let tail = 0.5 * erfc_positive(x.abs() / std::f64::consts::SQRT_2);
    if x < 0.0 {
        tail
    } else {
        1.0 - tail
    }
}

/// Health Factor: `HF = (Collateral * LT) / Debt`.
/// Returns `f64::INFINITY` when `debt_usd <= 0.0`.
pub fn health_factor(collateral_usd: f64, debt_usd: f64, lt: f64) -> f64 {
    if !debt_usd.is_finite() || debt_usd <= 0.0 {
        return f64::INFINITY;
    }
    let c = if collateral_usd.is_finite() {
        collateral_usd.max(0.0)
    } else {
        0.0
    };
    (c * lt) / debt_usd
}

/// Drop buffer `d_liq = max(0, 1 - 1 / HF)`.
pub fn drop_buffer(hf: f64) -> f64 {
    if !hf.is_finite() {
        return 1.0;
    }
    if hf <= 1.0 {
        return 0.0;
    }
    (1.0 - 1.0 / hf).max(0.0)
}

/// Fable 5.2 liquidation barrier hitting probability over `horizon_days` calendar days.
pub fn liquidation_prob(hf: f64, sigma_ann: f64, horizon_days: f64) -> f64 {
    if !hf.is_finite() {
        return 0.0;
    }
    if hf <= 1.0 {
        return 1.0;
    }
    if !sigma_ann.is_finite() || sigma_ann <= 0.0 || horizon_days <= 0.0 {
        return 0.0;
    }
    let d_liq = drop_buffer(hf);
    let b = -(1.0 - d_liq).ln();
    let sigma_daily = sigma_ann / DAYS_PER_YEAR.sqrt();
    let b_eff = (b - BGK_CONSTANT * sigma_daily).max(0.0);
    if b_eff <= 0.0 {
        return 1.0;
    }
    let denom = sigma_ann * (horizon_days / DAYS_PER_YEAR).sqrt() * TAIL_MULTIPLIER;
    if denom <= 0.0 {
        return 0.0;
    }
    (2.0 * normal_cdf(-b_eff / denom)).clamp(0.0, 1.0)
}

/// Minimum debt repayment in USD to reach `target_hf`:
/// `delta_D = max(0, D - (C * LT) / HF_target)`.
pub fn min_repay_usd(collateral_usd: f64, debt_usd: f64, lt: f64, target_hf: f64) -> f64 {
    if !debt_usd.is_finite() || debt_usd <= 0.0 || target_hf <= 0.0 {
        return 0.0;
    }
    let c = collateral_usd.max(0.0);
    (debt_usd - (c * lt) / target_hf).max(0.0)
}

/// Minimum collateral supply in USD to reach `target_hf`:
/// `delta_C = max(0, (HF_target * D) / LT - C)`.
pub fn min_supply_usd(collateral_usd: f64, debt_usd: f64, lt: f64, target_hf: f64) -> f64 {
    if !debt_usd.is_finite() || debt_usd <= 0.0 || lt <= 0.0 || target_hf <= 0.0 {
        return 0.0;
    }
    let c = collateral_usd.max(0.0);
    ((target_hf * debt_usd) / lt - c).max(0.0)
}

/// Morpho Blue Liquidation Incentive Factor (LIF) above 1.0:
/// `LIF = min(0.15, 1 / (1 - 0.3 * (1 - LLTV)) - 1)`.
pub fn morpho_lif(lltv: f64) -> f64 {
    let raw = 1.0 / (1.0 - 0.3 * (1.0 - lltv)) - 1.0;
    raw.clamp(0.0, 0.15)
}

/// Reference avoided liquidation penalty in USD: `debt_usd * penalty_rate`.
pub fn avoided_liquidation_penalty_usd(debt_usd: f64, penalty_rate: f64) -> f64 {
    if !debt_usd.is_finite() || debt_usd <= 0.0 || !penalty_rate.is_finite() || penalty_rate <= 0.0
    {
        return 0.0;
    }
    debt_usd * penalty_rate
}
