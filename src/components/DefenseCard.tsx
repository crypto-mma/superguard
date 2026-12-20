import { useState } from 'react';
import type { DefenseActionKind } from '../lib/defenseTx';
import type { CopySet } from '../lib/i18n';
import type { MarketConfig } from '../lib/markets';
import {
  formatPenaltyRate,
  formatUsd,
  type PositionAnalysis,
} from '../lib/math';
import { ChevronDownIcon } from './Icons';

interface DefenseCardProps {
  market: MarketConfig;
  debtUsd: number;
  analysis: PositionAnalysis;
  selectedAction: DefenseActionKind;
  copy: CopySet;
  onTargetHfChange: (targetHf: number) => void;
  onSelectAction: (action: DefenseActionKind) => void;
  onOpenPreview: () => void;
}

export function DefenseCard({
  market,
  debtUsd,
  analysis,
  selectedAction,
  copy,
  onTargetHfChange,
  onSelectAction,
  onOpenPreview,
}: DefenseCardProps) {
  const [disclosureOpen, setDisclosureOpen] = useState(false);

  const targetDisplay = analysis.targetHf.toFixed(2);
  const lessCapRounded = Math.round(analysis.lessCapPct);
  const repayBarPct =
    analysis.addCollateralUsd > 0
      ? Math.min(100, (analysis.repayUsd / analysis.addCollateralUsd) * 100)
      : 0;
  const addBarPct = analysis.addCollateralUsd > 0 ? 100 : 0;

  const penaltyRateText = formatPenaltyRate(market.penaltyRate);
  const penaltyPlainLine = copy.penaltyPlainLine(
    formatUsd(analysis.penaltyRefUsd),
    penaltyRateText,
  );
  const penaltyCalcLine =
    market.penaltyMechanism === 'aave-v3'
      ? copy.calcPenaltyAaveLine(
          penaltyRateText,
          formatUsd(analysis.penaltyRefUsd),
          formatUsd(debtUsd),
          market.isEMode,
        )
      : copy.calcPenaltyMorphoLine(
          penaltyRateText,
          formatUsd(analysis.penaltyRefUsd),
          formatUsd(debtUsd),
        );

  const ltPctText = `${Number.isInteger(market.lt * 100) ? market.lt * 100 : (market.lt * 100).toFixed(1)}%`;
  const maxLtvText = market.maxLtv !== undefined ? `${Math.round(market.maxLtv * 100)}%` : null;

  return (
    <section
      aria-label="Defense path comparison"
      className="space-y-5 rounded-[20px] border border-[#E5E8EB] bg-white p-4 sm:p-6"
    >
      {/* Header + Target HF selector when market supports multiple targets */}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-[18px] font-semibold tracking-[-0.01em] text-[#191F28] tabular-nums">
          {copy.twoWaysTitle(targetDisplay)}
        </h2>
        {market.targetHfOptions.length > 1 && (
          <div className="inline-flex items-center gap-2">
            <span className="text-[12px] font-semibold text-[#6B7684]">
              {copy.targetSelectorLabel}
            </span>
            <div
              role="group"
              aria-label={copy.targetSelectorLabel}
              className="inline-flex items-center rounded-lg border border-[#E5E8EB] bg-[#F2F4F6] p-0.5"
            >
              {market.targetHfOptions.map((opt) => {
                const active = opt === analysis.targetHf;
                return (
                  <button
                    key={opt}
                    type="button"
                    aria-pressed={active}
                    aria-label={`${copy.targetSelectorLabel} ${opt.toFixed(2)}`}
                    onClick={() => onTargetHfChange(opt)}
                    className={`rounded-md px-2.5 py-1 text-[12px] font-semibold tabular-nums transition-all ${
                      active
                        ? 'bg-white text-[#191F28] shadow-2xs'
                        : 'text-[#6B7684] hover:text-[#191F28]'
                    }`}
                  >
                    {opt.toFixed(2)}
                  </button>
                );
              })}
            </div>
          </div>
        )}
      </div>

      {analysis.isAtOrAboveTarget ? (
        <div className="rounded-xl border border-[#087A52]/20 bg-[#087A52]/5 px-3.5 py-2.5 text-[13px] font-medium text-[#087A52]">
          {copy.alreadyAboveTarget(targetDisplay)}
        </div>
      ) : (
        <>
          {/* Two Side-by-Side Selectable Comparison Option Cards */}
          <div
            role="radiogroup"
            aria-label={copy.twoWaysTitle(targetDisplay)}
            className="grid grid-cols-1 gap-3 sm:grid-cols-2"
          >
            {/* Option A: Repay Debt */}
            <button
              type="button"
              id="defense-option-repay"
              role="radio"
              aria-checked={selectedAction === 'repay'}
              onClick={() => onSelectAction('repay')}
              className={`flex flex-col justify-between rounded-xl bg-white p-4 text-left transition-all focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#3A4BE0] ${
                selectedAction === 'repay'
                  ? 'border-2 border-[#3A4BE0] shadow-2xs'
                  : 'border border-[#E5E8EB] hover:border-[#C5CCD6]'
              }`}
            >
              <div>
                <div className="mb-3 flex flex-wrap items-center justify-between gap-1.5">
                  <span className="text-[15px] font-semibold text-[#191F28]">
                    {copy.repayTitle}
                  </span>
                </div>
                <div className="mb-1 flex flex-wrap items-baseline gap-2">
                  <span className="text-[28px] font-bold leading-tight tracking-[-0.02em] text-[#191F28] tabular-nums">
                    {formatUsd(analysis.repayUsd)}
                  </span>
                  {lessCapRounded > 0 && (
                    <span className="rounded-full bg-[#3A4BE0]/10 px-2 py-0.5 text-[12px] font-semibold text-[#3A4BE0] tabular-nums">
                      {copy.lessCapitalBadge(lessCapRounded)}
                    </span>
                  )}
                </div>
              </div>
              <div className="mt-2 text-[13px] text-[#6B7684]">
                {copy.needsAsset(market.debtAsset)}
              </div>
            </button>

            {/* Option B: Add Collateral */}
            <button
              type="button"
              id="defense-option-add"
              role="radio"
              aria-checked={selectedAction === 'add_collateral'}
              onClick={() => onSelectAction('add_collateral')}
              className={`flex flex-col justify-between rounded-xl bg-white p-4 text-left transition-all focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#3A4BE0] ${
                selectedAction === 'add_collateral'
                  ? 'border-2 border-[#3A4BE0] shadow-2xs'
                  : 'border border-[#E5E8EB] hover:border-[#C5CCD6]'
              }`}
            >
              <div>
                <div className="mb-3 flex items-center justify-between gap-2">
                  <span className="text-[15px] font-semibold text-[#191F28]">
                    {copy.addCollateralTitle}
                  </span>
                </div>
                <div className="mb-1 flex items-baseline gap-2">
                  <span className="text-[28px] font-bold leading-tight tracking-[-0.02em] text-[#191F28] tabular-nums">
                    {formatUsd(analysis.addCollateralUsd)}
                  </span>
                </div>
              </div>
              <div className="mt-2 text-[13px] text-[#6B7684]">
                {copy.needsAsset(market.collateralAsset)}
              </div>
            </button>
          </div>

          {/* Horizontal Two-Bar Length Comparison */}
          <div className="space-y-3 rounded-xl border border-[#E5E8EB] bg-[#F8F9FB] p-4">
            <div className="space-y-1.5">
              <div className="flex justify-between text-[12px] font-medium">
                <span className="text-[#191F28]">{copy.repayTitle}</span>
                <span className="text-[#191F28] tabular-nums">{formatUsd(analysis.repayUsd)}</span>
              </div>
              <div className="h-2.5 w-full overflow-hidden rounded-full bg-[#E5E8EB]">
                <div
                  className="h-full rounded-full bg-[#3A4BE0] transition-all duration-300"
                  style={{ width: `${repayBarPct}%` }}
                />
              </div>
            </div>

            <div className="space-y-1.5">
              <div className="flex justify-between text-[12px] font-medium">
                <span className="text-[#6B7684]">{copy.addCollateralTitle}</span>
                <span className="text-[#6B7684] tabular-nums">
                  {formatUsd(analysis.addCollateralUsd)}
                </span>
              </div>
              <div className="h-2.5 w-full overflow-hidden rounded-full bg-[#E5E8EB]">
                <div
                  className="h-full rounded-full bg-[#9AA3AF] transition-all duration-300"
                  style={{ width: `${addBarPct}%` }}
                />
              </div>
            </div>
          </div>

          {/* Optional Transaction Preview Outlined Secondary Button */}
          <div className="space-y-2 pt-0.5">
            <button
              type="button"
              id="preview-defense-tx-btn"
              onClick={onOpenPreview}
              className="inline-flex h-11 w-full items-center justify-center rounded-xl border-[1.5px] border-[#3A4BE0] bg-white px-4 text-[14px] font-semibold text-[#3A4BE0] tabular-nums transition-colors duration-150 hover:bg-[#3A4BE0]/5 active:scale-[0.995]"
            >
              {selectedAction === 'repay'
                ? copy.previewRepayBtn(formatUsd(analysis.repayUsd))
                : copy.previewTopUpBtn(formatUsd(analysis.addCollateralUsd))}
            </button>
            <p className="break-keep text-center text-[12.5px] leading-snug text-[#6B7684] sm:text-left">
              {copy.previewOptionalNote}
            </p>
          </div>
        </>
      )}

      {/* Plain Penalty Summary */}
      <div className="pt-0.5">
        <p className="break-keep text-[13px] leading-relaxed text-[#191F28] tabular-nums">
          {penaltyPlainLine}
        </p>
      </div>

      {/* Collapsed "How it's calculated" Disclosure */}
      <div className="border-t border-[#E5E8EB] pt-3">
        <button
          type="button"
          aria-expanded={disclosureOpen}
          onClick={() => setDisclosureOpen((prev) => !prev)}
          className="flex w-full items-center justify-between text-[13px] font-semibold text-[#6B7684] transition-colors hover:text-[#191F28]"
        >
          <span>{copy.howCalculated}</span>
          <ChevronDownIcon
            className={`h-4 w-4 transition-transform duration-200 ${
              disclosureOpen ? 'rotate-180' : ''
            }`}
          />
        </button>
        {disclosureOpen && (
          <div className="mt-3 space-y-1.5 text-[12px] leading-relaxed text-[#6B7684]">
            <p className="font-mono-code text-[11.5px] text-[#4B5563]">{copy.calcHfLine}</p>
            <p className="font-mono-code text-[11.5px] text-[#4B5563]">{copy.calcBufferLine}</p>
            <p>{copy.calcProbLine(Math.round(analysis.sigmaAnn * 100))}</p>
            <p>{copy.calcDefenseLine(ltPctText, targetDisplay)}</p>
            <p>{penaltyCalcLine}</p>
            <p>
              {copy.calcMarketParamsLine(
                market.thresholdLabel,
                ltPctText,
                maxLtvText,
                market.penaltyBadgeEn ? `~1% (E-Mode)` : `~${penaltyRateText}`,
              )}
            </p>
          </div>
        )}
      </div>
    </section>
  );
}
