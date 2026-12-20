import { describe, expect, it } from 'vitest';
import { getCopy } from '../i18n';
import { MARKET_BY_ID } from '../markets';
import { analyzePosition } from '../math';
import {
  EMODE_HIGH_LLTV_ALERT_THRESHOLDS,
  RIGHT_ARROW,
  SAMPLE_TRUNCATED_ADDRESS,
  STANDARD_ALERT_THRESHOLDS,
  UNICODE_ELLIPSIS,
  ZERO_EVM_ADDRESS,
  buildTelegramAlertPreview,
  buildWatchCommand,
  formatDeepLinkStripText,
  getAlertThresholdsForMarket,
  getDefaultAlertThreshold,
  isAlreadyBelowThreshold,
  isValidEvmAddress,
  isValidPublicAddress,
  normalizeBotHandle,
  parseTelegramDeepLink,
  resolveInitialStateFromSearch,
  truncateEvmAddress,
} from '../telegramAlert';
import { DEFAULT_STATE } from '../urlState';

const VALID_ADDR = '0xAb1234567890abcdef1234567890abcdef129F3c';
const OTHER_ADDR = '0x99887766554433221100aabbccddeeff00112233';

const FORBIDDEN_WORDS = [
  'urgent',
  'danger',
  'act now',
  'you will be liquidated',
  'save',
  'recommended',
  '추천',
  '절약',
];

function assertNoForbiddenCopy(text: string) {
  expect(text).not.toContain('\u2014');
  expect(text).not.toContain('\u2013');
  const lower = text.toLowerCase();
  for (const word of FORBIDDEN_WORDS) {
    expect(lower).not.toContain(word);
  }
  expect(text).not.toMatch(/[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}]/u);
}

describe('Stage 2 Telegram HF Alert thresholds and defaults', () => {
  it('maps Standard vs E-Mode / High-LLTV markets to exact Fable 5.2 threshold chips', () => {
    expect(getAlertThresholdsForMarket(MARKET_BY_ID['tydro-kbtc-usdc'])).toEqual(
      STANDARD_ALERT_THRESHOLDS,
    );
    expect(getAlertThresholdsForMarket(MARKET_BY_ID['morpho-cbbtc-usdc'])).toEqual(
      STANDARD_ALERT_THRESHOLDS,
    );
    expect(getAlertThresholdsForMarket(MARKET_BY_ID['morpho-weth-usdc'])).toEqual(
      STANDARD_ALERT_THRESHOLDS,
    );
    expect(getAlertThresholdsForMarket(MARKET_BY_ID['tydro-weeth-weth'])).toEqual(
      EMODE_HIGH_LLTV_ALERT_THRESHOLDS,
    );
    expect(getAlertThresholdsForMarket(MARKET_BY_ID['morpho-cbbtc-weth'])).toEqual(
      EMODE_HIGH_LLTV_ALERT_THRESHOLDS,
    );
  });

  it('selects highest chip strictly below current HF, or lowest chip when already below all', () => {
    const std = MARKET_BY_ID['tydro-kbtc-usdc'];
    expect(getDefaultAlertThreshold(std, 1.6)).toBe(1.25);
    expect(getDefaultAlertThreshold(std, 1.25)).toBe(1.15);
    expect(getDefaultAlertThreshold(std, 1.21)).toBe(1.15);
    expect(getDefaultAlertThreshold(std, 1.12)).toBe(1.07);
    expect(getDefaultAlertThreshold(std, 1.04)).toBe(1.07);
    expect(getDefaultAlertThreshold(std, Number.POSITIVE_INFINITY)).toBe(1.25);

    const emode = MARKET_BY_ID['tydro-weeth-weth'];
    expect(getDefaultAlertThreshold(emode, 1.18)).toBe(1.1);
    expect(getDefaultAlertThreshold(emode, 1.08)).toBe(1.05);
    expect(getDefaultAlertThreshold(emode, 1.01)).toBe(1.02);

    expect(isAlreadyBelowThreshold(1.21, 1.25)).toBe(true);
    expect(isAlreadyBelowThreshold(1.15, 1.15)).toBe(false);
    expect(isAlreadyBelowThreshold(Number.POSITIVE_INFINITY, 1.25)).toBe(false);
  });
});

describe('Address validation, zero-address rejection, truncation, and /watch command', () => {
  it('validates non-zero 42-char 0x hex addresses, rejects zero address, and truncates cleanly', () => {
    expect(isValidPublicAddress(VALID_ADDR)).toBe(true);
    expect(isValidEvmAddress(`  ${VALID_ADDR}  `)).toBe(true);
    expect(isValidPublicAddress(ZERO_EVM_ADDRESS)).toBe(false);
    expect(isValidEvmAddress(ZERO_EVM_ADDRESS.toUpperCase())).toBe(false);
    expect(isValidEvmAddress('0x1234')).toBe(false);
    expect(isValidEvmAddress('Ab1234567890abcdef1234567890abcdef129F3c')).toBe(false);
    expect(isValidEvmAddress('0xZZZZ34567890abcdef1234567890abcdef129F3c')).toBe(false);

    expect(truncateEvmAddress(VALID_ADDR)).toBe(`0xAb12${UNICODE_ELLIPSIS}9F3c`);
    expect(truncateEvmAddress(ZERO_EVM_ADDRESS)).toBe(SAMPLE_TRUNCATED_ADDRESS);
    expect(truncateEvmAddress('bad-addr')).toBe(SAMPLE_TRUNCATED_ADDRESS);
  });

  it('normalizes VITE_SUPERGUARD_TG_BOT handle and builds full vs truncated /watch command', () => {
    expect(normalizeBotHandle(undefined)).toBeNull();
    expect(normalizeBotHandle('')).toBeNull();
    expect(normalizeBotHandle('   ')).toBeNull();
    expect(normalizeBotHandle('@SuperGuardAlertBot')).toBe('SuperGuardAlertBot');
    expect(normalizeBotHandle('SuperGuardAlertBot')).toBe('SuperGuardAlertBot');
    expect(normalizeBotHandle('bad handle!')).toBeNull();

    const market = MARKET_BY_ID['morpho-cbbtc-usdc'];
    expect(
      buildWatchCommand({
        address: VALID_ADDR,
        market,
        threshold: 1.15,
        truncateAddressForDisplay: false,
      }),
    ).toBe(`/watch ${VALID_ADDR} base morpho-cbbtc-usdc hf<1.15`);

    expect(
      buildWatchCommand({
        address: VALID_ADDR,
        market,
        threshold: 1.15,
        truncateAddressForDisplay: true,
      }),
    ).toBe(`/watch 0xAb12${UNICODE_ELLIPSIS}9F3c base morpho-cbbtc-usdc hf<1.15`);
  });
});

describe('Dynamic Telegram alert preview (EN & KO)', () => {
  it('builds compact 3-line EN and KO alerts leading with HF and positive drop buffer', () => {
    const market = MARKET_BY_ID['morpho-cbbtc-usdc'];
    const analysis = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 7680,
      volRegime: 'normal',
      targetHf: 1.45,
    });

    const en = buildTelegramAlertPreview({
      market,
      collateralUsd: 10000,
      debtUsd: 7680,
      analysis,
      threshold: 1.15,
      address: VALID_ADDR,
      lang: 'en',
    });

    expect(en.hfBold).toBe('HF 1.12');
    expect(en.line1BeforeBold).toBe('');
    expect(en.line1Plain).toBe('HF 1.12 · Base Morpho cbBTC/USDC (below 1.15)');
    expect(en.line2).toBe(`0xAb12${UNICODE_ELLIPSIS}9F3c · 10.7% drop buffer to liquidation`);
    expect(en.line2).not.toContain('\u2212');
    expect(en.line3).toBe(`Repay $1,749 USDC ${RIGHT_ARROW} HF 1.45 (41% less capital)`);
    expect(en.buttonLabel).toBe('Open in SuperGuard');
    assertNoForbiddenCopy(`${en.line1Plain}\n${en.line2}\n${en.line3 ?? ''}\n${en.buttonLabel}`);

    const ko = buildTelegramAlertPreview({
      market,
      collateralUsd: 10000,
      debtUsd: 7680,
      analysis,
      threshold: 1.15,
      address: '',
      lang: 'ko',
    });
    expect(ko.line1BeforeBold).toBe('');
    expect(ko.line1Plain).toBe('HF 1.12 · Base Morpho cbBTC/USDC (기준 1.15 아래)');
    expect(ko.line2).toBe(`0xAb12${UNICODE_ELLIPSIS}9F3c · 청산까지 하락 여유 10.7%`);
    expect(ko.line2).not.toContain('\u2212');
    expect(ko.line3).toBe(`USDC $1,749 상환 ${RIGHT_ARROW} HF 1.45 (필요 자본 41% 적음)`);
    expect(ko.buttonLabel).toBe('SuperGuard에서 열기');
    assertNoForbiddenCopy(`${ko.line1Plain}\n${ko.line2}\n${ko.line3 ?? ''}\n${ko.buttonLabel}`);
  });

  it('updates preview address, threshold, example HF, and repay amount interactively when user changes inputs', () => {
    const market = MARKET_BY_ID['tydro-kbtc-usdc'];
    const analysis = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 7200,
      volRegime: 'normal',
      targetHf: 1.45,
    });

    const initial = buildTelegramAlertPreview({
      market,
      collateralUsd: 10000,
      debtUsd: 7200,
      analysis,
      threshold: 1.15,
      address: '',
      lang: 'en',
    });
    expect(initial.line1Plain).toBe('HF 1.12 · Ink Tydro kBTC/USDC (below 1.15)');
    expect(initial.line2).toContain(SAMPLE_TRUNCATED_ADDRESS);
    expect(initial.line3).toBe(`Repay $1,639 USDC ${RIGHT_ARROW} HF 1.45 (40% less capital)`);

    // User enters a valid 0x address and selects HF 1.07 chip -> preview updates immediately
    const updated = buildTelegramAlertPreview({
      market,
      collateralUsd: 10000,
      debtUsd: 7200,
      analysis,
      threshold: 1.07,
      address: OTHER_ADDR,
      lang: 'en',
    });
    expect(updated.line1Plain).toBe('HF 1.04 · Ink Tydro kBTC/USDC (below 1.07)');
    expect(updated.line2).toContain(`0x9988${UNICODE_ELLIPSIS}2233`);
    expect(updated.line2).toBe(`0x9988${UNICODE_ELLIPSIS}2233 · 3.8% drop buffer to liquidation`);
    expect(updated.line3).toBe(`Repay $2,036 USDC ${RIGHT_ARROW} HF 1.45 (40% less capital)`);
    expect(updated.line3).not.toBe(initial.line3);
  });

  it('omits the 3rd defense line cleanly when debt is zero (repay <= 0)', () => {
    const market = MARKET_BY_ID['tydro-kbtc-usdc'];
    const analysis = analyzePosition({
      market,
      collateralUsd: 10000,
      debtUsd: 0,
      volRegime: 'normal',
      targetHf: 1.45,
    });
    const preview = buildTelegramAlertPreview({
      market,
      collateralUsd: 10000,
      debtUsd: 0,
      analysis,
      threshold: 1.25,
      address: '',
      lang: 'en',
    });
    expect(preview.line3).toBeNull();
  });
});

describe('Telegram deep-link parser security, strict alertAt, and return strip', () => {
  it('parses valid ?source=tg-alert link, restores calculator state, and formats EN/KO strip', () => {
    const search =
      '?chain=base&market=morpho-cbbtc-usdc&collateral=10000&debt=7680&targetHf=1.45&source=tg-alert&alertHf=1.12&alertAt=14:05&utm_source=tg_alert&utm_medium=urgent&utm_campaign=hf_loop';

    const { appState, deepLink } = resolveInitialStateFromSearch(search);
    expect(deepLink.status).toBe('valid');
    expect(appState.marketId).toBe('morpho-cbbtc-usdc');
    expect(appState.collateralUsd).toBe(10000);
    expect(appState.debtUsd).toBe(7680);
    expect(appState.targetHf).toBe(1.45);

    if (deepLink.status !== 'valid') return;

    const enSame = formatDeepLinkStripText({
      deepLink,
      currentHf: 1.11979,
      lang: 'en',
    });
    expect(enSame).toBe(
      'Opened from your Telegram alert · Alert HF 1.12 at 14:05 UTC · Values pre-filled from alert',
    );
    assertNoForbiddenCopy(enSame);

    const enChanged = formatDeepLinkStripText({
      deepLink,
      currentHf: 1.45,
      lang: 'en',
    });
    expect(enChanged).toBe(
      'Opened from your Telegram alert · Alert HF 1.12 at 14:05 UTC · Values pre-filled from alert · now 1.45',
    );

    const koSame = formatDeepLinkStripText({
      deepLink,
      currentHf: 1.12,
      lang: 'ko',
    });
    expect(koSame).toBe(
      '텔레그램 경보에서 열었어요 · 경보 당시 HF 1.12 (14:05 UTC) · 알림 시점 값으로 채워졌어요',
    );
    assertNoForbiddenCopy(koSame);

    const koChanged = formatDeepLinkStripText({
      deepLink,
      currentHf: 1.45,
      lang: 'ko',
    });
    expect(koChanged).toBe(
      '텔레그램 경보에서 열었어요 · 경보 당시 HF 1.12 (14:05 UTC) · 알림 시점 값으로 채워졌어요 · 현재 1.45',
    );
  });

  it('rejects sensitive/signing params, out-of-range alertAt (99:99, 24:00), and XSS payloads', () => {
    const baseValid =
      '?chain=base&market=morpho-cbbtc-usdc&collateral=10000&debt=7680&targetHf=1.45&source=tg-alert&alertHf=1.12';

    // Sensitive/signing parameters (case-insensitive)
    for (const badParam of [
      'privateKey=0xdeadbeef',
      'PRIVKEY=abc',
      'mnemonic=word1+word2',
      'seed=1234',
      'sign=true',
      'calldata=0x1234',
      'tx=0xabcd',
      'token=bot123456',
    ]) {
      const parsed = parseTelegramDeepLink(`${baseValid}&${badParam}`);
      expect(parsed.status).toBe('invalid');
    }

    // Strict alertAt 00:00..23:59 validation
    expect(parseTelegramDeepLink(`${baseValid}&alertAt=00:00`).status).toBe('valid');
    expect(parseTelegramDeepLink(`${baseValid}&alertAt=23:59`).status).toBe('valid');
    expect(parseTelegramDeepLink(`${baseValid}&alertAt=99:99`).status).toBe('invalid');
    expect(parseTelegramDeepLink(`${baseValid}&alertAt=24:00`).status).toBe('invalid');
    expect(parseTelegramDeepLink(`${baseValid}&alertAt=14:60`).status).toBe('invalid');

    // XSS payloads rejected
    expect(
      parseTelegramDeepLink(`${baseValid}&alertAt=${encodeURIComponent('<script>alert(1)</script>')}`)
        .status,
    ).toBe('invalid');
    expect(
      parseTelegramDeepLink(
        `${baseValid}&utm_campaign=${encodeURIComponent('<script>alert(1)</script>')}`,
      ).status,
    ).toBe('invalid');
  });

  it('flags broken, mismatched, or unsupported ?source=tg-alert links and falls back cleanly', () => {
    const cases = [
      '?source=tg-alert&chain=arbitrum&market=morpho-cbbtc-usdc&collateral=10000&debt=7680',
      '?source=tg-alert&chain=ink&market=morpho-cbbtc-usdc&collateral=10000&debt=7680',
      '?source=tg-alert&chain=base&market=morpho-unknown&collateral=10000&debt=7680',
      '?source=tg-alert&chain=base&market=morpho-cbbtc-usdc&collateral=-10&debt=7680',
      '?source=tg-alert&chain=base&market=morpho-cbbtc-usdc&collateral=10000&debt=abc',
    ];

    for (const q of cases) {
      const parsed = parseTelegramDeepLink(q);
      expect(parsed.status).toBe('invalid');
      const { appState } = resolveInitialStateFromSearch(q);
      expect(appState).toEqual(DEFAULT_STATE);
    }

    expect(
      formatDeepLinkStripText({
        deepLink: { status: 'invalid' },
        currentHf: 1.21,
        lang: 'en',
      }),
    ).toBe('This alert link is out of date. Enter your position again.');

    expect(
      formatDeepLinkStripText({
        deepLink: { status: 'invalid' },
        currentHf: 1.21,
        lang: 'ko',
      }),
    ).toBe('만료되었거나 잘못된 경보 링크예요. 포지션을 다시 입력해 주세요.');
  });

  it('passes zero-forbidden-word, zero-emoji, and zero-em/en-dash hygiene on all Stage 2 EN/KO UI copy', () => {
    for (const lang of ['en', 'ko'] as const) {
      const c = getCopy(lang);
      const strings = [
        c.tgCardTitle,
        c.tgCardDesc,
        c.tgPreviewBadge,
        c.tgAddressLabel,
        c.tgAddressPlaceholder,
        c.tgAddressInvalidError,
        c.tgThresholdLabel,
        c.tgAlreadyBelowLabel,
        c.tgPreviewHeaderMeta,
        c.tgPreviewCaption,
        c.tgCopyCommandBtn,
        c.tgCopiedBtn,
        c.tgOpenBotLink('SuperGuardAlertBot'),
        c.tgCardFooter,
        c.tgDismissStripLabel,
      ];
      for (const s of strings) {
        assertNoForbiddenCopy(s);
      }
    }
  });
});
