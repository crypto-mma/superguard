export type ChainId = 'ink' | 'base';

export type MarketId =
  | 'tydro-kbtc-usdc'
  | 'tydro-weeth-weth'
  | 'morpho-cbbtc-usdc'
  | 'morpho-weth-usdc'
  | 'morpho-cbbtc-weth';

export type VolRegime = 'normal' | 'high';

export type PenaltyMechanism = 'aave-v3' | 'morpho-blue';

export interface MarketConfig {
  id: MarketId;
  chain: ChainId;
  chainName: string;
  protocolName: string;
  pairLabel: string;
  collateralAsset: string;
  debtAsset: string;
  thresholdLabel: 'LT' | 'LLTV';
  maxLtv?: number;
  lt: number;
  penaltyRate: number;
  penaltyMechanism: PenaltyMechanism;
  penaltyBadgeEn?: string;
  penaltyBadgeKo?: string;
  isEMode: boolean;
  isCorrelated: boolean;
  autoRelativeVol?: number;
  normalVol: number;
  highVol: number;
  defaultVolRegime: VolRegime;
  targetHfOptions: readonly number[];
  defaultTargetHf: number;
  sourceDocLabel: string;
  sourceDocUrl: string;
}

export const SNAPSHOT_DATE = '2026-12-18 KST';
export const REPO_URL = 'https://github.com/crypto-mma/superguard';
export const DEFAULT_COLLATERAL_USD = 10000;
export const DEFAULT_DEBT_USD = 7200;

/**
 * Morpho Blue Liquidation Incentive Factor (LIF) above 1.0:
 * LIF = min(0.15, 1 / (1 - 0.3 * (1 - LLTV)) - 1)
 */
export function computeMorphoLif(lltv: number): number {
  const raw = 1 / (1 - 0.3 * (1 - lltv)) - 1;
  return Math.min(0.15, Math.max(0, raw));
}

export const MARKETS: readonly MarketConfig[] = [
  {
    id: 'tydro-kbtc-usdc',
    chain: 'ink',
    chainName: 'Ink',
    protocolName: 'Tydro',
    pairLabel: 'kBTC/USDC',
    collateralAsset: 'kBTC',
    debtAsset: 'USDC',
    thresholdLabel: 'LT',
    maxLtv: 0.85,
    lt: 0.87,
    penaltyRate: 0.05,
    penaltyMechanism: 'aave-v3',
    isEMode: false,
    isCorrelated: false,
    normalVol: 0.5,
    highVol: 0.8,
    defaultVolRegime: 'normal',
    targetHfOptions: [1.45, 1.75],
    defaultTargetHf: 1.45,
    sourceDocLabel: 'Tydro Docs (Aave V3 Ink)',
    sourceDocUrl: 'https://docs.tydro.com',
  },
  {
    id: 'tydro-weeth-weth',
    chain: 'ink',
    chainName: 'Ink',
    protocolName: 'Tydro',
    pairLabel: 'weETH/WETH',
    collateralAsset: 'weETH',
    debtAsset: 'WETH',
    thresholdLabel: 'LT',
    maxLtv: 0.93,
    lt: 0.95,
    penaltyRate: 0.01,
    penaltyMechanism: 'aave-v3',
    penaltyBadgeEn: '~1% E-Mode penalty',
    penaltyBadgeKo: '~1% E-Mode 페널티',
    isEMode: true,
    isCorrelated: true,
    autoRelativeVol: 0.06,
    normalVol: 0.06,
    highVol: 0.06,
    defaultVolRegime: 'normal',
    targetHfOptions: [1.12],
    defaultTargetHf: 1.12,
    sourceDocLabel: 'Tydro Docs (E-Mode Ink)',
    sourceDocUrl: 'https://docs.tydro.com',
  },
  {
    id: 'morpho-cbbtc-usdc',
    chain: 'base',
    chainName: 'Base',
    protocolName: 'Morpho Blue',
    pairLabel: 'cbBTC/USDC',
    collateralAsset: 'cbBTC',
    debtAsset: 'USDC',
    thresholdLabel: 'LLTV',
    lt: 0.86,
    penaltyRate: computeMorphoLif(0.86),
    penaltyMechanism: 'morpho-blue',
    isEMode: false,
    isCorrelated: false,
    normalVol: 0.5,
    highVol: 0.8,
    defaultVolRegime: 'normal',
    targetHfOptions: [1.45, 1.75],
    defaultTargetHf: 1.45,
    sourceDocLabel: 'Morpho Blue Docs (Base)',
    sourceDocUrl: 'https://docs.morpho.org',
  },
  {
    id: 'morpho-weth-usdc',
    chain: 'base',
    chainName: 'Base',
    protocolName: 'Morpho Blue',
    pairLabel: 'WETH/USDC',
    collateralAsset: 'WETH',
    debtAsset: 'USDC',
    thresholdLabel: 'LLTV',
    lt: 0.86,
    penaltyRate: computeMorphoLif(0.86),
    penaltyMechanism: 'morpho-blue',
    isEMode: false,
    isCorrelated: false,
    normalVol: 0.5,
    highVol: 0.8,
    defaultVolRegime: 'normal',
    targetHfOptions: [1.45, 1.75],
    defaultTargetHf: 1.45,
    sourceDocLabel: 'Morpho Blue Docs (Base)',
    sourceDocUrl: 'https://docs.morpho.org',
  },
  {
    id: 'morpho-cbbtc-weth',
    chain: 'base',
    chainName: 'Base',
    protocolName: 'Morpho Blue',
    pairLabel: 'cbBTC/WETH',
    collateralAsset: 'cbBTC',
    debtAsset: 'WETH',
    thresholdLabel: 'LLTV',
    lt: 0.915,
    penaltyRate: computeMorphoLif(0.915),
    penaltyMechanism: 'morpho-blue',
    isEMode: false,
    isCorrelated: true,
    autoRelativeVol: 0.4,
    normalVol: 0.4,
    highVol: 0.4,
    defaultVolRegime: 'normal',
    targetHfOptions: [1.45],
    defaultTargetHf: 1.45,
    sourceDocLabel: 'Morpho Blue Docs (Base)',
    sourceDocUrl: 'https://docs.morpho.org',
  },
] as const;

export const MARKET_BY_ID: Record<MarketId, MarketConfig> = Object.fromEntries(
  MARKETS.map((m) => [m.id, m]),
) as Record<MarketId, MarketConfig>;

export function getMarketsByChain(chain: ChainId): MarketConfig[] {
  return MARKETS.filter((m) => m.chain === chain);
}

export function isMarketId(value: string): value is MarketId {
  return Object.prototype.hasOwnProperty.call(MARKET_BY_ID, value);
}

export function getDefaultTargetHf(market: MarketConfig, volRegime: VolRegime): number {
  if (!market.isCorrelated) {
    if (volRegime === 'high' && market.targetHfOptions.includes(1.75)) {
      return 1.75;
    }
    if (volRegime === 'normal' && market.targetHfOptions.includes(1.45)) {
      return 1.45;
    }
  }
  return market.defaultTargetHf;
}
