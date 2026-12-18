import { getDefaultTargetHf, type MarketConfig, type VolRegime } from './markets';

export type RiskTier = 'low' | 'moderate' | 'high' | 'critical';

export interface PositionInput {
  market: MarketConfig;
  collateralUsd: number;
  debtUsd: number;
  volRegime: VolRegime;
  targetHf?: number;
}

export interface PositionAnalysis {
  hf: number;
  isZeroDebt: boolean;
  isLiquidatable: boolean;
  dLiq: number;
  sigmaAnn: number;
  sigmaDaily: number;
  b: number;
  bEff: number;
  p5d: number;
  p20d: number;
  riskTier: RiskTier;
  riskTier5d: RiskTier;
  riskTier20d: RiskTier;
  targetHf: number;
  isAtOrAboveTarget: boolean;
  repayUsd: number;
  addCollateralUsd: number;
  lessCapPct: number;
  penaltyRefUsd: number;
}

const SQRT_365 = Math.sqrt(365);
const BGK_CONSTANT = 0.5826;
const TAIL_MULTIPLIER = 1.12;

/**
 * Error function approximation (Abramowitz & Stegun 7.1.26, max error 1.5e-7).
 */
export function erf(x: number): number {
  const sign = x < 0 ? -1 : 1;
  const absX = Math.abs(x);
  const a1 = 0.254829592;
  const a2 = -0.284496736;
  const a3 = 1.421413741;
  const a4 = -1.453152027;
  const a5 = 1.061405429;
  const p = 0.3275911;

  const t = 1 / (1 + p * absX);
  const poly = ((((a5 * t + a4) * t + a3) * t + a2) * t + a1) * t;
  const y = 1 - poly * Math.exp(-absX * absX);
  return sign * y;
}

/**
 * Standard normal cumulative distribution function Phi(x).
 */
export function normalCdf(x: number): number {
  return 0.5 * (1 + erf(x / Math.SQRT2));
}

/**
 * Fable 5.2 liquidation barrier hitting probability over T calendar days.
 */
export function computeLiquidationProb(
  bEff: number,
  sigmaAnn: number,
  horizonDays: number,
): number {
  if (bEff <= 0) return 1;
  if (sigmaAnn <= 0) return 0;
  const denom = sigmaAnn * Math.sqrt(horizonDays / 365) * TAIL_MULTIPLIER;
  if (denom <= 0) return 0;
  return Math.min(1, Math.max(0, 2 * normalCdf(-bEff / denom)));
}

export function classifyRiskTier(params: {
  hf: number;
  p5d: number;
  p20d: number;
  isEMode: boolean;
  isZeroDebt: boolean;
}): RiskTier {
  const { hf, p5d, p20d, isEMode, isZeroDebt } = params;
  if (isZeroDebt) return 'low';

  if (isEMode) {
    if (hf < 1.03) return 'critical';
    if (hf < 1.06) return 'high';
    if (hf < 1.1) return 'moderate';
    return 'low';
  }

  if (p5d >= 0.15 || hf < 1.15) return 'critical';
  if (p5d >= 0.05 || p20d >= 0.25 || hf < 1.35) return 'high';
  if (p20d >= 0.1 || hf < 1.6) return 'moderate';
  return 'low';
}

function classifyHorizonTier(params: {
  prob: number;
  horizon: 5 | 20;
  isEMode: boolean;
  overallTier: RiskTier;
  isLiquidatable: boolean;
  isZeroDebt: boolean;
}): RiskTier {
  const { prob, horizon, isEMode, overallTier, isLiquidatable, isZeroDebt } = params;
  if (isZeroDebt) return 'low';
  if (isLiquidatable) return 'critical';
  if (isEMode) return overallTier;

  if (horizon === 5) {
    if (prob >= 0.15) return 'critical';
    if (prob >= 0.05) return 'high';
    if (prob >= 0.02) return 'moderate';
    return 'low';
  }

  if (prob >= 0.5) return 'critical';
  if (prob >= 0.25) return 'high';
  if (prob >= 0.1) return 'moderate';
  return 'low';
}

/**
 * Full Fable 5.2 liquidation risk & defense comparison calculation.
 */
export function analyzePosition(input: PositionInput): PositionAnalysis {
  const { market, volRegime } = input;
  const collateralUsd = Number.isFinite(input.collateralUsd) ? Math.max(0, input.collateralUsd) : 0;
  const debtUsd = Number.isFinite(input.debtUsd) ? Math.max(0, input.debtUsd) : 0;
  const targetHf =
    input.targetHf !== undefined && market.targetHfOptions.includes(input.targetHf)
      ? input.targetHf
      : getDefaultTargetHf(market, volRegime);

  const sigmaAnn =
    market.autoRelativeVol !== undefined
      ? market.autoRelativeVol
      : volRegime === 'normal'
        ? market.normalVol
        : market.highVol;
  const sigmaDaily = sigmaAnn / SQRT_365;

  if (debtUsd <= 0) {
    return {
      hf: Number.POSITIVE_INFINITY,
      isZeroDebt: true,
      isLiquidatable: false,
      dLiq: 1,
      sigmaAnn,
      sigmaDaily,
      b: Number.POSITIVE_INFINITY,
      bEff: Number.POSITIVE_INFINITY,
      p5d: 0,
      p20d: 0,
      riskTier: 'low',
      riskTier5d: 'low',
      riskTier20d: 'low',
      targetHf,
      isAtOrAboveTarget: true,
      repayUsd: 0,
      addCollateralUsd: 0,
      lessCapPct: 0,
      penaltyRefUsd: 0,
    };
  }

  const hf = (collateralUsd * market.lt) / debtUsd;
  const isLiquidatable = hf <= 1.0;

  let dLiq = 0;
  let b = 0;
  let bEff = 0;
  let p5d = 1;
  let p20d = 1;

  if (!isLiquidatable) {
    dLiq = Math.max(0, 1 - 1 / hf);
    b = -Math.log(1 - dLiq);
    bEff = Math.max(0, b - BGK_CONSTANT * sigmaDaily);
    p5d = computeLiquidationProb(bEff, sigmaAnn, 5);
    p20d = computeLiquidationProb(bEff, sigmaAnn, 20);
  }

  const riskTier = classifyRiskTier({
    hf,
    p5d,
    p20d,
    isEMode: market.isEMode,
    isZeroDebt: false,
  });
  const riskTier5d = classifyHorizonTier({
    prob: p5d,
    horizon: 5,
    isEMode: market.isEMode,
    overallTier: riskTier,
    isLiquidatable,
    isZeroDebt: false,
  });
  const riskTier20d = classifyHorizonTier({
    prob: p20d,
    horizon: 20,
    isEMode: market.isEMode,
    overallTier: riskTier,
    isLiquidatable,
    isZeroDebt: false,
  });

  const isAtOrAboveTarget = hf >= targetHf;
  const repayUsd = Math.max(0, debtUsd - (collateralUsd * market.lt) / targetHf);
  const addCollateralUsd = Math.max(0, (targetHf * debtUsd) / market.lt - collateralUsd);
  const lessCapPct = addCollateralUsd > 0 ? (1 - repayUsd / addCollateralUsd) * 100 : 0;
  const penaltyRefUsd = debtUsd * market.penaltyRate;

  return {
    hf,
    isZeroDebt: false,
    isLiquidatable,
    dLiq,
    sigmaAnn,
    sigmaDaily,
    b,
    bEff,
    p5d,
    p20d,
    riskTier,
    riskTier5d,
    riskTier20d,
    targetHf,
    isAtOrAboveTarget,
    repayUsd,
    addCollateralUsd,
    lessCapPct,
    penaltyRefUsd,
  };
}

export function formatUsd(amount: number): string {
  const safe = Number.isFinite(amount) ? Math.max(0, Math.round(amount)) : 0;
  return '$' + safe.toLocaleString('en-US');
}

export function formatPct(fraction: number, decimals = 1): string {
  if (!Number.isFinite(fraction)) return '0.0%';
  const clamped = Math.max(0, Math.min(100, fraction * 100));
  if (clamped >= 99.95 && clamped < 100) return '100%';
  if (clamped === 100) return '100%';
  return `${clamped.toFixed(decimals)}%`;
}

export function formatHf(hf: number): string {
  if (!Number.isFinite(hf)) return 'Safe';
  if (hf > 99.99) return '>99.9';
  return hf.toFixed(2);
}

export function formatPenaltyRate(rate: number): string {
  const pct = rate * 100;
  if (Math.abs(pct - Math.round(pct)) < 0.05) {
    return `${Math.round(pct)}%`;
  }
  return `${pct.toFixed(2)}%`;
}
