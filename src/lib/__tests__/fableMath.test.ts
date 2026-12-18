import { describe, expect, it } from 'vitest';
import {
  DARK_TIER_THEME,
  LIGHT_TIER_THEME,
  buildRulerSegments,
  computeMarkerPct,
} from '../../components/riskStyles';
import { getCopy } from '../i18n';
import { MARKET_BY_ID, computeMorphoLif, getDefaultTargetHf } from '../markets';
import { analyzePosition, formatPenaltyRate, formatProbPct, normalCdf } from '../math';
import {
  DEFAULT_STATE,
  parseStateFromSearch,
  serializeStateToSearch,
  type AppState,
} from '../urlState';

describe('Fable 5.2 liquidation math & defense comparator', () => {
  it('uses Normal 50% volatility and target HF 1.45 as default for kBTC/USDC', () => {
    expect(DEFAULT_STATE.volRegime).toBe('normal');
    expect(DEFAULT_STATE.targetHf).toBe(1.45);
    expect(getDefaultTargetHf(MARKET_BY_ID['tydro-kbtc-usdc'], 'normal')).toBe(1.45);
    expect(getDefaultTargetHf(MARKET_BY_ID['tydro-kbtc-usdc'], 'high')).toBe(1.75);
    expect(getDefaultTargetHf(MARKET_BY_ID['tydro-weeth-weth'], 'high')).toBe(1.12);
    expect(getDefaultTargetHf(MARKET_BY_ID['morpho-cbbtc-weth'], 'high')).toBe(1.45);

    const result = analyzePosition({
      market: MARKET_BY_ID['tydro-kbtc-usdc'],
      collateralUsd: DEFAULT_STATE.collateralUsd,
      debtUsd: DEFAULT_STATE.debtUsd,
      volRegime: DEFAULT_STATE.volRegime,
    });

    expect(result.hf).toBeCloseTo(1.2083, 4);
    expect(result.sigmaAnn).toBe(0.5);
    expect(result.targetHf).toBe(1.45);
    expect(result.repayUsd).toBeCloseTo(1200, 1);
    expect(result.addCollateralUsd).toBeCloseTo(2000, 1);
    expect(result.lessCapPct).toBeCloseTo(40, 1);
    expect(result.penaltyRefUsd).toBeCloseTo(360, 2);
    expect(result.riskTier).toBe('high');
    expect(result.p5d).toBeCloseTo(0.00794, 4);
    expect(result.p20d).toBeCloseTo(0.1843, 3);
  });

  it('computes Ink Tydro kBTC/USDC High vol 80% position ($10k / $7.2k, LT 87%, target 1.75)', () => {
    const result = analyzePosition({
      market: MARKET_BY_ID['tydro-kbtc-usdc'],
      collateralUsd: 10000,
      debtUsd: 7200,
      volRegime: 'high',
      targetHf: 1.75,
    });

    expect(result.hf).toBeCloseTo(1.2083, 4);
    expect(result.dLiq).toBeCloseTo(1 - 1 / 1.2083333333, 5);
    expect(result.sigmaAnn).toBe(0.8);
    expect(result.repayUsd).toBeCloseTo(2228.57, 1);
    expect(result.addCollateralUsd).toBeCloseTo(4482.76, 1);
    expect(result.lessCapPct).toBeCloseTo(50.29, 1);
    expect(result.penaltyRefUsd).toBeCloseTo(360, 2);
    expect(result.riskTier).toBe('high');
    expect(result.p5d).toBeGreaterThan(0.05);
    expect(result.p5d).toBeLessThan(0.2);
    expect(result.p20d).toBeGreaterThan(0.25);
    expect(result.p20d).toBeLessThan(0.6);
  });

  it('supports target 1.45 on kBTC/USDC and matches 1 - LT/HF_target identity', () => {
    const result = analyzePosition({
      market: MARKET_BY_ID['tydro-kbtc-usdc'],
      collateralUsd: 10000,
      debtUsd: 7200,
      volRegime: 'normal',
      targetHf: 1.45,
    });

    expect(result.sigmaAnn).toBe(0.5);
    expect(result.repayUsd).toBeCloseTo(1200, 1);
    expect(result.addCollateralUsd).toBeCloseTo(2000, 1);
    expect(result.lessCapPct).toBeCloseTo((1 - 0.87 / 1.45) * 100, 3);
  });

  it('auto-applies 6% relative volatility and E-Mode risk tiers on weETH/WETH', () => {
    const market = MARKET_BY_ID['tydro-weeth-weth'];
    const low = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 8000,
      volRegime: 'high',
    });
    expect(low.sigmaAnn).toBe(0.06);
    expect(low.targetHf).toBe(1.12);
    expect(low.hf).toBeCloseTo(1.1875, 4);
    expect(low.riskTier).toBe('low');
    expect(low.repayUsd).toBe(0);
    expect(low.addCollateralUsd).toBe(0);

    const crit = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 9300,
      volRegime: 'normal',
    });
    expect(crit.sigmaAnn).toBe(0.06);
    expect(crit.hf).toBeCloseTo(1.0215, 4);
    expect(crit.riskTier).toBe('critical');
    expect(crit.penaltyRefUsd).toBeCloseTo(93, 2);

    const high = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 9100,
      volRegime: 'high',
    });
    expect(high.hf).toBeCloseTo(1.044, 3);
    expect(high.riskTier).toBe('high');

    const mod = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 8800,
      volRegime: 'high',
    });
    expect(mod.hf).toBeCloseTo(1.0795, 4);
    expect(mod.riskTier).toBe('moderate');
  });

  it('auto-applies 40% relative volatility and ~2.62% LIF on Base Morpho cbBTC/WETH', () => {
    const market = MARKET_BY_ID['morpho-cbbtc-weth'];
    expect(market.lt).toBe(0.915);
    expect(market.penaltyRate).toBeCloseTo(0.026167, 5);
    expect(computeMorphoLif(0.86)).toBeCloseTo(0.043841, 5);

    const result = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 7200,
      volRegime: 'normal',
    });
    expect(result.sigmaAnn).toBe(0.4);
    expect(result.targetHf).toBe(1.45);
    expect(result.hf).toBeCloseTo(1.2708, 4);
  });

  it('returns 0% drop buffer and 100% liquidation probability when HF <= 1.0', () => {
    const atOne = analyzePosition({
      market: MARKET_BY_ID['morpho-cbbtc-usdc'],
      collateralUsd: 10000,
      debtUsd: 8600,
      volRegime: 'high',
    });
    expect(atOne.hf).toBeCloseTo(1.0, 6);
    expect(atOne.isLiquidatable).toBe(true);
    expect(atOne.dLiq).toBe(0);
    expect(atOne.p5d).toBe(1);
    expect(atOne.p20d).toBe(1);
    expect(atOne.riskTier).toBe('critical');

    const belowOne = analyzePosition({
      market: MARKET_BY_ID['morpho-weth-usdc'],
      collateralUsd: 8000,
      debtUsd: 9000,
      volRegime: 'normal',
    });
    expect(belowOne.hf).toBeLessThan(1.0);
    expect(belowOne.dLiq).toBe(0);
    expect(belowOne.p5d).toBe(1);
    expect(belowOne.p20d).toBe(1);
    expect(belowOne.riskTier).toBe('critical');
  });

  it('returns 0/0 defense amounts when HF >= target and safe state when debt <= 0', () => {
    const safeHf = analyzePosition({
      market: MARKET_BY_ID['tydro-kbtc-usdc'],
      collateralUsd: 15000,
      debtUsd: 7200,
      volRegime: 'normal',
      targetHf: 1.75,
    });
    expect(safeHf.hf).toBeGreaterThanOrEqual(1.75);
    expect(safeHf.isAtOrAboveTarget).toBe(true);
    expect(safeHf.repayUsd).toBe(0);
    expect(safeHf.addCollateralUsd).toBe(0);
    expect(safeHf.lessCapPct).toBe(0);

    const zeroDebt = analyzePosition({
      market: MARKET_BY_ID['tydro-kbtc-usdc'],
      collateralUsd: 10000,
      debtUsd: 0,
      volRegime: 'high',
    });
    expect(zeroDebt.isZeroDebt).toBe(true);
    expect(zeroDebt.hf).toBe(Number.POSITIVE_INFINITY);
    expect(zeroDebt.p5d).toBe(0);
    expect(zeroDebt.p20d).toBe(0);
    expect(zeroDebt.riskTier).toBe('low');
    expect(zeroDebt.repayUsd).toBe(0);
    expect(zeroDebt.addCollateralUsd).toBe(0);
    expect(zeroDebt.penaltyRefUsd).toBe(0);
  });

  it('normalCdf matches standard normal reference points', () => {
    expect(normalCdf(0)).toBeCloseTo(0.5, 6);
    expect(normalCdf(-1.959964)).toBeCloseTo(0.025, 5);
    expect(normalCdf(1.959964)).toBeCloseTo(0.975, 5);
  });

  it('computes Base Morpho Blue cbBTC/USDC and classifies all 4 vol/stable risk tiers', () => {
    const market = MARKET_BY_ID['morpho-cbbtc-usdc'];
    const base = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 7200,
      volRegime: 'high',
      targetHf: 1.75,
    });
    expect(base.hf).toBeCloseTo(1.1944, 4);
    expect(base.penaltyRefUsd).toBeCloseTo(7200 * computeMorphoLif(0.86), 2);
    expect(base.lessCapPct).toBeCloseTo((1 - 0.86 / 1.75) * 100, 3);
    expect(base.riskTier).toBe('high');

    const crit = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 7800,
      volRegime: 'high',
    });
    expect(crit.riskTier).toBe('critical');

    const mod = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 5800,
      volRegime: 'normal',
    });
    expect(mod.hf).toBeCloseTo(1.4828, 3);
    expect(mod.riskTier).toBe('moderate');

    const low = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 4000,
      volRegime: 'normal',
    });
    expect(low.hf).toBeCloseTo(2.15, 2);
    expect(low.p20d).toBeLessThan(0.1);
    expect(low.riskTier).toBe('low');
  });

  it('builds proportional ruler segments summing to 100% and clamps marker', () => {
    for (const [target, isEMode] of [
      [1.75, false],
      [1.45, false],
      [1.12, true],
    ] as const) {
      const segs = buildRulerSegments(target, isEMode);
      const sum = segs.reduce((acc, s) => acc + s.widthPct, 0);
      expect(sum).toBeCloseTo(100, 5);
    }
    expect(computeMarkerPct(0.9, 1.75, false)).toBe(2);
    expect(computeMarkerPct(2.5, 1.75, false)).toBe(98);
    expect(computeMarkerPct(Number.POSITIVE_INFINITY, 1.75, true)).toBe(98);
  });
});

describe('URL query state sync', () => {
  it('round-trips full calculator state through search params', () => {
    const custom: AppState = {
      marketId: 'morpho-cbbtc-usdc',
      collateralUsd: 25000,
      debtUsd: 16500,
      volRegime: 'normal',
      targetHf: 1.45,
      lang: 'ko',
      ratio: '4:5',
    };

    const query = serializeStateToSearch(custom);
    const parsed = parseStateFromSearch(query);
    expect(parsed).toEqual(custom);
  });

  it('falls back safely on invalid or missing search params', () => {
    const parsed = parseStateFromSearch('?market=unknown&c=-50&d=abc&vol=extreme&target=9.9&lang=jp&ratio=1:1');
    expect(parsed).toEqual(DEFAULT_STATE);
  });

  it('clamps targetHf to market default when incompatible with selected market', () => {
    const parsed = parseStateFromSearch('?market=tydro-weeth-weth&target=1.75&c=10000&d=8500');
    expect(parsed.marketId).toBe('tydro-weeth-weth');
    expect(parsed.targetHf).toBe(1.12);
    expect(parsed.debtUsd).toBe(8500);
  });

  it('pairs vol=high with default targetHf 1.75 when target param is omitted', () => {
    const highParsed = parseStateFromSearch('?market=tydro-kbtc-usdc&vol=high');
    expect(highParsed.volRegime).toBe('high');
    expect(highParsed.targetHf).toBe(1.75);

    const normalParsed = parseStateFromSearch('?market=tydro-kbtc-usdc&vol=normal');
    expect(normalParsed.volRegime).toBe('normal');
    expect(normalParsed.targetHf).toBe(1.45);
  });
});

describe('Copy, i18n, and penalty formatting', () => {
  it('formats integer penalty rates cleanly and keeps 2 decimals for Morpho LIF', () => {
    expect(formatPenaltyRate(0.05)).toBe('5%');
    expect(formatPenaltyRate(0.01)).toBe('1%');
    expect(formatPenaltyRate(computeMorphoLif(0.86))).toBe('4.38%');
    expect(formatPenaltyRate(computeMorphoLif(0.915))).toBe('2.62%');
  });

  it('renders HF trap verdict for risky positions and adapts honestly for low/liquidated/zero-debt', () => {
    const en = getCopy('en');
    const ko = getCopy('ko');

    const enHigh = en.verdictParts({
      hfText: '1.21',
      p20dText: '18.4%',
      tier: 'high',
      isZeroDebt: false,
      isLiquidatable: false,
    });
    expect(`${enHigh.lead} ${enHigh.tierSuffix}`).toBe(
      'HF 1.21 looks safe, but 20-day liquidation risk is 18.4% (High)',
    );

    const koHigh = ko.verdictParts({
      hfText: '1.21',
      p20dText: '18.4%',
      tier: 'high',
      isZeroDebt: false,
      isLiquidatable: false,
    });
    expect(`${koHigh.lead} ${koHigh.tierSuffix}`).toBe(
      'HF 1.21, 안전해 보이지만 20일 청산 위험 18.4% (높음)',
    );

    const enLow = en.verdictParts({
      hfText: '2.15',
      p20dText: '0.4%',
      tier: 'low',
      isZeroDebt: false,
      isLiquidatable: false,
    });
    expect(enLow.lead).not.toContain('looks safe, but');
    expect(enLow.tierSuffix).toBe('(Low)');

    const enLiq = en.verdictParts({
      hfText: '0.95',
      p20dText: '100%',
      tier: 'critical',
      isZeroDebt: false,
      isLiquidatable: true,
    });
    expect(enLiq.lead).toContain('liquidatable now');
    expect(enLiq.tierSuffix).toBe('(Critical)');
  });

  it('keeps close factor out of visible penalty copy and localizes KO ShareCard labels', () => {
    const en = getCopy('en');
    const ko = getCopy('ko');

    expect(en.penaltyPlainLine('$360', '5%')).toBe('If liquidated, you lose about $360 (5% penalty).');
    expect(ko.penaltyPlainLine('$360', '5%')).toBe('청산되면 페널티로 약 $360(5%)를 잃습니다.');
    expect(ko.penaltyPlainLine('$360', '5%').toLowerCase()).not.toContain('close factor');
    expect(en.calcPenaltyAaveLine('5%', '$360', '$7,200', false)).toContain('close factor');
    expect(en.calcPenaltyMorphoLine('4.38%', '$316', '$7,200')).toContain('LIF');

    expect(en.cardAddPrefix).toBe('Add collateral');
    expect(ko.cardAddPrefix).toBe('담보 보충');
    expect(en.cardSnapshotPrefix).toBe('Snapshot');
    expect(ko.cardSnapshotPrefix).toBe('스냅샷');
    expect(en.volAssumptionLine('normal', false, 50)).toBe('Normal volatility (50%)');
    expect(en.volAssumptionLine('normal', true, 6)).toBe('Correlated pair volatility (6%)');
    expect(en.cardVolChip('normal', false, 50)).toBe('Normal vol 50%');
    expect(en.cardVolChip('normal', true, 6)).toBe('Pair vol 6%');
  });

  it('unifies headline tier, 20-day display tier, and overall risk tier at HF 1.21 Normal 50%', () => {
    const result = analyzePosition({
      market: MARKET_BY_ID['tydro-kbtc-usdc'],
      collateralUsd: 10000,
      debtUsd: 7200,
      volRegime: 'normal',
      targetHf: 1.45,
    });

    expect(result.hf).toBeCloseTo(1.2083, 4);
    expect(result.riskTier).toBe('high');
    expect(result.riskTier20d).toBe(result.riskTier);
    expect(result.riskTier5d).toBe('low');

    const en = getCopy('en');
    const ko = getCopy('ko');
    const enVerdict = en.verdictParts({
      hfText: result.hf.toFixed(2),
      p20dText: formatProbPct(result.p20d, result.isZeroDebt),
      tier: result.riskTier,
      isZeroDebt: result.isZeroDebt,
      isLiquidatable: result.isLiquidatable,
    });
    const koVerdict = ko.verdictParts({
      hfText: result.hf.toFixed(2),
      p20dText: formatProbPct(result.p20d, result.isZeroDebt),
      tier: result.riskTier,
      isZeroDebt: result.isZeroDebt,
      isLiquidatable: result.isLiquidatable,
    });

    expect(enVerdict.tierSuffix).toBe(`(${en.riskTierWord[result.riskTier20d]})`);
    expect(enVerdict.tierSuffix).toBe('(High)');
    expect(koVerdict.tierSuffix).toBe(`(${ko.riskTierWord[result.riskTier20d]})`);
    expect(koVerdict.tierSuffix).toBe('(높음)');
    expect(LIGHT_TIER_THEME[result.riskTier20d]).toEqual(LIGHT_TIER_THEME[result.riskTier]);
    expect(DARK_TIER_THEME[result.riskTier20d]).toEqual(DARK_TIER_THEME[result.riskTier]);
  });

  it('formats sub-0.1% liquidation probabilities as <0.1% and zero-debt/exact-zero as 0%', () => {
    expect(formatProbPct(0, true)).toBe('0%');
    expect(formatProbPct(0, false)).toBe('0%');
    expect(formatProbPct(0.0001, true)).toBe('0%');
    expect(formatProbPct(Number.MIN_VALUE, false)).toBe('<0.1%');
    expect(formatProbPct(1e-8, false)).toBe('<0.1%');
    expect(formatProbPct(0.00049, false)).toBe('<0.1%');
    expect(formatProbPct(0.0005, false)).toBe('0.1%');
    expect(formatProbPct(0.00794, false)).toBe('0.8%');
    expect(formatProbPct(0.1843, false)).toBe('18.4%');
    expect(formatProbPct(0.9995, false)).toBe('100%');
    expect(formatProbPct(1, false)).toBe('100%');

    const eModeSafe = analyzePosition({
      market: MARKET_BY_ID['tydro-weeth-weth'],
      collateralUsd: 10000,
      debtUsd: 7200,
      volRegime: 'normal',
    });
    expect(eModeSafe.isAtOrAboveTarget).toBe(true);
    expect(eModeSafe.p5d).toBeGreaterThan(0);
    expect(eModeSafe.p20d).toBeGreaterThan(0);
    expect(formatProbPct(eModeSafe.p5d, eModeSafe.isZeroDebt)).toBe('<0.1%');
    expect(formatProbPct(eModeSafe.p20d, eModeSafe.isZeroDebt)).toBe('<0.1%');

    const zeroDebt = analyzePosition({
      market: MARKET_BY_ID['tydro-kbtc-usdc'],
      collateralUsd: 10000,
      debtUsd: 0,
      volRegime: 'normal',
    });
    expect(formatProbPct(zeroDebt.p5d, zeroDebt.isZeroDebt)).toBe('0%');
    expect(formatProbPct(zeroDebt.p20d, zeroDebt.isZeroDebt)).toBe('0%');
    expect(
      getCopy('en').verdictParts({
        hfText: 'Safe',
        p20dText: formatProbPct(zeroDebt.p20d, zeroDebt.isZeroDebt),
        tier: zeroDebt.riskTier,
        isZeroDebt: true,
        isLiquidatable: false,
      }).lead,
    ).toContain('0%');
  });

  it('uses simplified Model estimate footer copy while keeping Fable 5.2 inside calculation disclosure', () => {
    const en = getCopy('en');
    const ko = getCopy('ko');

    expect(en.disclaimerLine).toContain('Model estimate');
    expect(en.disclaimerLine).not.toContain('Fable 5.2');
    expect(ko.disclaimerLine).toContain('모델 추정');
    expect(ko.disclaimerLine).not.toContain('Fable 5.2');

    expect(en.calcProbLine(50)).toContain('Fable 5.2');
    expect(ko.calcProbLine(50)).toContain('Fable 5.2');
  });
});
