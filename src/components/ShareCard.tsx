import { forwardRef } from 'react';
import type { CopySet } from '../lib/i18n';
import { SNAPSHOT_DATE, type MarketConfig, type VolRegime } from '../lib/markets';
import {
  formatHf,
  formatPct,
  formatProbPct,
  formatUsd,
  type PositionAnalysis,
  type RiskTier,
} from '../lib/math';
import type { AspectRatio } from '../lib/urlState';
import {
  DARK_TIER_THEME,
  buildRulerSegments,
  computeMarkerPct,
} from './riskStyles';

interface ShareCardProps {
  market: MarketConfig;
  volRegime: VolRegime;
  analysis: PositionAnalysis;
  ratio: AspectRatio;
  copy: CopySet;
}

const TRACK_DARK_BG: Record<RiskTier, string> = {
  critical: 'rgba(242, 85, 90, 0.58)',
  high: 'rgba(245, 118, 72, 0.44)',
  moderate: 'rgba(245, 175, 48, 0.44)',
  low: 'rgba(61, 214, 140, 0.42)',
};

export const ShareCard = forwardRef<HTMLDivElement, ShareCardProps>(
  function ShareCard({ market, volRegime, analysis, ratio, copy }, ref) {
    const isPortrait = ratio === '4:5';
    const width = isPortrait ? 1080 : 1200;
    const height = isPortrait ? 1350 : 675;

    const tierTheme = DARK_TIER_THEME[analysis.riskTier];
    const tier5dTheme = DARK_TIER_THEME[analysis.riskTier5d];
    const tier20dTheme = DARK_TIER_THEME[analysis.riskTier20d];

    const segments = buildRulerSegments(analysis.targetHf, market.isEMode);
    const markerPct = computeMarkerPct(analysis.hf, analysis.targetHf, analysis.isZeroDebt);

    const hfDisplay = formatHf(analysis.hf);
    const p5dDisplay = formatProbPct(analysis.p5d, analysis.isZeroDebt);
    const p20dDisplay = formatProbPct(analysis.p20d, analysis.isZeroDebt);
    const bufferDisplay = formatPct(analysis.dLiq, 1);
    const targetDisplay = analysis.targetHf.toFixed(2);
    const lessCapRounded = Math.round(analysis.lessCapPct);
    const sigmaPct = Math.round(analysis.sigmaAnn * 100);

    const verdict = copy.verdictParts({
      hfText: hfDisplay,
      p20dText: p20dDisplay,
      tier: analysis.riskTier,
      isZeroDebt: analysis.isZeroDebt,
      isLiquidatable: analysis.isLiquidatable,
    });
    const volChipText = copy.cardVolChip(volRegime, market.isCorrelated, sigmaPct);
    const hfMarkerText = analysis.isZeroDebt ? 'HF Safe' : `HF ${hfDisplay}`;

    const repayBarPct =
      analysis.addCollateralUsd > 0
        ? Math.min(100, (analysis.repayUsd / analysis.addCollateralUsd) * 100)
        : 0;
    const addBarPct = analysis.addCollateralUsd > 0 ? 100 : 0;

    // Clamp marker label horizontally so it stays cleanly inside the ruler bounds
    const markerLabelStyle: React.CSSProperties =
      markerPct < 16
        ? { left: '0%', transform: 'translateX(0)' }
        : markerPct > 84
          ? { right: '0%', transform: 'translateX(0)' }
          : { left: `${markerPct}%`, transform: 'translateX(-50%)' };

    const chipStyle: React.CSSProperties = {
      fontSize: isPortrait ? '22px' : '20px',
      fontWeight: 600,
      color: '#D0D5DD',
      backgroundColor: '#171A21',
      border: '1px solid #262B36',
      borderRadius: '9999px',
      padding: isPortrait ? '8px 18px' : '6px 16px',
      lineHeight: 1.2,
      whiteSpace: 'nowrap',
    };

    return (
      <div
        ref={ref}
        data-share-card={ratio}
        style={{
          width: `${width}px`,
          height: `${height}px`,
          backgroundColor: '#0F1115',
          color: '#F5F7FA',
          fontFamily: '"Pretendard", -apple-system, BlinkMacSystemFont, sans-serif',
          fontVariantNumeric: 'tabular-nums',
          padding: isPortrait ? '52px 56px 46px' : '36px 44px 32px',
          boxSizing: 'border-box',
          display: 'flex',
          flexDirection: 'column',
          justifyContent: 'space-between',
        }}
      >
        {/* Top Section: HF Trap Verdict Headline + Protocol/Market/HF/Volatility Chips */}
        <div style={{ display: 'flex', flexDirection: 'column', gap: isPortrait ? '20px' : '14px' }}>
          <div
            style={{
              fontSize: isPortrait ? '46px' : '31px',
              fontWeight: 700,
              lineHeight: isPortrait ? 1.22 : 1.22,
              letterSpacing: '-0.025em',
              color: '#F5F7FA',
            }}
          >
            {verdict.lead}{' '}
            <span style={{ color: tierTheme.text }}>{verdict.tierSuffix}</span>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: '12px', flexWrap: 'wrap' }}>
            <span style={chipStyle}>
              {market.chainName} {market.protocolName}
            </span>
            <span style={chipStyle}>{market.pairLabel}</span>
            <span
              style={{
                ...chipStyle,
                fontWeight: 700,
                color: tierTheme.text,
              }}
            >
              {hfMarkerText}
            </span>
            <span style={chipStyle}>{volChipText}</span>
          </div>
        </div>

        {/* Middle Content: 2 Columns on 16:9, Stacked on 4:5 */}
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: isPortrait ? '1fr' : '1fr 1fr',
            gap: isPortrait ? '24px' : '22px',
            flex: 1,
            marginTop: isPortrait ? '28px' : '20px',
            marginBottom: isPortrait ? '24px' : '20px',
          }}
        >
          {/* Panel 1: HF Ruler + 5d/20d Liquidation Risk */}
          <div
            style={{
              backgroundColor: '#171A21',
              border: '1px solid #262B36',
              borderRadius: '24px',
              padding: isPortrait ? '34px 38px' : '24px 26px',
              display: 'flex',
              flexDirection: 'column',
              justifyContent: 'space-between',
              gap: isPortrait ? '26px' : '18px',
            }}
          >
            <div>
              {/* Current HF Label Positioned Above Marker */}
              <div
                style={{
                  position: 'relative',
                  height: isPortrait ? '34px' : '28px',
                  marginBottom: '8px',
                }}
              >
                <span
                  style={{
                    position: 'absolute',
                    top: 0,
                    fontSize: isPortrait ? '24px' : '20px',
                    fontWeight: 700,
                    color: '#F5F7FA',
                    whiteSpace: 'nowrap',
                    lineHeight: 1.2,
                    ...markerLabelStyle,
                  }}
                >
                  {hfMarkerText}
                </span>
              </div>

              {/* 4-Tier Brightened HF Ruler Track + Marker Dot */}
              <div style={{ position: 'relative' }}>
                <div
                  style={{
                    display: 'flex',
                    height: isPortrait ? '30px' : '24px',
                    borderRadius: '9999px',
                    overflow: 'hidden',
                    border: '1px solid #343B4B',
                  }}
                >
                  {segments.map((seg, i) => (
                    <div
                      key={`${seg.tier}-${i}`}
                      style={{
                        width: `${seg.widthPct}%`,
                        height: '100%',
                        backgroundColor: TRACK_DARK_BG[seg.tier],
                        borderRight: i < segments.length - 1 ? '2px solid #0F1115' : 'none',
                      }}
                    />
                  ))}
                </div>
                <div
                  style={{
                    position: 'absolute',
                    top: '50%',
                    left: `${markerPct}%`,
                    transform: 'translate(-50%, -50%)',
                    width: isPortrait ? '32px' : '26px',
                    height: isPortrait ? '32px' : '26px',
                    borderRadius: '9999px',
                    backgroundColor: '#FFFFFF',
                    border: '5px solid #5B6CF6',
                    boxShadow: '0 2px 10px rgba(0,0,0,0.5)',
                  }}
                />
              </div>

              {/* Scale Endpoints: 1.00 / Liquidation (left) and Target HF / Target (right) */}
              <div
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'flex-start',
                  marginTop: isPortrait ? '14px' : '10px',
                }}
              >
                <div style={{ display: 'flex', flexDirection: 'column', gap: '2px' }}>
                  <span
                    style={{
                      fontSize: isPortrait ? '22px' : '19px',
                      fontWeight: 700,
                      color: '#E4E7EC',
                      lineHeight: 1.2,
                    }}
                  >
                    1.00
                  </span>
                  <span
                    style={{
                      fontSize: isPortrait ? '20px' : '17px',
                      fontWeight: 500,
                      color: '#98A2B3',
                      lineHeight: 1.2,
                    }}
                  >
                    {copy.cardLiquidationWord}
                  </span>
                </div>

                <div
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    alignItems: 'flex-end',
                    gap: '2px',
                  }}
                >
                  <span
                    style={{
                      fontSize: isPortrait ? '22px' : '19px',
                      fontWeight: 700,
                      color: '#E4E7EC',
                      lineHeight: 1.2,
                    }}
                  >
                    {targetDisplay}
                  </span>
                  <span
                    style={{
                      fontSize: isPortrait ? '20px' : '17px',
                      fontWeight: 500,
                      color: '#98A2B3',
                      lineHeight: 1.2,
                    }}
                  >
                    {copy.cardTargetWord}
                  </span>
                </div>
              </div>

              {/* Drop Buffer Callout */}
              <div
                style={{
                  marginTop: isPortrait ? '18px' : '14px',
                  fontSize: isPortrait ? '28px' : '22px',
                  fontWeight: 600,
                  color: '#E4E7EC',
                }}
              >
                {copy.cardDropBuffer(bufferDisplay, analysis.isLiquidatable, analysis.isZeroDebt)}
              </div>
            </div>

            {/* 5-day / 20-day Risk Metric Tiles */}
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: '1fr 1fr',
                gap: isPortrait ? '20px' : '14px',
              }}
            >
              <div
                style={{
                  backgroundColor: '#0F1115',
                  border: '1px solid #262B36',
                  borderRadius: '18px',
                  padding: isPortrait ? '26px 28px' : '18px 20px',
                }}
              >
                <div
                  style={{
                    fontSize: isPortrait ? '24px' : '20px',
                    fontWeight: 500,
                    color: '#98A2B3',
                    marginBottom: '8px',
                  }}
                >
                  {copy.card5dLabel}
                </div>
                <div
                  style={{
                    fontSize: isPortrait ? '54px' : '40px',
                    fontWeight: 700,
                    lineHeight: 1.1,
                    letterSpacing: '-0.02em',
                    color: tier5dTheme.text,
                  }}
                >
                  {p5dDisplay}
                </div>
              </div>

              <div
                style={{
                  backgroundColor: '#0F1115',
                  border: '1px solid #262B36',
                  borderRadius: '18px',
                  padding: isPortrait ? '26px 28px' : '18px 20px',
                }}
              >
                <div
                  style={{
                    fontSize: isPortrait ? '24px' : '20px',
                    fontWeight: 500,
                    color: '#98A2B3',
                    marginBottom: '8px',
                  }}
                >
                  {copy.card20dLabel}
                </div>
                <div
                  style={{
                    fontSize: isPortrait ? '54px' : '40px',
                    fontWeight: 700,
                    lineHeight: 1.1,
                    letterSpacing: '-0.02em',
                    color: tier20dTheme.text,
                  }}
                >
                  {p20dDisplay}
                </div>
              </div>
            </div>
          </div>

          {/* Panel 2: Repay vs Add Collateral + Labeled Comparison Bars */}
          <div
            style={{
              backgroundColor: '#171A21',
              border: '1px solid #262B36',
              borderRadius: '24px',
              padding: isPortrait ? '34px 38px' : '24px 26px',
              display: 'flex',
              flexDirection: 'column',
              justifyContent: 'space-between',
              gap: isPortrait ? '24px' : '18px',
            }}
          >
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: '1fr 1fr',
                gap: isPortrait ? '20px' : '14px',
              }}
            >
              <div
                style={{
                  backgroundColor: '#12162A',
                  border: '2px solid #5B6CF6',
                  borderRadius: '18px',
                  padding: isPortrait ? '26px 28px' : '18px 20px',
                }}
              >
                <div
                  style={{
                    fontSize: isPortrait ? '24px' : '20px',
                    fontWeight: 600,
                    color: '#C7CEFF',
                    marginBottom: '8px',
                  }}
                >
                  {copy.cardRepayPrefix}
                </div>
                <div
                  style={{
                    fontSize: isPortrait ? '50px' : '38px',
                    fontWeight: 700,
                    lineHeight: 1.1,
                    letterSpacing: '-0.02em',
                    color: '#FFFFFF',
                  }}
                >
                  {formatUsd(analysis.repayUsd)}
                </div>
                <div
                  style={{
                    marginTop: '10px',
                    fontSize: isPortrait ? '22px' : '19px',
                    fontWeight: 500,
                    color: '#98A2B3',
                  }}
                >
                  {copy.needsAsset(market.debtAsset)}
                </div>
              </div>

              <div
                style={{
                  backgroundColor: '#0F1115',
                  border: '1px solid #262B36',
                  borderRadius: '18px',
                  padding: isPortrait ? '26px 28px' : '18px 20px',
                }}
              >
                <div
                  style={{
                    fontSize: isPortrait ? '24px' : '20px',
                    fontWeight: 600,
                    color: '#98A2B3',
                    marginBottom: '8px',
                  }}
                >
                  {copy.cardAddPrefix}
                </div>
                <div
                  style={{
                    fontSize: isPortrait ? '50px' : '38px',
                    fontWeight: 700,
                    lineHeight: 1.1,
                    letterSpacing: '-0.02em',
                    color: '#E4E7EC',
                  }}
                >
                  {formatUsd(analysis.addCollateralUsd)}
                </div>
                <div
                  style={{
                    marginTop: '10px',
                    fontSize: isPortrait ? '22px' : '19px',
                    fontWeight: 500,
                    color: '#98A2B3',
                  }}
                >
                  {copy.needsAsset(market.collateralAsset)}
                </div>
              </div>
            </div>

            {/* Labeled Length Comparison Bars (shared 1fr track column preserves 1:1 visual scale) */}
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: '1fr auto',
                alignItems: 'center',
                columnGap: isPortrait ? '20px' : '14px',
                rowGap: isPortrait ? '16px' : '12px',
              }}
            >
              <div
                style={{
                  height: isPortrait ? '22px' : '16px',
                  width: '100%',
                  borderRadius: '9999px',
                  backgroundColor: '#262B36',
                  overflow: 'hidden',
                }}
              >
                <div
                  style={{
                    height: '100%',
                    width: `${repayBarPct}%`,
                    borderRadius: '9999px',
                    backgroundColor: '#5B6CF6',
                  }}
                />
              </div>
              <span
                style={{
                  fontSize: isPortrait ? '22px' : '18px',
                  fontWeight: 600,
                  color: '#E4E7EC',
                  whiteSpace: 'nowrap',
                  textAlign: 'right',
                }}
              >
                {copy.cardRepayPrefix} {formatUsd(analysis.repayUsd)}
              </span>

              <div
                style={{
                  height: isPortrait ? '22px' : '16px',
                  width: '100%',
                  borderRadius: '9999px',
                  backgroundColor: '#262B36',
                  overflow: 'hidden',
                }}
              >
                <div
                  style={{
                    height: '100%',
                    width: `${addBarPct}%`,
                    borderRadius: '9999px',
                    backgroundColor: '#667085',
                  }}
                />
              </div>
              <span
                style={{
                  fontSize: isPortrait ? '22px' : '18px',
                  fontWeight: 600,
                  color: '#98A2B3',
                  whiteSpace: 'nowrap',
                  textAlign: 'right',
                }}
              >
                {copy.cardAddPrefix} {formatUsd(analysis.addCollateralUsd)}
              </span>
            </div>

            {/* Single Neutral Less-Capital Badge */}
            <div style={{ display: 'flex', alignItems: 'center' }}>
              {lessCapRounded > 0 ? (
                <span
                  style={{
                    fontSize: isPortrait ? '26px' : '22px',
                    fontWeight: 700,
                    color: '#C7CEFF',
                    backgroundColor: 'rgba(91, 108, 246, 0.22)',
                    border: '1px solid rgba(91, 108, 246, 0.45)',
                    borderRadius: '9999px',
                    padding: isPortrait ? '10px 24px' : '8px 20px',
                    lineHeight: 1.2,
                  }}
                >
                  {copy.lessCapitalBadge(lessCapRounded)}
                </span>
              ) : (
                <span
                  style={{
                    fontSize: '22px',
                    fontWeight: 600,
                    color: '#3DD68C',
                  }}
                >
                  {copy.riskTierWord.low}
                </span>
              )}
            </div>
          </div>
        </div>

        {/* Footer Bar (strictly >= 22px, zero truncation, i18n Snapshot prefix) */}
        <div
          style={{
            borderTop: '1px solid #262B36',
            paddingTop: isPortrait ? '22px' : '16px',
            display: 'flex',
            flexDirection: isPortrait ? 'column' : 'row',
            justifyContent: 'space-between',
            alignItems: isPortrait ? 'stretch' : 'center',
            gap: isPortrait ? '10px' : '24px',
          }}
        >
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: isPortrait ? 'space-between' : 'flex-start',
              gap: '16px',
            }}
          >
            <span
              style={{
                fontSize: '24px',
                fontWeight: 700,
                color: '#F5F7FA',
                letterSpacing: '-0.015em',
              }}
            >
              SuperGuard
            </span>
            <span
              style={{
                fontSize: '22px',
                fontWeight: 500,
                color: '#98A2B3',
              }}
            >
              github.com/crypto-mma/superguard
            </span>
          </div>

          <div
            style={{
              display: 'flex',
              flexDirection: isPortrait ? 'row' : 'column',
              alignItems: isPortrait ? 'center' : 'flex-end',
              justifyContent: isPortrait ? 'space-between' : 'center',
              gap: isPortrait ? '12px' : '2px',
              fontSize: '22px',
              fontWeight: 500,
              color: '#98A2B3',
              lineHeight: 1.3,
            }}
          >
            <span>
              {copy.cardSnapshotPrefix} {SNAPSHOT_DATE}
            </span>
            <span style={{ color: '#7B8494' }}>
              {copy.cardModelEstimate} · {copy.cardNotAdvice}
            </span>
          </div>
        </div>
      </div>
    );
  },
);
