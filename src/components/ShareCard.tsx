import { forwardRef } from 'react';
import type { CopySet } from '../lib/i18n';
import { SNAPSHOT_DATE, type MarketConfig } from '../lib/markets';
import {
  formatHf,
  formatPct,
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
  analysis: PositionAnalysis;
  ratio: AspectRatio;
  copy: CopySet;
}

const TRACK_DARK_BG: Record<RiskTier, string> = {
  critical: 'rgba(242, 85, 90, 0.34)',
  high: 'rgba(242, 85, 90, 0.17)',
  moderate: 'rgba(245, 165, 36, 0.22)',
  low: 'rgba(61, 214, 140, 0.22)',
};

export const ShareCard = forwardRef<HTMLDivElement, ShareCardProps>(
  function ShareCard({ market, analysis, ratio, copy }, ref) {
    const isPortrait = ratio === '4:5';
    const width = isPortrait ? 1080 : 1200;
    const height = isPortrait ? 1350 : 675;

    const tierTheme = DARK_TIER_THEME[analysis.riskTier];
    const tier5dTheme = DARK_TIER_THEME[analysis.riskTier5d];
    const tier20dTheme = DARK_TIER_THEME[analysis.riskTier20d];

    const segments = buildRulerSegments(analysis.targetHf, market.isEMode);
    const markerPct = computeMarkerPct(analysis.hf, analysis.targetHf, analysis.isZeroDebt);

    const hfDisplay = formatHf(analysis.hf);
    const bufferDisplay = formatPct(analysis.dLiq, 1);
    const targetDisplay = analysis.targetHf.toFixed(2);
    const lessCapRounded = Math.round(analysis.lessCapPct);

    const repayBarPct =
      analysis.addCollateralUsd > 0
        ? Math.min(100, (analysis.repayUsd / analysis.addCollateralUsd) * 100)
        : 0;
    const addBarPct = analysis.addCollateralUsd > 0 ? 100 : 0;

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
          padding: isPortrait ? '56px' : '44px 48px',
          boxSizing: 'border-box',
          display: 'flex',
          flexDirection: 'column',
          justifyContent: 'space-between',
        }}
      >
        {/* Top Section: Headline + Protocol/Market/HF Chips */}
        <div style={{ display: 'flex', flexDirection: 'column', gap: isPortrait ? '20px' : '16px' }}>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: '20px',
            }}
          >
            <div
              style={{
                fontSize: isPortrait ? '38px' : '34px',
                fontWeight: 700,
                lineHeight: 1.2,
                letterSpacing: '-0.02em',
                color: '#F5F7FA',
              }}
            >
              {copy.cardHeadline(
                analysis.riskTier,
                market.chainName,
                market.protocolName,
                analysis.isZeroDebt,
              )}
            </div>
            <div
              style={{
                flexShrink: 0,
                fontSize: '22px',
                fontWeight: 700,
                lineHeight: 1,
                padding: '10px 18px',
                borderRadius: '9999px',
                backgroundColor: tierTheme.badgeBg,
                color: tierTheme.badgeText,
              }}
            >
              {copy.riskTierWord[analysis.riskTier]}
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: '12px', flexWrap: 'wrap' }}>
            <span
              style={{
                fontSize: '22px',
                fontWeight: 600,
                color: '#D0D5DD',
                backgroundColor: '#171A21',
                border: '1px solid #262B36',
                borderRadius: '9999px',
                padding: '7px 18px',
                lineHeight: 1.2,
              }}
            >
              {market.chainName} {market.protocolName}
            </span>
            <span
              style={{
                fontSize: '22px',
                fontWeight: 600,
                color: '#D0D5DD',
                backgroundColor: '#171A21',
                border: '1px solid #262B36',
                borderRadius: '9999px',
                padding: '7px 18px',
                lineHeight: 1.2,
              }}
            >
              {market.pairLabel}
            </span>
            <span
              style={{
                fontSize: '22px',
                fontWeight: 700,
                color: tierTheme.text,
                backgroundColor: '#171A21',
                border: '1px solid #262B36',
                borderRadius: '9999px',
                padding: '7px 18px',
                lineHeight: 1.2,
              }}
            >
              {analysis.isZeroDebt ? 'HF Safe' : `HF ${hfDisplay}`}
            </span>
          </div>
        </div>

        {/* Middle Content: 2 Columns on 16:9, Stacked on 4:5 */}
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: isPortrait ? '1fr' : '1fr 1fr',
            gap: isPortrait ? '32px' : '24px',
            flex: 1,
            marginTop: isPortrait ? '36px' : '26px',
            marginBottom: isPortrait ? '36px' : '24px',
          }}
        >
          {/* Panel 1: HF Ruler + 5d/20d Liquidation Risk */}
          <div
            style={{
              backgroundColor: '#171A21',
              border: '1px solid #262B36',
              borderRadius: '24px',
              padding: isPortrait ? '36px' : '28px',
              display: 'flex',
              flexDirection: 'column',
              justifyContent: 'space-between',
              gap: isPortrait ? '32px' : '22px',
            }}
          >
            <div>
              <div
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  fontSize: '22px',
                  fontWeight: 600,
                  color: '#98A2B3',
                  marginBottom: '14px',
                }}
              >
                <span>1.00</span>
                <span>{targetDisplay}</span>
              </div>

              <div style={{ position: 'relative' }}>
                <div
                  style={{
                    display: 'flex',
                    height: isPortrait ? '28px' : '24px',
                    borderRadius: '9999px',
                    overflow: 'hidden',
                    border: '1px solid #2D3340',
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
                    width: isPortrait ? '30px' : '26px',
                    height: isPortrait ? '30px' : '26px',
                    borderRadius: '9999px',
                    backgroundColor: '#FFFFFF',
                    border: '5px solid #5B6CF6',
                    boxShadow: '0 2px 10px rgba(0,0,0,0.45)',
                  }}
                />
              </div>

              <div
                style={{
                  marginTop: '18px',
                  fontSize: isPortrait ? '28px' : '24px',
                  fontWeight: 600,
                  color: '#E4E7EC',
                }}
              >
                {copy.cardDropBuffer(bufferDisplay, analysis.isLiquidatable, analysis.isZeroDebt)}
              </div>
            </div>

            <div
              style={{
                display: 'grid',
                gridTemplateColumns: '1fr 1fr',
                gap: '16px',
              }}
            >
              <div
                style={{
                  backgroundColor: '#0F1115',
                  border: '1px solid #262B36',
                  borderRadius: '18px',
                  padding: isPortrait ? '24px' : '20px',
                }}
              >
                <div
                  style={{
                    fontSize: '22px',
                    fontWeight: 500,
                    color: '#98A2B3',
                    marginBottom: '8px',
                  }}
                >
                  {copy.card5dLabel}
                </div>
                <div
                  style={{
                    fontSize: isPortrait ? '48px' : '42px',
                    fontWeight: 700,
                    lineHeight: 1.1,
                    letterSpacing: '-0.02em',
                    color: tier5dTheme.text,
                  }}
                >
                  {formatPct(analysis.p5d, 1)}
                </div>
              </div>

              <div
                style={{
                  backgroundColor: '#0F1115',
                  border: '1px solid #262B36',
                  borderRadius: '18px',
                  padding: isPortrait ? '24px' : '20px',
                }}
              >
                <div
                  style={{
                    fontSize: '22px',
                    fontWeight: 500,
                    color: '#98A2B3',
                    marginBottom: '8px',
                  }}
                >
                  {copy.card20dLabel}
                </div>
                <div
                  style={{
                    fontSize: isPortrait ? '48px' : '42px',
                    fontWeight: 700,
                    lineHeight: 1.1,
                    letterSpacing: '-0.02em',
                    color: tier20dTheme.text,
                  }}
                >
                  {formatPct(analysis.p20d, 1)}
                </div>
              </div>
            </div>
          </div>

          {/* Panel 2: Repay vs Add Collateral + Length Comparison Bar */}
          <div
            style={{
              backgroundColor: '#171A21',
              border: '1px solid #262B36',
              borderRadius: '24px',
              padding: isPortrait ? '36px' : '28px',
              display: 'flex',
              flexDirection: 'column',
              justifyContent: 'space-between',
              gap: isPortrait ? '28px' : '20px',
            }}
          >
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: '1fr 1fr',
                gap: '16px',
              }}
            >
              <div
                style={{
                  backgroundColor: '#12162A',
                  border: '2px solid #5B6CF6',
                  borderRadius: '18px',
                  padding: isPortrait ? '24px' : '20px',
                }}
              >
                <div
                  style={{
                    fontSize: '22px',
                    fontWeight: 600,
                    color: '#C7CEFF',
                    marginBottom: '8px',
                  }}
                >
                  {copy.cardRepayPrefix}
                </div>
                <div
                  style={{
                    fontSize: isPortrait ? '44px' : '38px',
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
                    fontSize: '22px',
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
                  padding: isPortrait ? '24px' : '20px',
                }}
              >
                <div
                  style={{
                    fontSize: '22px',
                    fontWeight: 600,
                    color: '#98A2B3',
                    marginBottom: '8px',
                  }}
                >
                  {copy.cardAddPrefix}
                </div>
                <div
                  style={{
                    fontSize: isPortrait ? '44px' : '38px',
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
                    fontSize: '22px',
                    fontWeight: 500,
                    color: '#98A2B3',
                  }}
                >
                  {copy.needsAsset(market.collateralAsset)}
                </div>
              </div>
            </div>

            {/* Length Comparison Bars (no duplicate dollar labels to stay <= 10 numbers) */}
            <div style={{ display: 'flex', flexDirection: 'column', gap: '14px' }}>
              <div
                style={{
                  height: isPortrait ? '20px' : '16px',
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
              <div
                style={{
                  height: isPortrait ? '20px' : '16px',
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
            </div>

            {/* Less Capital Tag + Neutral Path Label */}
            <div style={{ display: 'flex', alignItems: 'center', gap: '14px', flexWrap: 'wrap' }}>
              {lessCapRounded > 0 ? (
                <>
                  <span
                    style={{
                      fontSize: '24px',
                      fontWeight: 700,
                      color: '#C7CEFF',
                      backgroundColor: 'rgba(91, 108, 246, 0.22)',
                      border: '1px solid rgba(91, 108, 246, 0.45)',
                      borderRadius: '9999px',
                      padding: '8px 20px',
                      lineHeight: 1.2,
                    }}
                  >
                    {copy.lessCapitalBadge(lessCapRounded)}
                  </span>
                  <span
                    style={{
                      fontSize: '22px',
                      fontWeight: 500,
                      color: '#98A2B3',
                    }}
                  >
                    {copy.lowerCapitalPath}
                  </span>
                </>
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

        {/* Footer Bar (strictly >= 22px, zero truncation) */}
        <div
          style={{
            borderTop: '1px solid #262B36',
            paddingTop: isPortrait ? '24px' : '18px',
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
            <span>Snapshot {SNAPSHOT_DATE}</span>
            <span style={{ color: '#7B8494' }}>
              {copy.cardModelEstimate} · {copy.cardNotAdvice}
            </span>
          </div>
        </div>
      </div>
    );
  },
);
