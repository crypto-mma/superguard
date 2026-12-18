import type { CopySet } from '../lib/i18n';
import type { MarketConfig, VolRegime } from '../lib/markets';
import {
  formatHf,
  formatPct,
  formatProbPct,
  type PositionAnalysis,
  type RiskTier,
} from '../lib/math';
import {
  LIGHT_TIER_THEME,
  buildRulerSegments,
  computeMarkerPct,
} from './riskStyles';

interface RiskCardProps {
  market: MarketConfig;
  volRegime: VolRegime;
  analysis: PositionAnalysis;
  copy: CopySet;
}

const TRACK_LIGHT_BG: Record<RiskTier, string> = {
  critical: 'rgba(196, 38, 45, 0.22)',
  high: 'rgba(196, 38, 45, 0.11)',
  moderate: 'rgba(154, 82, 0, 0.15)',
  low: 'rgba(8, 122, 82, 0.15)',
};

export function RiskCard({ market, volRegime, analysis, copy }: RiskCardProps) {
  const verdictTheme = LIGHT_TIER_THEME[analysis.riskTier];
  const tier5dTheme = LIGHT_TIER_THEME[analysis.riskTier5d];
  const tier20dTheme = LIGHT_TIER_THEME[analysis.riskTier20d];

  const segments = buildRulerSegments(analysis.targetHf, market.isEMode);
  const markerPct = computeMarkerPct(analysis.hf, analysis.targetHf, analysis.isZeroDebt);

  const hfDisplay = formatHf(analysis.hf);
  const p5dDisplay = formatProbPct(analysis.p5d, analysis.isZeroDebt);
  const p20dDisplay = formatProbPct(analysis.p20d, analysis.isZeroDebt);
  const bufferDisplay = formatPct(analysis.dLiq, 1);
  const sigmaPct = Math.round(analysis.sigmaAnn * 100);
  const verdict = copy.verdictParts({
    hfText: hfDisplay,
    p20dText: p20dDisplay,
    tier: analysis.riskTier,
    isZeroDebt: analysis.isZeroDebt,
    isLiquidatable: analysis.isLiquidatable,
  });
  const volAssumptionText = copy.volAssumptionLine(volRegime, market.isCorrelated, sigmaPct);
  const bufferPillText = analysis.isZeroDebt
    ? copy.zeroDebtBufferText
    : analysis.isLiquidatable
      ? copy.liquidatableBufferText
      : copy.dropBufferText(bufferDisplay);

  // Align the drop buffer pill inside card bounds so it never overflows 390px viewports
  const pillAlignClass =
    markerPct < 28
      ? 'left-0 translate-x-0'
      : markerPct > 72
        ? 'right-0 translate-x-0'
        : '-translate-x-1/2';
  const pillLeftStyle =
    markerPct >= 28 && markerPct <= 72 ? { left: `${markerPct}%` } : undefined;

  return (
    <section
      aria-label="Liquidation risk summary"
      className="rounded-[20px] border border-[#E5E8EB] bg-white p-4 sm:p-6"
    >
      {/* Verdict Headline + Volatility Assumption Line */}
      <div className="mb-6 space-y-1.5">
        <h1 className="text-[18px] font-semibold leading-snug tracking-[-0.015em] text-[#191F28] tabular-nums">
          {verdict.lead}{' '}
          <span style={{ color: verdictTheme.text }}>{verdict.tierSuffix}</span>
        </h1>
        <p className="text-[13px] font-medium text-[#6B7684] tabular-nums">
          {volAssumptionText}
        </p>
      </div>

      {/* Signature Horizontal Health Factor Ruler */}
      <div className="mb-6">
        <div className="mb-2 flex items-center justify-between text-[12px] font-medium text-[#6B7684] tabular-nums">
          <span>{copy.liquidationLabel}</span>
          <span>{copy.targetLabel(analysis.targetHf.toFixed(2))}</span>
        </div>

        <div className="relative">
          <div className="relative flex h-4 overflow-hidden rounded-full border border-[#E5E8EB]">
            {segments.map((seg, index) => (
              <div
                key={`${seg.tier}-${index}`}
                className={`h-full ${
                  index < segments.length - 1 ? 'border-r border-white' : ''
                }`}
                style={{
                  width: `${seg.widthPct}%`,
                  backgroundColor: TRACK_LIGHT_BG[seg.tier],
                }}
                title={copy.riskTierWord[seg.tier]}
              />
            ))}
          </div>

          {/* Target HF Dashed Vertical Marker */}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute -top-0.5 right-0 -bottom-0.5 border-r-2 border-dashed border-[#454655]"
          />

          {/* Exact Marker Dot */}
          <div
            className="pointer-events-none absolute top-1/2 -translate-x-1/2 -translate-y-1/2 transition-all duration-200"
            style={{ left: `${markerPct}%` }}
          >
            <div className="h-4 w-4 rounded-full border-[3px] border-[#3A4BE0] bg-white shadow-xs" />
          </div>
        </div>

        {/* Buffer Callout Pill (clamped safely inside container) */}
        <div className="relative mt-2.5 h-7">
          <div
            className={`absolute top-0 whitespace-nowrap rounded-full border border-[#E5E8EB] bg-[#F2F4F6] px-2.5 py-0.5 text-[12px] font-medium text-[#191F28] tabular-nums transition-all duration-200 ${pillAlignClass}`}
            style={pillLeftStyle}
          >
            {bufferPillText}
          </div>
        </div>
      </div>

      {/* Two Side-by-Side Metric Tiles */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="rounded-xl border border-[#E5E8EB] bg-[#F8F9FB] p-4">
          <div className="mb-1.5 text-[13px] font-semibold text-[#6B7684]">
            {copy.risk5dTitle}
          </div>
          <div className="flex items-center justify-between gap-2">
            <span
              className="text-[28px] font-bold leading-tight tracking-[-0.02em] tabular-nums"
              style={{ color: tier5dTheme.text }}
            >
              {p5dDisplay}
            </span>
            <span
              className="rounded-full px-2.5 py-0.5 text-[12px] font-semibold"
              style={{
                backgroundColor: tier5dTheme.badgeBg,
                color: tier5dTheme.badgeText,
              }}
            >
              {copy.riskTierWord[analysis.riskTier5d]}
            </span>
          </div>
        </div>

        <div className="rounded-xl border border-[#E5E8EB] bg-[#F8F9FB] p-4">
          <div className="mb-1.5 text-[13px] font-semibold text-[#6B7684]">
            {copy.risk20dTitle}
          </div>
          <div className="flex items-center justify-between gap-2">
            <span
              className="text-[28px] font-bold leading-tight tracking-[-0.02em] tabular-nums"
              style={{ color: tier20dTheme.text }}
            >
              {p20dDisplay}
            </span>
            <span
              className="rounded-full px-2.5 py-0.5 text-[12px] font-semibold"
              style={{
                backgroundColor: tier20dTheme.badgeBg,
                color: tier20dTheme.badgeText,
              }}
            >
              {copy.riskTierWord[analysis.riskTier20d]}
            </span>
          </div>
        </div>
      </div>
    </section>
  );
}
