import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { CopySet } from '../lib/i18n';
import type { MarketConfig } from '../lib/markets';
import type { PositionAnalysis } from '../lib/math';
import {
  buildTelegramAlertPreview,
  buildWatchCommand,
  getAlertThresholdsForMarket,
  getDefaultAlertThreshold,
  isAlreadyBelowThreshold,
  isValidPublicAddress,
  normalizeBotHandle,
} from '../lib/telegramAlert';
import type { Lang } from '../lib/urlState';
import { BellIcon, CheckIcon, CopyIcon, PaperPlaneIcon } from './Icons';

interface TelegramAlertCardProps {
  market: MarketConfig;
  collateralUsd: number;
  debtUsd: number;
  analysis: PositionAnalysis;
  lang: Lang;
  copy: CopySet;
  /** Optional override for deterministic testing; defaults to VITE_SUPERGUARD_TG_BOT. */
  botHandleOverride?: string;
}

function copyTextViaTextareaFallback(text: string): boolean {
  try {
    const temp = document.createElement('textarea');
    temp.value = text;
    temp.setAttribute('readonly', '');
    temp.style.position = 'fixed';
    temp.style.left = '-9999px';
    temp.style.opacity = '0';
    document.body.appendChild(temp);
    temp.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(temp);
    return ok;
  } catch {
    return false;
  }
}

export function TelegramAlertCard({
  market,
  collateralUsd,
  debtUsd,
  analysis,
  lang,
  copy,
  botHandleOverride,
}: TelegramAlertCardProps) {
  const botHandle = useMemo(
    () =>
      normalizeBotHandle(
        botHandleOverride !== undefined
          ? botHandleOverride
          : import.meta.env.VITE_SUPERGUARD_TG_BOT,
      ),
    [botHandleOverride],
  );
  const isLive = botHandle !== null;

  const chips = useMemo(() => getAlertThresholdsForMarket(market), [market]);
  const [address, setAddress] = useState('');
  const [selectedThreshold, setSelectedThreshold] = useState<number>(() =>
    getDefaultAlertThreshold(market, analysis.hf),
  );
  const [copied, setCopied] = useState(false);
  const [attemptedCopyInvalid, setAttemptedCopyInvalid] = useState(false);
  const copyTimerRef = useRef<number | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const prevMarketIdRef = useRef(market.id);

  // Sync threshold chip when switching market or when current chip does not belong to market profile.
  useEffect(() => {
    if (prevMarketIdRef.current !== market.id || !chips.includes(selectedThreshold)) {
      prevMarketIdRef.current = market.id;
      setSelectedThreshold(getDefaultAlertThreshold(market, analysis.hf));
    }
  }, [market, analysis.hf, chips, selectedThreshold]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const trimmedAddress = address.trim();
  const hasAddress = trimmedAddress.length > 0;
  const addressValid = isValidPublicAddress(trimmedAddress);
  const showAddressError = (hasAddress && !addressValid) || (attemptedCopyInvalid && !addressValid);
  const selectedAlreadyBelow = isAlreadyBelowThreshold(analysis.hf, selectedThreshold);

  const preview = useMemo(
    () =>
      buildTelegramAlertPreview({
        market,
        collateralUsd,
        debtUsd,
        analysis,
        threshold: selectedThreshold,
        address: trimmedAddress,
        lang,
      }),
    [market, collateralUsd, debtUsd, analysis, selectedThreshold, trimmedAddress, lang],
  );

  const watchCommandDisplay = useMemo(
    () =>
      buildWatchCommand({
        address: trimmedAddress,
        market,
        threshold: selectedThreshold,
        truncateAddressForDisplay: true,
      }),
    [trimmedAddress, market, selectedThreshold],
  );

  const watchCommandFull = useMemo(
    () =>
      buildWatchCommand({
        address: trimmedAddress,
        market,
        threshold: selectedThreshold,
        truncateAddressForDisplay: false,
      }),
    [trimmedAddress, market, selectedThreshold],
  );

  const handleCopyCommand = useCallback(async () => {
    if (!addressValid) {
      setAttemptedCopyInvalid(true);
      inputRef.current?.focus();
      return;
    }

    setAttemptedCopyInvalid(false);
    let succeeded = false;
    if (navigator.clipboard && navigator.clipboard.writeText) {
      try {
        await navigator.clipboard.writeText(watchCommandFull);
        succeeded = true;
      } catch {
        succeeded = copyTextViaTextareaFallback(watchCommandFull);
      }
    } else {
      succeeded = copyTextViaTextareaFallback(watchCommandFull);
    }

    if (succeeded) {
      setCopied(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopied(false);
        copyTimerRef.current = null;
      }, 1500);
    }
  }, [addressValid, watchCommandFull]);

  return (
    <section
      id="telegram-alert-card"
      aria-label={copy.tgCardTitle}
      className="space-y-4 rounded-[20px] border border-[#E5E8EB] bg-white p-4 sm:p-6"
    >
      {/* Header + Optional Preview Chip */}
      <div className="space-y-1">
        <div className="flex flex-wrap items-center gap-1.5 sm:gap-2">
          <BellIcon className="h-4 w-4 shrink-0 text-[#6B7684]" />
          <h2 className="break-keep text-[14.5px] font-semibold tracking-[-0.01em] text-[#191F28] sm:text-[15.5px]">
            {copy.tgCardTitle}
          </h2>
          {!isLive && (
            <span
              id="tg-preview-chip"
              className="inline-flex shrink-0 items-center rounded-full border border-[#E5E8EB] bg-[#F2F4F6] px-2 py-0.5 text-[11px] font-medium text-[#6B7684]"
            >
              {copy.tgPreviewBadge}
            </span>
          )}
        </div>
        <p className="break-keep text-[13px] leading-relaxed text-[#6B7684]">{copy.tgCardDesc}</p>
      </div>

      {/* Input 1: Public Address */}
      <div className="space-y-1.5">
        <label
          htmlFor="tg-wallet-address"
          className="block break-keep text-[12.5px] font-semibold text-[#6B7684]"
        >
          {copy.tgAddressLabel}
        </label>
        <input
          ref={inputRef}
          id="tg-wallet-address"
          type="text"
          spellCheck={false}
          autoComplete="off"
          value={address}
          onChange={(e) => {
            setAddress(e.target.value);
            if (attemptedCopyInvalid) {
              setAttemptedCopyInvalid(false);
            }
          }}
          placeholder={copy.tgAddressPlaceholder}
          aria-invalid={showAddressError}
          aria-describedby={showAddressError ? 'tg-address-error' : undefined}
          className={`h-11 w-full rounded-xl border bg-white px-3.5 font-mono-code text-[13px] text-[#191F28] placeholder:font-sans placeholder:text-[#9AA3AF] transition-all focus:ring-4 focus:outline-none ${
            showAddressError
              ? 'border-[#C4262D] focus:border-[#C4262D] focus:ring-[#C4262D]/10'
              : 'border-[#E5E8EB] focus:border-[#3A4BE0] focus:ring-[#3A4BE0]/10'
          }`}
        />
        {showAddressError && (
          <p
            id="tg-address-error"
            role="alert"
            className="break-keep text-[12.5px] font-medium text-[#C4262D]"
          >
            {copy.tgAddressInvalidError}
          </p>
        )}
      </div>

      {/* Input 2: 3 Alert Threshold Chips (Segmented Pill Track matching Target HF / 16:9) */}
      <div className="space-y-2">
        <div className="flex items-center justify-between gap-2">
          <span className="break-keep text-[12.5px] font-semibold text-[#6B7684]">
            {copy.tgThresholdLabel}
          </span>
          {selectedAlreadyBelow && (
            <span
              id="tg-already-below"
              className="break-keep text-[12px] font-medium text-[#6B7684]"
            >
              {copy.tgAlreadyBelowLabel}
            </span>
          )}
        </div>
        <div
          role="group"
          aria-label={copy.tgThresholdLabel}
          className="grid grid-cols-3 gap-1 rounded-xl border border-[#E5E8EB] bg-[#F2F4F6] p-1"
        >
          {chips.map((chip) => {
            const active = chip === selectedThreshold;
            const chipBelow = isAlreadyBelowThreshold(analysis.hf, chip);
            const chipText = chip.toFixed(2);
            return (
              <button
                key={chip}
                type="button"
                id={`tg-chip-${chipText.replace('.', '-')}`}
                aria-pressed={active}
                onClick={() => setSelectedThreshold(chip)}
                className={`flex min-h-[44px] flex-col items-center justify-center rounded-lg px-2 py-1.5 text-center transition-all ${
                  active
                    ? 'bg-white text-[#191F28] shadow-xs'
                    : 'text-[#6B7684] hover:text-[#191F28]'
                }`}
              >
                <span className="text-[13px] font-semibold leading-tight tabular-nums">
                  HF {chipText}
                </span>
                {chipBelow && (
                  <span className="mt-0.5 break-keep text-[10.5px] font-medium leading-none text-[#8B95A1]">
                    {copy.tgAlreadyBelowLabel}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </div>

      {/* Preview Mode vs Live Mode */}
      {!isLive ? (
        <div className="space-y-2.5">
          {/* Phone-Notification Preview Card */}
          <div
            id="tg-phone-preview"
            aria-label={copy.tgPreviewBadge}
            className="rounded-2xl border border-[#E5E8EB] bg-[#F8F9FB] p-3.5"
          >
            <div className="mb-2 flex items-center gap-1.5 text-[11.5px] font-medium text-[#6B7684]">
              <PaperPlaneIcon className="h-3.5 w-3.5 shrink-0 text-[#6B7684]" />
              <span>{copy.tgPreviewHeaderMeta}</span>
            </div>

            <div className="rounded-xl border border-[#E5E8EB] bg-white p-3.5 shadow-2xs">
              <div className="space-y-1 break-keep text-[13px] leading-[1.45] text-[#191F28] tabular-nums">
                <p>
                  {preview.line1BeforeBold}
                  <strong className="font-bold text-[#191F28]">{preview.hfBold}</strong>
                  {preview.line1AfterBold}
                </p>
                <p className="text-[#4B5563]">{preview.line2}</p>
                {preview.line3 && <p className="text-[#4B5563]">{preview.line3}</p>}
              </div>

              <div className="mt-3 flex w-full items-center justify-center rounded-lg border border-[#E5E8EB] bg-[#F8F9FB] px-3 py-2 text-[12.5px] font-semibold text-[#3A4BE0]">
                {preview.buttonLabel}
              </div>
            </div>
          </div>

          <p className="break-keep text-[12.5px] leading-snug text-[#6B7684]">
            {copy.tgPreviewCaption}
          </p>
        </div>
      ) : (
        <div id="tg-live-panel" className="space-y-3">
          <div
            id="tg-watch-command-preview"
            className="rounded-xl border border-[#E5E8EB] bg-[#F8F9FB] px-3.5 py-2.5 font-mono-code text-[12.5px] leading-relaxed text-[#191F28] break-all tabular-nums"
          >
            {watchCommandDisplay}
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3">
            <button
              type="button"
              id="tg-copy-watch-btn"
              onClick={handleCopyCommand}
              className="inline-flex h-10 items-center justify-center gap-1.5 rounded-xl border border-[#D0D5DD] bg-white px-4 text-[13.5px] font-semibold text-[#191F28] transition-colors hover:bg-[#F8F9FB] active:scale-[0.99]"
            >
              {copied ? (
                <>
                  <CheckIcon className="h-4 w-4 text-[#087A52]" />
                  <span>{copy.tgCopiedBtn}</span>
                </>
              ) : (
                <>
                  <CopyIcon className="h-4 w-4 text-[#6B7684]" />
                  <span>{copy.tgCopyCommandBtn}</span>
                </>
              )}
            </button>

            <a
              id="tg-open-bot-link"
              href={`https://t.me/${botHandle}`}
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex items-center text-[13.5px] font-semibold text-[#3A4BE0] transition-colors hover:text-[#2F3FC9] hover:underline"
            >
              {copy.tgOpenBotLink(botHandle)}
            </a>
          </div>
        </div>
      )}

      {/* Bottom Gray 1-Line Footer */}
      <p className="break-keep border-t border-[#F2F4F6] pt-3 text-[12px] leading-relaxed text-[#6B7684]">
        {copy.tgCardFooter}
      </p>
    </section>
  );
}
