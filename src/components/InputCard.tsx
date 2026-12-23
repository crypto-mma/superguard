import { useEffect, useState } from 'react';
import { flushSync } from 'react-dom';
import type { CopySet } from '../lib/i18n';
import {
  getMarketsByChain,
  type ChainId,
  type MarketConfig,
  type MarketId,
  type VolRegime,
} from '../lib/markets';

interface InputCardProps {
  market: MarketConfig;
  collateralUsd: number;
  debtUsd: number;
  volRegime: VolRegime;
  copy: CopySet;
  onSelectChain: (chain: ChainId) => void;
  onSelectMarket: (marketId: MarketId) => void;
  onCollateralChange: (value: number) => void;
  onDebtChange: (value: number) => void;
  onVolRegimeChange: (regime: VolRegime) => void;
}

function formatInputDisplay(value: number): string {
  if (!Number.isFinite(value) || value === 0) return '0';
  return Math.round(value).toLocaleString('en-US');
}

function parseInputNumber(raw: string): number {
  const cleaned = raw.replace(/[^0-9.]/g, '');
  if (!cleaned) return 0;
  const parsed = Number.parseFloat(cleaned);
  if (!Number.isFinite(parsed) || parsed < 0) return 0;
  return Math.min(1_000_000_000, parsed);
}

function formatThresholdText(market: MarketConfig): string {
  const pct = market.lt * 100;
  const formatted = Number.isInteger(pct) ? `${pct}%` : `${pct.toFixed(1)}%`;
  return `${market.thresholdLabel} ${formatted}`;
}

export function InputCard({
  market,
  collateralUsd,
  debtUsd,
  volRegime,
  copy,
  onSelectChain,
  onSelectMarket,
  onCollateralChange,
  onDebtChange,
  onVolRegimeChange,
}: InputCardProps) {
  const [collateralText, setCollateralText] = useState(() => formatInputDisplay(collateralUsd));
  const [debtText, setDebtText] = useState(() => formatInputDisplay(debtUsd));
  const [editingField, setEditingField] = useState<'collateral' | 'debt' | null>(null);

  useEffect(() => {
    if (editingField !== 'collateral') {
      setCollateralText(formatInputDisplay(collateralUsd));
    }
  }, [collateralUsd, editingField]);

  useEffect(() => {
    if (editingField !== 'debt') {
      setDebtText(formatInputDisplay(debtUsd));
    }
  }, [debtUsd, editingField]);

  const chainMarkets = getMarketsByChain(market.chain);

  return (
    <section
      aria-label="Position parameters"
      className="space-y-5 rounded-[20px] border border-[#E5E8EB] bg-white p-4 sm:p-6 lg:sticky lg:top-[24px] lg:col-span-5 lg:[align-self:start]"
    >
      {/* Chain Segmented Toggle */}
      <div>
        <label className="mb-2 block text-[13px] font-semibold text-[#6B7684]">
          {copy.networkLabel}
        </label>
        <div
          role="group"
          aria-label={copy.networkLabel}
          className="grid grid-cols-2 gap-1.5 rounded-xl border border-[#E5E8EB] bg-[#F2F4F6] p-1"
        >
          {(['ink', 'base'] as const).map((chain) => {
            const active = market.chain === chain;
            return (
              <button
                key={chain}
                type="button"
                id={`chain-${chain}`}
                aria-pressed={active}
                onClick={() => onSelectChain(chain)}
                className={`rounded-lg px-3 py-2 text-[15px] font-semibold transition-all duration-150 ${
                  active
                    ? 'border border-[#E5E8EB] bg-white text-[#191F28] shadow-2xs'
                    : 'text-[#6B7684] hover:text-[#191F28]'
                }`}
              >
                {chain === 'ink' ? 'Ink' : 'Base'}
              </button>
            );
          })}
        </div>
      </div>

      {/* Market 2-line Chips */}
      <div>
        <label className="mb-2 block text-[13px] font-semibold text-[#6B7684]">
          {copy.marketLabel}
        </label>
        <div className="grid grid-cols-2 gap-2">
          {chainMarkets.map((item, idx) => {
            const active = item.id === market.id;
            const spanFull = chainMarkets.length === 3 && idx === 2;
            return (
              <button
                key={item.id}
                type="button"
                id={`market-${item.id}`}
                aria-pressed={active}
                onClick={() => onSelectMarket(item.id)}
                className={`rounded-xl border p-3 text-left transition-all duration-150 ${
                  spanFull ? 'col-span-2' : ''
                } ${
                  active
                    ? 'border-[#3A4BE0] bg-[#3A4BE0] text-white'
                    : 'border-[#E5E8EB] bg-[#F8F9FB] text-[#191F28] hover:bg-[#F2F4F6]'
                }`}
              >
                <div className="text-[15px] font-semibold leading-tight">
                  {item.pairLabel}
                </div>
                <div className="mt-1 flex flex-wrap items-center gap-1.5">
                  {item.isEMode && (
                    <span
                      className={`shrink-0 whitespace-nowrap rounded-full px-1.5 py-0.5 text-[10px] font-semibold leading-none ${
                        active
                          ? 'bg-white/20 text-white'
                          : 'bg-[#3A4BE0]/10 text-[#3A4BE0]'
                      }`}
                    >
                      E-Mode
                    </span>
                  )}
                  <span
                    className={`text-[12px] font-medium tabular-nums ${
                      active ? 'text-[#DCE0FF]' : 'text-[#6B7684]'
                    }`}
                  >
                    {formatThresholdText(item)}
                  </span>
                </div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Collateral USD Input */}
      <div>
        <div className="mb-2 flex items-center justify-between">
          <label
            htmlFor="collateral-input"
            className="text-[13px] font-semibold text-[#6B7684]"
          >
            {copy.collateralLabel}
          </label>
          <span className="text-[12px] font-medium text-[#6B7684] tabular-nums">
            {market.collateralAsset}
          </span>
        </div>
        <div className="relative flex items-center">
          <span className="pointer-events-none absolute left-4 text-[18px] font-semibold text-[#6B7684]">
            $
          </span>
          <input
            id="collateral-input"
            type="text"
            inputMode="decimal"
            value={collateralText}
            onFocus={(e) => {
              const input = e.currentTarget;
              // Render the raw number first: changing the value drops the Tab selection.
              flushSync(() => {
                setEditingField('collateral');
                setCollateralText(collateralUsd === 0 ? '' : String(Math.round(collateralUsd)));
              });
              input.select();
            }}
            onBlur={() => {
              setEditingField(null);
              setCollateralText(formatInputDisplay(collateralUsd));
            }}
            onChange={(e) => {
              const raw = e.target.value;
              setCollateralText(raw);
              onCollateralChange(parseInputNumber(raw));
            }}
            className="h-14 w-full rounded-xl border border-[#E5E8EB] bg-white pl-8 pr-4 text-[22px] font-semibold tracking-[-0.015em] text-[#191F28] tabular-nums transition-all focus:border-[#3A4BE0] focus:ring-4 focus:ring-[#3A4BE0]/10 focus:outline-none"
          />
        </div>
      </div>

      {/* Debt USD Input */}
      <div>
        <div className="mb-2 flex items-center justify-between">
          <label
            htmlFor="debt-input"
            className="text-[13px] font-semibold text-[#6B7684]"
          >
            {copy.debtLabel}
          </label>
          <span className="text-[12px] font-medium text-[#6B7684] tabular-nums">
            {market.debtAsset}
          </span>
        </div>
        <div className="relative flex items-center">
          <span className="pointer-events-none absolute left-4 text-[18px] font-semibold text-[#6B7684]">
            $
          </span>
          <input
            id="debt-input"
            type="text"
            inputMode="decimal"
            value={debtText}
            onFocus={(e) => {
              const input = e.currentTarget;
              // Render the raw number first: changing the value drops the Tab selection.
              flushSync(() => {
                setEditingField('debt');
                setDebtText(debtUsd === 0 ? '' : String(Math.round(debtUsd)));
              });
              input.select();
            }}
            onBlur={() => {
              setEditingField(null);
              setDebtText(formatInputDisplay(debtUsd));
            }}
            onChange={(e) => {
              const raw = e.target.value;
              setDebtText(raw);
              onDebtChange(parseInputNumber(raw));
            }}
            className="h-14 w-full rounded-xl border border-[#E5E8EB] bg-white pl-8 pr-4 text-[22px] font-semibold tracking-[-0.015em] text-[#191F28] tabular-nums transition-all focus:border-[#3A4BE0] focus:ring-4 focus:ring-[#3A4BE0]/10 focus:outline-none"
          />
        </div>
      </div>

      {/* Volatility Regime Toggle */}
      <div>
        <label className="mb-2 block text-[13px] font-semibold text-[#6B7684]">
          {copy.volRegimeLabel}
        </label>
        <div className="grid grid-cols-2 gap-2">
          {(['normal', 'high'] as const).map((regime) => {
            const active = !market.isCorrelated && volRegime === regime;
            return (
              <button
                key={regime}
                type="button"
                id={`vol-${regime}`}
                disabled={market.isCorrelated}
                aria-pressed={active}
                onClick={() => onVolRegimeChange(regime)}
                className={`rounded-xl border px-3 py-2.5 text-[13px] font-semibold tabular-nums transition-all duration-150 ${
                  market.isCorrelated
                    ? 'cursor-not-allowed border-[#E5E8EB] bg-[#F2F4F6] text-[#9AA3AF]'
                    : active
                      ? 'border-[#3A4BE0] bg-[#3A4BE0] text-white'
                      : 'border-[#E5E8EB] bg-[#F8F9FB] text-[#191F28] hover:bg-[#F2F4F6]'
                }`}
              >
                {regime === 'normal' ? copy.volNormal : copy.volHigh}
              </button>
            );
          })}
        </div>
        {market.isCorrelated && market.autoRelativeVol !== undefined && (
          <p className="mt-2 text-[12px] font-medium text-[#6B7684] tabular-nums">
            {copy.autoVolNote(Math.round(market.autoRelativeVol * 100))}
          </p>
        )}
      </div>
    </section>
  );
}
