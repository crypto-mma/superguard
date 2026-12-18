import type { VolRegime } from './markets';
import type { RiskTier } from './math';
import type { Lang } from './urlState';

export interface VerdictParts {
  lead: string;
  tierSuffix: string;
}

export interface VerdictInput {
  hfText: string;
  p20dText: string;
  tier: RiskTier;
  isZeroDebt: boolean;
  isLiquidatable: boolean;
}

export interface CopySet {
  noWalletBadge: string;
  openSourceBadge: string;
  subtitle: string;
  networkLabel: string;
  marketLabel: string;
  collateralLabel: string;
  debtLabel: string;
  volRegimeLabel: string;
  volNormal: string;
  volHigh: string;
  autoVolNote: (pct: number) => string;
  volAssumptionLine: (volRegime: VolRegime, isCorrelated: boolean, sigmaPct: number) => string;
  cardVolChip: (volRegime: VolRegime, isCorrelated: boolean, sigmaPct: number) => string;
  liquidationLabel: string;
  targetLabel: (hf: string) => string;
  cardLiquidationWord: string;
  cardTargetWord: string;
  dropBufferText: (pct: string) => string;
  liquidatableBufferText: string;
  zeroDebtBufferText: string;
  risk5dTitle: string;
  risk20dTitle: string;
  twoWaysTitle: (targetHf: string) => string;
  targetSelectorLabel: string;
  repayTitle: string;
  addCollateralTitle: string;
  lessCapitalBadge: (pct: number) => string;
  needsAsset: (asset: string) => string;
  alreadyAboveTarget: (targetHf: string) => string;
  penaltyPlainLine: (usdText: string, rateText: string) => string;
  erc8021Notice: string;
  howCalculated: string;
  downloadCardBtn: string;
  exportingCardBtn: string;
  copyLinkBtn: string;
  disclaimerLine: string;
  toastLinkCopied: string;
  toastCardDownloaded: string;
  toastCardFailed: string;
  riskTierWord: Record<RiskTier, string>;
  verdictParts: (input: VerdictInput) => VerdictParts;
  cardDropBuffer: (pct: string, isLiquidatable: boolean, isZeroDebt: boolean) => string;
  card5dLabel: string;
  card20dLabel: string;
  cardRepayPrefix: string;
  cardAddPrefix: string;
  cardSnapshotPrefix: string;
  cardModelEstimate: string;
  cardNotAdvice: string;
  calcHfLine: string;
  calcBufferLine: string;
  calcProbLine: (sigmaPct: number) => string;
  calcDefenseLine: (ltPct: string, targetHf: string) => string;
  calcPenaltyAaveLine: (rateText: string, usdText: string, debtText: string, isEMode: boolean) => string;
  calcPenaltyMorphoLine: (rateText: string, usdText: string, debtText: string) => string;
  calcMarketParamsLine: (
    thresholdLabel: string,
    ltPct: string,
    maxLtvText: string | null,
    penaltyText: string,
  ) => string;
}

const EN_COPY: CopySet = {
  noWalletBadge: 'No wallet connect',
  openSourceBadge: 'Open source',
  subtitle: 'Check lending liquidation risk and capital-efficient defense in 3 seconds',
  networkLabel: 'Network',
  marketLabel: 'Market',
  collateralLabel: 'Collateral USD',
  debtLabel: 'Debt USD',
  volRegimeLabel: 'Volatility regime',
  volNormal: 'Normal 50%',
  volHigh: 'High vol 80%',
  autoVolNote: (pct) => `Correlated pair: relative volatility ${pct}% auto-applied`,
  volAssumptionLine: (volRegime, isCorrelated, sigmaPct) => {
    if (isCorrelated) return `Correlated pair volatility (${sigmaPct}%)`;
    return volRegime === 'normal'
      ? `Normal volatility (${sigmaPct}%)`
      : `High volatility (${sigmaPct}%)`;
  },
  cardVolChip: (volRegime, isCorrelated, sigmaPct) => {
    if (isCorrelated) return `Pair vol ${sigmaPct}%`;
    return volRegime === 'normal' ? `Normal vol ${sigmaPct}%` : `High vol ${sigmaPct}%`;
  },
  liquidationLabel: '1.00 Liquidation',
  targetLabel: (hf) => `${hf} Target`,
  cardLiquidationWord: 'Liquidation',
  cardTargetWord: 'Target',
  dropBufferText: (pct) => `${pct} drop buffer to liquidation`,
  liquidatableBufferText: '0.0% buffer (liquidatable now)',
  zeroDebtBufferText: 'No active debt (safe)',
  risk5dTitle: '5-Day Liquidation Risk',
  risk20dTitle: '20-Day Liquidation Risk',
  twoWaysTitle: (targetHf) => `Two ways to reach HF ${targetHf}`,
  targetSelectorLabel: 'Target HF',
  repayTitle: 'Repay Debt',
  addCollateralTitle: 'Add Collateral',
  lessCapitalBadge: (pct) => `${pct}% less capital`,
  needsAsset: (asset) => `Needs ${asset}`,
  alreadyAboveTarget: (targetHf) => `Already at or above HF ${targetHf}. No defense capital needed.`,
  penaltyPlainLine: (usdText, rateText) =>
    `If liquidated, you lose about ${usdText} (${rateText} penalty).`,
  erc8021Notice: 'One-click ERC-8021 defense is planned. Today this is a calculator only.',
  howCalculated: "How it's calculated",
  downloadCardBtn: 'Download result card (PNG)',
  exportingCardBtn: 'Generating PNG...',
  copyLinkBtn: 'Copy share link',
  disclaimerLine:
    'Snapshot 2026-12-18 KST · Public protocol docs · Fable 5.2 model estimate · Not financial advice',
  toastLinkCopied: 'Share link copied',
  toastCardDownloaded: 'Result card PNG downloaded',
  toastCardFailed: 'PNG export failed. Please try again.',
  riskTierWord: {
    low: 'Low',
    moderate: 'Moderate',
    high: 'High',
    critical: 'Critical',
  },
  verdictParts: ({ hfText, p20dText, tier, isZeroDebt, isLiquidatable }) => {
    const tierWord = EN_COPY.riskTierWord[tier];
    if (isZeroDebt) {
      return {
        lead: 'No active debt; 20-day liquidation risk is 0.0%',
        tierSuffix: `(${tierWord})`,
      };
    }
    if (isLiquidatable) {
      return {
        lead: `HF ${hfText} is liquidatable now; 20-day liquidation risk is ${p20dText}`,
        tierSuffix: `(${tierWord})`,
      };
    }
    if (tier === 'low') {
      return {
        lead: `HF ${hfText} is in a safe range; 20-day liquidation risk is ${p20dText}`,
        tierSuffix: `(${tierWord})`,
      };
    }
    return {
      lead: `HF ${hfText} looks safe, but 20-day liquidation risk is ${p20dText}`,
      tierSuffix: `(${tierWord})`,
    };
  },
  cardDropBuffer: (pct, isLiquidatable, isZeroDebt) => {
    if (isZeroDebt) return 'No active debt';
    if (isLiquidatable) return 'Liquidatable now';
    return `${pct} drop buffer`;
  },
  card5dLabel: '5d risk',
  card20dLabel: '20d risk',
  cardRepayPrefix: 'Repay',
  cardAddPrefix: 'Add collateral',
  cardSnapshotPrefix: 'Snapshot',
  cardModelEstimate: 'Model estimate',
  cardNotAdvice: 'Not financial advice',
  calcHfLine: 'Health Factor (HF) = (Collateral USD x LT or LLTV) / Debt USD.',
  calcBufferLine: 'Drop buffer d_liq = max(0, 1 - 1 / HF). Barrier b = -ln(1 - d_liq).',
  calcProbLine: (sigmaPct) =>
    `Fable 5.2 discrete-monitoring barrier: b_eff = max(0, b - 0.5826 * sigma_daily), P_liq(T) = min(1, 2 * Phi(-b_eff / (sigma_ann * sqrt(T / 365) * 1.12))) at ${sigmaPct}% annualized volatility.`,
  calcDefenseLine: (ltPct, targetHf) =>
    `Repay delta_D = max(0, D - C * ${ltPct} / ${targetHf}); Add delta_C = max(0, ${targetHf} * D / ${ltPct} - C). Less capital % = (1 - delta_D / delta_C) * 100 = (1 - LT / HF_target) * 100.`,
  calcPenaltyAaveLine: (rateText, usdText, debtText, isEMode) =>
    isEMode
      ? `Liquidation penalty (Aave V3 E-Mode): ~1% penalty (${usdText} on ${debtText} debt). Aave V3 close factor applies: up to 50% of debt if HF >= 0.95, up to 100% if HF < 0.95.`
      : `Liquidation penalty (Aave V3): ~${rateText} (${usdText} on ${debtText} debt). Aave V3 close factor applies: up to 50% of debt if HF >= 0.95, up to 100% if HF < 0.95.`,
  calcPenaltyMorphoLine: (rateText, usdText, debtText) =>
    `Liquidation incentive (Morpho Blue): LIF = min(15%, 1 / (1 - 0.3 * (1 - LLTV)) - 1) = ~${rateText} (${usdText} on ${debtText} debt). Morpho Blue allows up to 100% debt liquidation.`,
  calcMarketParamsLine: (thresholdLabel, ltPct, maxLtvText, penaltyText) =>
    maxLtvText
      ? `Market parameters (Snapshot 2026-12-18 KST): Max LTV ${maxLtvText}, ${thresholdLabel} ${ltPct}, Liquidation penalty ${penaltyText}.`
      : `Market parameters (Snapshot 2026-12-18 KST): ${thresholdLabel} ${ltPct}, Liquidation incentive (LIF) ${penaltyText}.`,
};

const KO_COPY: CopySet = {
  noWalletBadge: '지갑 연결 없음',
  openSourceBadge: '오픈소스',
  subtitle: '3초 만에 디파이 대출 청산 리스크와 최소 자본 방어 경로를 확인하세요',
  networkLabel: '네트워크',
  marketLabel: '마켓',
  collateralLabel: '담보 가치 (USD)',
  debtLabel: '대출 규모 (USD)',
  volRegimeLabel: '변동성 구간',
  volNormal: '보통 50%',
  volHigh: '고변동 80%',
  autoVolNote: (pct) => `상관 페어: 상대 변동성 ${pct}% 자동 적용`,
  volAssumptionLine: (volRegime, isCorrelated, sigmaPct) => {
    if (isCorrelated) return `상관 페어 변동성 (${sigmaPct}%)`;
    return volRegime === 'normal'
      ? `보통 변동성 (${sigmaPct}%)`
      : `고변동성 (${sigmaPct}%)`;
  },
  cardVolChip: (volRegime, isCorrelated, sigmaPct) => {
    if (isCorrelated) return `페어 변동성 ${sigmaPct}%`;
    return volRegime === 'normal' ? `보통 변동성 ${sigmaPct}%` : `고변동성 ${sigmaPct}%`;
  },
  liquidationLabel: '1.00 청산선',
  targetLabel: (hf) => `${hf} 목표`,
  cardLiquidationWord: '청산선',
  cardTargetWord: '목표',
  dropBufferText: (pct) => `청산까지 하락 여유 ${pct}`,
  liquidatableBufferText: '하락 여유 0.0% (청산 가능 구간)',
  zeroDebtBufferText: '활성 부채 없음 (안전)',
  risk5dTitle: '5일 청산 확률',
  risk20dTitle: '20일 청산 확률',
  twoWaysTitle: (targetHf) => `HF ${targetHf}까지 올리는 두 가지 방법`,
  targetSelectorLabel: '목표 HF',
  repayTitle: '부채 상환',
  addCollateralTitle: '담보 보충',
  lessCapitalBadge: (pct) => `필요 자본 ${pct}% 적음`,
  needsAsset: (asset) => `필요 자산: ${asset}`,
  alreadyAboveTarget: (targetHf) => `이미 목표 HF ${targetHf} 이상입니다. 추가 방어 자본이 필요하지 않습니다.`,
  penaltyPlainLine: (usdText, rateText) =>
    `청산되면 페널티로 약 ${usdText}(${rateText})를 잃습니다.`,
  erc8021Notice: '원클릭 ERC-8021 방어 기능은 향후 지원 예정입니다. 현재는 계산기 기능만 제공합니다.',
  howCalculated: '계산 방법',
  downloadCardBtn: '결과 카드 다운로드 (PNG)',
  exportingCardBtn: 'PNG 생성 중...',
  copyLinkBtn: '공유 링크 복사',
  disclaimerLine:
    '스냅샷 2026-12-18 KST · 공개 프로토콜 문서 기준 · Fable 5.2 모델 추정 · 투자 조언 아님',
  toastLinkCopied: '공유 링크를 복사했습니다',
  toastCardDownloaded: '결과 카드 PNG를 다운로드했습니다',
  toastCardFailed: 'PNG 생성에 실패했습니다. 다시 시도해 주세요.',
  riskTierWord: {
    low: '낮음',
    moderate: '보통',
    high: '높음',
    critical: '위험',
  },
  verdictParts: ({ hfText, p20dText, tier, isZeroDebt, isLiquidatable }) => {
    const tierWord = KO_COPY.riskTierWord[tier];
    if (isZeroDebt) {
      return {
        lead: '활성 부채 없음, 20일 청산 위험 0.0%',
        tierSuffix: `(${tierWord})`,
      };
    }
    if (isLiquidatable) {
      return {
        lead: `HF ${hfText}, 즉시 청산 가능 상태이며 20일 청산 위험 ${p20dText}`,
        tierSuffix: `(${tierWord})`,
      };
    }
    if (tier === 'low') {
      return {
        lead: `HF ${hfText}, 안정 구간이며 20일 청산 위험 ${p20dText}`,
        tierSuffix: `(${tierWord})`,
      };
    }
    return {
      lead: `HF ${hfText}, 안전해 보이지만 20일 청산 위험 ${p20dText}`,
      tierSuffix: `(${tierWord})`,
    };
  },
  cardDropBuffer: (pct, isLiquidatable, isZeroDebt) => {
    if (isZeroDebt) return '활성 부채 없음';
    if (isLiquidatable) return '즉시 청산 가능 구간';
    return `하락 여유 ${pct}`;
  },
  card5dLabel: '5일 위험',
  card20dLabel: '20일 위험',
  cardRepayPrefix: '부채 상환',
  cardAddPrefix: '담보 보충',
  cardSnapshotPrefix: '스냅샷',
  cardModelEstimate: '모델 추정치',
  cardNotAdvice: '투자 조언 아님',
  calcHfLine: 'Health Factor (HF) = (담보 USD x LT 또는 LLTV) / 대출 USD.',
  calcBufferLine: '하락 여유 d_liq = max(0, 1 - 1 / HF). 배리어 b = -ln(1 - d_liq).',
  calcProbLine: (sigmaPct) =>
    `Fable 5.2 이산 관측 배리어: b_eff = max(0, b - 0.5826 * sigma_daily), P_liq(T) = min(1, 2 * Phi(-b_eff / (sigma_ann * sqrt(T / 365) * 1.12))) (연 변동성 ${sigmaPct}% 적용).`,
  calcDefenseLine: (ltPct, targetHf) =>
    `부채 상환 delta_D = max(0, D - C * ${ltPct} / ${targetHf}); 담보 보충 delta_C = max(0, ${targetHf} * D / ${ltPct} - C). 필요 자본 차이 = (1 - delta_D / delta_C) * 100 = (1 - LT / HF_target) * 100.`,
  calcPenaltyAaveLine: (rateText, usdText, debtText, isEMode) =>
    isEMode
      ? `청산 페널티 (Aave V3 E-Mode): 약 1% 페널티 (대출 ${debtText} 기준 ${usdText}). Aave V3 close factor 적용: HF >= 0.95 시 부채의 최대 50%, HF < 0.95 시 최대 100% 청산.`
      : `청산 페널티 (Aave V3): 약 ${rateText} (대출 ${debtText} 기준 ${usdText}). Aave V3 close factor 적용: HF >= 0.95 시 부채의 최대 50%, HF < 0.95 시 최대 100% 청산.`,
  calcPenaltyMorphoLine: (rateText, usdText, debtText) =>
    `청산 인센티브 (Morpho Blue): LIF = min(15%, 1 / (1 - 0.3 * (1 - LLTV)) - 1) = 약 ${rateText} (대출 ${debtText} 기준 ${usdText}). Morpho Blue는 최대 100% 부채 청산 가능.`,
  calcMarketParamsLine: (thresholdLabel, ltPct, maxLtvText, penaltyText) =>
    maxLtvText
      ? `마켓 파라미터 (스냅샷 2026-12-18 KST): Max LTV ${maxLtvText}, ${thresholdLabel} ${ltPct}, 청산 페널티 ${penaltyText}.`
      : `마켓 파라미터 (스냅샷 2026-12-18 KST): ${thresholdLabel} ${ltPct}, 청산 인센티브(LIF) ${penaltyText}.`,
};

export function getCopy(lang: Lang): CopySet {
  return lang === 'ko' ? KO_COPY : EN_COPY;
}
