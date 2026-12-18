import {
  DEFAULT_COLLATERAL_USD,
  DEFAULT_DEBT_USD,
  MARKET_BY_ID,
  getDefaultTargetHf,
  isMarketId,
  type MarketId,
  type VolRegime,
} from './markets';

export type Lang = 'en' | 'ko';
export type AspectRatio = '16:9' | '4:5';

export interface AppState {
  marketId: MarketId;
  collateralUsd: number;
  debtUsd: number;
  volRegime: VolRegime;
  targetHf: number;
  lang: Lang;
  ratio: AspectRatio;
}

export const DEFAULT_STATE: AppState = {
  marketId: 'tydro-kbtc-usdc',
  collateralUsd: DEFAULT_COLLATERAL_USD,
  debtUsd: DEFAULT_DEBT_USD,
  volRegime: 'normal',
  targetHf: 1.45,
  lang: 'en',
  ratio: '16:9',
};

function parsePositiveNumber(raw: string | null, fallback: number): number {
  if (raw === null || raw.trim() === '') return fallback;
  const parsed = Number(raw);
  if (!Number.isFinite(parsed) || parsed < 0 || parsed > 1_000_000_000) {
    return fallback;
  }
  return Math.round(parsed * 100) / 100;
}

export function parseStateFromSearch(search: string): AppState {
  const params = new URLSearchParams(search.startsWith('?') ? search : `?${search}`);

  const marketParam = params.get('market');
  const marketId: MarketId =
    marketParam && isMarketId(marketParam) ? marketParam : DEFAULT_STATE.marketId;
  const market = MARKET_BY_ID[marketId];

  const collateralUsd = parsePositiveNumber(params.get('c'), DEFAULT_STATE.collateralUsd);
  const debtUsd = parsePositiveNumber(params.get('d'), DEFAULT_STATE.debtUsd);

  const volParam = params.get('vol');
  const volRegime: VolRegime =
    volParam === 'normal' || volParam === 'high' ? volParam : market.defaultVolRegime;

  const targetParam = params.get('target');
  const parsedTarget = targetParam ? Number(targetParam) : Number.NaN;
  const targetHf = market.targetHfOptions.includes(parsedTarget)
    ? parsedTarget
    : getDefaultTargetHf(market, volRegime);

  const langParam = params.get('lang');
  const lang: Lang = langParam === 'ko' ? 'ko' : 'en';

  const ratioParam = params.get('ratio');
  const ratio: AspectRatio = ratioParam === '4:5' ? '4:5' : '16:9';

  return {
    marketId,
    collateralUsd,
    debtUsd,
    volRegime,
    targetHf,
    lang,
    ratio,
  };
}

export function serializeStateToSearch(state: AppState): string {
  const params = new URLSearchParams();
  params.set('market', state.marketId);
  params.set('c', String(Math.round(state.collateralUsd)));
  params.set('d', String(Math.round(state.debtUsd)));
  params.set('vol', state.volRegime);
  params.set('target', state.targetHf.toFixed(2));
  if (state.lang !== 'en') {
    params.set('lang', state.lang);
  }
  if (state.ratio !== '16:9') {
    params.set('ratio', state.ratio);
  }
  return `?${params.toString()}`;
}
