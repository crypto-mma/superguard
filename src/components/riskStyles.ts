import type { RiskTier } from '../lib/math';

export interface TierTheme {
  text: string;
  badgeBg: string;
  badgeText: string;
}

export const LIGHT_TIER_THEME: Record<RiskTier, TierTheme> = {
  low: {
    text: '#087A52',
    badgeBg: 'rgba(8, 122, 82, 0.10)',
    badgeText: '#087A52',
  },
  moderate: {
    text: '#9A5200',
    badgeBg: 'rgba(154, 82, 0, 0.10)',
    badgeText: '#9A5200',
  },
  high: {
    text: '#C4262D',
    badgeBg: 'rgba(196, 38, 45, 0.10)',
    badgeText: '#C4262D',
  },
  critical: {
    text: '#C4262D',
    badgeBg: '#C4262D',
    badgeText: '#FFFFFF',
  },
};

export const DARK_TIER_THEME: Record<RiskTier, TierTheme> = {
  low: {
    text: '#3DD68C',
    badgeBg: 'rgba(61, 214, 140, 0.15)',
    badgeText: '#3DD68C',
  },
  moderate: {
    text: '#F5A524',
    badgeBg: 'rgba(245, 165, 36, 0.16)',
    badgeText: '#F5A524',
  },
  high: {
    text: '#F2555A',
    badgeBg: 'rgba(242, 85, 90, 0.16)',
    badgeText: '#F2555A',
  },
  critical: {
    text: '#F2555A',
    badgeBg: '#F2555A',
    badgeText: '#0F1115',
  },
};

export interface RulerSegment {
  tier: RiskTier;
  widthPct: number;
}

/**
 * Computes proportional tier segments along the [1.00, targetHf] ruler.
 */
export function buildRulerSegments(targetHf: number, isEMode: boolean): RulerSegment[] {
  const span = Math.max(0.05, targetHf - 1.0);
  const stops: Array<{ tier: RiskTier; upper: number }> = isEMode
    ? [
        { tier: 'critical', upper: 1.03 },
        { tier: 'high', upper: 1.06 },
        { tier: 'moderate', upper: 1.1 },
        { tier: 'low', upper: targetHf },
      ]
    : [
        { tier: 'critical', upper: 1.15 },
        { tier: 'high', upper: 1.35 },
        { tier: 'moderate', upper: 1.6 },
        { tier: 'low', upper: targetHf },
      ];

  const segments: RulerSegment[] = [];
  let cursor = 1.0;

  for (const stop of stops) {
    const end = Math.min(targetHf, stop.upper);
    if (end > cursor) {
      segments.push({
        tier: stop.tier,
        widthPct: ((end - cursor) / span) * 100,
      });
      cursor = end;
    }
    if (cursor >= targetHf) break;
  }

  return segments;
}

export function computeMarkerPct(hf: number, targetHf: number, isZeroDebt: boolean): number {
  if (isZeroDebt) return 98;
  const span = Math.max(0.05, targetHf - 1.0);
  const raw = ((hf - 1.0) / span) * 100;
  return Math.max(2, Math.min(98, raw));
}
