import {
  MARKET_BY_ID,
  getDefaultTargetHf,
  isMarketId,
  type ChainId,
  type MarketConfig,
  type MarketId,
} from './markets';
import { formatHf, formatUsd, type PositionAnalysis } from './math';
import { DEFAULT_STATE, parseStateFromSearch, type AppState, type Lang } from './urlState';

export const UNICODE_ELLIPSIS = '\u2026';
export const UNICODE_MINUS = '\u2212';
export const MIDDLE_DOT = '\u00B7';
export const SAMPLE_TRUNCATED_ADDRESS = `0xAb12${UNICODE_ELLIPSIS}9F3c`;

export const STANDARD_ALERT_THRESHOLDS = [1.25, 1.15, 1.07] as const;
export const EMODE_HIGH_LLTV_ALERT_THRESHOLDS = [1.1, 1.05, 1.02] as const;

export function isHighLltvOrEModeMarket(market: MarketConfig): boolean {
  return market.isEMode || market.lt >= 0.9;
}

export function getAlertThresholdsForMarket(market: MarketConfig): readonly number[] {
  return isHighLltvOrEModeMarket(market)
    ? EMODE_HIGH_LLTV_ALERT_THRESHOLDS
    : STANDARD_ALERT_THRESHOLDS;
}

/**
 * Default threshold selection: highest chip strictly below current HF,
 * or lowest chip if current HF is already at or below all chips.
 */
export function getDefaultAlertThreshold(market: MarketConfig, currentHf: number): number {
  const chips = getAlertThresholdsForMarket(market);
  if (!Number.isFinite(currentHf)) {
    return chips[0];
  }
  for (const chip of chips) {
    if (chip < currentHf) {
      return chip;
    }
  }
  return chips[chips.length - 1];
}

export function isAlreadyBelowThreshold(currentHf: number, threshold: number): boolean {
  return Number.isFinite(currentHf) && currentHf < threshold;
}

export function isValidEvmAddress(raw: string): boolean {
  return /^0x[0-9a-fA-F]{40}$/.test(raw.trim());
}

export function truncateEvmAddress(raw: string): string {
  const trimmed = raw.trim();
  if (!isValidEvmAddress(trimmed)) {
    return SAMPLE_TRUNCATED_ADDRESS;
  }
  return `${trimmed.slice(0, 6)}${UNICODE_ELLIPSIS}${trimmed.slice(-4)}`;
}

export function getAlertProtocolDisplay(market: MarketConfig): string {
  return market.chain === 'base' ? 'Base Morpho' : 'Ink Tydro';
}

export function normalizeBotHandle(raw: string | undefined): string | null {
  if (!raw) return null;
  const cleaned = raw.trim().replace(/^@+/, '');
  if (!cleaned || !/^[A-Za-z0-9_]{3,64}$/.test(cleaned)) {
    return null;
  }
  return cleaned;
}

export function buildWatchCommand(params: {
  address: string;
  market: MarketConfig;
  threshold: number;
  truncateAddressForDisplay?: boolean;
}): string {
  const trimmed = params.address.trim();
  const displayAddr = params.truncateAddressForDisplay
    ? isValidEvmAddress(trimmed)
      ? truncateEvmAddress(trimmed)
      : trimmed || SAMPLE_TRUNCATED_ADDRESS
    : trimmed;
  return `/watch ${displayAddr} ${params.market.chain} ${params.market.id} hf<${params.threshold.toFixed(2)}`;
}

export interface TelegramAlertPreview {
  hfBold: string;
  line1BeforeBold: string;
  line1AfterBold: string;
  line1Plain: string;
  line2: string;
  line3: string | null;
  buttonLabel: string;
}

/**
 * Dynamically build the exact 3-line Telegram notification preview from
 * current market, collateral, debt, target HF, threshold chip, and address.
 *
 * When the current position is above the selected threshold, simulates the
 * position at just below the selected threshold so the preview stays
 * mathematically self-consistent.
 */
export function buildTelegramAlertPreview(params: {
  market: MarketConfig;
  collateralUsd: number;
  debtUsd: number;
  analysis: PositionAnalysis;
  threshold: number;
  address: string;
  lang: Lang;
}): TelegramAlertPreview {
  const { market, collateralUsd, debtUsd, analysis, threshold, address, lang } = params;
  const protocolDisplay = getAlertProtocolDisplay(market);
  const shortAddr = isValidEvmAddress(address)
    ? truncateEvmAddress(address)
    : SAMPLE_TRUNCATED_ADDRESS;
  const isEMode = isHighLltvOrEModeMarket(market);

  let previewHf: number;
  let previewCollateral: number;

  if (Number.isFinite(analysis.hf) && analysis.hf < threshold && analysis.hf > 0) {
    previewHf = analysis.hf;
    previewCollateral = collateralUsd;
  } else {
    const step = isEMode ? 0.01 : 0.03;
    previewHf = Math.max(1.01, Number((threshold - step).toFixed(2)));
    previewCollateral = debtUsd > 0 ? (previewHf * debtUsd) / market.lt : collateralUsd;
  }

  const hfBold = `HF ${previewHf.toFixed(2)}`;
  const thresholdText = threshold.toFixed(2);
  const dropPct = previewHf > 1 ? Math.max(0, (1 - 1 / previewHf) * 100) : 0;
  const dropText = `${UNICODE_MINUS}${dropPct.toFixed(1)}%`;

  let line3: string | null = null;
  if (debtUsd > 0 && analysis.targetHf > previewHf) {
    const repayUsd = Math.max(0, debtUsd - (previewCollateral * market.lt) / analysis.targetHf);
    const addUsd = Math.max(0, (analysis.targetHf * debtUsd) / market.lt - previewCollateral);
    if (repayUsd > 0 && addUsd > 0) {
      const lessCapPct = Math.max(0, (1 - repayUsd / addUsd) * 100);
      const targetText = analysis.targetHf.toFixed(2);
      const repayFmt = formatUsd(repayUsd);
      const addFmt = formatUsd(addUsd);
      line3 =
        lang === 'ko'
          ? `HF ${targetText} 복구: ${market.debtAsset} ${repayFmt} 상환 vs ${market.collateralAsset} ${addFmt} 보충 (필요 자본 ${lessCapPct.toFixed(1)}% 적음)`
          : `To reach HF ${targetText}: Repay ${repayFmt} ${market.debtAsset} vs Add ${addFmt} ${market.collateralAsset} (${lessCapPct.toFixed(1)}% less capital)`;
    }
  }

  if (lang === 'ko') {
    const line1BeforeBold = `${protocolDisplay} ${MIDDLE_DOT} ${market.pairLabel} 포지션 `;
    const line1AfterBold = ` (경보 기준 ${thresholdText} 아래)`;
    return {
      hfBold,
      line1BeforeBold,
      line1AfterBold,
      line1Plain: `${line1BeforeBold}${hfBold}${line1AfterBold}`,
      line2: `${shortAddr} ${MIDDLE_DOT} 청산까지 하락 여유 ${dropText}`,
      line3,
      buttonLabel: 'SuperGuard에서 열기',
    };
  }

  const line1BeforeBold = '';
  const line1AfterBold = ` on ${protocolDisplay} ${MIDDLE_DOT} ${market.pairLabel} (below ${thresholdText})`;
  return {
    hfBold,
    line1BeforeBold,
    line1AfterBold,
    line1Plain: `${hfBold}${line1AfterBold}`,
    line2: `${shortAddr} ${MIDDLE_DOT} Drop buffer ${dropText} to liquidation`,
    line3,
    buttonLabel: 'Open in SuperGuard',
  };
}

export type TelegramDeepLinkState =
  | { status: 'none' }
  | {
      status: 'valid';
      chain: ChainId;
      marketId: MarketId;
      collateralUsd: number;
      debtUsd: number;
      targetHf: number;
      alertHf: number;
      alertAtUtc: string | null;
    }
  | { status: 'invalid' };

function parseStrictPositiveUsd(raw: string | null): number | null {
  if (raw === null || raw.trim() === '') return null;
  const parsed = Number(raw);
  if (!Number.isFinite(parsed) || parsed <= 0 || parsed > 1_000_000_000) {
    return null;
  }
  return Math.round(parsed * 100) / 100;
}

/**
 * Parse `?source=tg-alert` query parameters into a validated deep-link banner state.
 */
export function parseTelegramDeepLink(search: string): TelegramDeepLinkState {
  const params = new URLSearchParams(search.startsWith('?') ? search : `?${search}`);
  if (params.get('source') !== 'tg-alert') {
    return { status: 'none' };
  }

  const chainParam = params.get('chain');
  const marketParam = params.get('market');
  if ((chainParam !== 'ink' && chainParam !== 'base') || !marketParam || !isMarketId(marketParam)) {
    return { status: 'invalid' };
  }

  const market = MARKET_BY_ID[marketParam];
  if (market.chain !== chainParam) {
    return { status: 'invalid' };
  }

  const collateralUsd = parseStrictPositiveUsd(params.get('collateral'));
  const debtUsd = parseStrictPositiveUsd(params.get('debt'));
  if (collateralUsd === null || debtUsd === null) {
    return { status: 'invalid' };
  }

  const rawTarget = params.get('targetHf');
  let targetHf = getDefaultTargetHf(market, market.defaultVolRegime);
  if (rawTarget !== null && rawTarget.trim() !== '') {
    const parsedTarget = Number(rawTarget);
    if (!Number.isFinite(parsedTarget) || parsedTarget <= 1.0 || parsedTarget > 10) {
      return { status: 'invalid' };
    }
    if (market.targetHfOptions.includes(parsedTarget)) {
      targetHf = parsedTarget;
    }
  }

  const computedHf = (collateralUsd * market.lt) / debtUsd;
  const rawAlertHf = params.get('alertHf');
  let alertHf = computedHf;
  if (rawAlertHf !== null && rawAlertHf.trim() !== '') {
    const parsedAlertHf = Number(rawAlertHf);
    if (Number.isFinite(parsedAlertHf) && parsedAlertHf > 0 && parsedAlertHf < 1000) {
      alertHf = parsedAlertHf;
    }
  }

  const rawAlertAt = params.get('alertAt');
  const alertAtUtc =
    rawAlertAt && /^\d{2}:\d{2}$/.test(rawAlertAt.trim()) ? rawAlertAt.trim() : null;

  return {
    status: 'valid',
    chain: chainParam,
    marketId: marketParam,
    collateralUsd,
    debtUsd,
    targetHf,
    alertHf,
    alertAtUtc,
  };
}

/**
 * Resolve initial AppState + deep-link banner state synchronously on page load
 * so there is zero layout shift and zero auto-scroll.
 */
export function resolveInitialStateFromSearch(search: string): {
  appState: AppState;
  deepLink: TelegramDeepLinkState;
} {
  const deepLink = parseTelegramDeepLink(search);
  const params = new URLSearchParams(search.startsWith('?') ? search : `?${search}`);
  const lang: Lang = params.get('lang') === 'ko' ? 'ko' : 'en';

  if (deepLink.status === 'valid') {
    const market = MARKET_BY_ID[deepLink.marketId];
    return {
      appState: {
        marketId: deepLink.marketId,
        collateralUsd: deepLink.collateralUsd,
        debtUsd: deepLink.debtUsd,
        volRegime: market.defaultVolRegime,
        targetHf: deepLink.targetHf,
        lang,
        ratio: DEFAULT_STATE.ratio,
      },
      deepLink,
    };
  }

  if (deepLink.status === 'invalid') {
    return {
      appState: {
        ...DEFAULT_STATE,
        lang,
      },
      deepLink,
    };
  }

  return {
    appState: parseStateFromSearch(search),
    deepLink,
  };
}

export function formatDeepLinkStripText(params: {
  deepLink: Exclude<TelegramDeepLinkState, { status: 'none' }>;
  currentHf: number;
  lang: Lang;
}): string {
  const { deepLink, currentHf, lang } = params;
  if (deepLink.status === 'invalid') {
    return lang === 'ko'
      ? '만료되었거나 잘못된 경보 링크예요. 포지션을 다시 입력해 주세요.'
      : 'This alert link is out of date. Enter your position again.';
  }

  const alertHfText = deepLink.alertHf.toFixed(2);
  const currentHfText = formatHf(currentHf);
  const hfChanged = Number.isFinite(currentHf) && currentHfText !== alertHfText;

  if (lang === 'ko') {
    const timePart = deepLink.alertAtUtc ? ` (${deepLink.alertAtUtc} UTC)` : '';
    const nowPart = hfChanged ? ` ${MIDDLE_DOT} 현재 ${currentHfText}` : '';
    return `텔레그램 경보에서 열었어요 ${MIDDLE_DOT} 경보 당시 HF ${alertHfText}${timePart} ${MIDDLE_DOT} 알림 시점 값으로 채워졌어요${nowPart}`;
  }

  const timePart = deepLink.alertAtUtc ? ` at ${deepLink.alertAtUtc} UTC` : '';
  const nowPart = hfChanged ? ` ${MIDDLE_DOT} now ${currentHfText}` : '';
  return `Opened from your Telegram alert ${MIDDLE_DOT} Alert HF ${alertHfText}${timePart} ${MIDDLE_DOT} Values pre-filled from alert${nowPart}`;
}
