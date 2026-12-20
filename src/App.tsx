import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toPng } from 'html-to-image';
import { ActionBar } from './components/ActionBar';
import { DefenseCard } from './components/DefenseCard';
import { DefenseTxDrawer } from './components/DefenseTxDrawer';
import { Header } from './components/Header';
import { CloseIcon } from './components/Icons';
import { InputCard } from './components/InputCard';
import { RiskCard } from './components/RiskCard';
import { ShareCard } from './components/ShareCard';
import { TelegramAlertCard } from './components/TelegramAlertCard';
import type { DefenseActionKind } from './lib/defenseTx';
import { getCopy } from './lib/i18n';
import {
  MARKET_BY_ID,
  getDefaultTargetHf,
  getMarketsByChain,
  type ChainId,
  type MarketId,
  type VolRegime,
} from './lib/markets';
import { analyzePosition } from './lib/math';
import {
  formatDeepLinkStripText,
  resolveInitialStateFromSearch,
  type TelegramDeepLinkState,
} from './lib/telegramAlert';
import {
  serializeStateToSearch,
  type AppState,
  type AspectRatio,
  type Lang,
} from './lib/urlState';

export function App() {
  const initialResolution = useMemo(
    () =>
      resolveInitialStateFromSearch(
        typeof window !== 'undefined' ? window.location.search : '',
      ),
    [],
  );
  const [state, setState] = useState<AppState>(() => initialResolution.appState);
  const [deepLink] = useState<TelegramDeepLinkState>(() => initialResolution.deepLink);
  const [stripDismissed, setStripDismissed] = useState(false);
  const [isExporting, setIsExporting] = useState(false);
  const [selectedAction, setSelectedAction] = useState<DefenseActionKind>('repay');
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const shareCardRef = useRef<HTMLDivElement | null>(null);

  const market = MARKET_BY_ID[state.marketId];
  const copy = useMemo(() => getCopy(state.lang), [state.lang]);

  const analysis = useMemo(
    () =>
      analyzePosition({
        market,
        collateralUsd: state.collateralUsd,
        debtUsd: state.debtUsd,
        volRegime: state.volRegime,
        targetHf: state.targetHf,
      }),
    [market, state.collateralUsd, state.debtUsd, state.volRegime, state.targetHf],
  );

  useEffect(() => {
    document.documentElement.lang = state.lang;
  }, [state.lang]);

  useEffect(() => {
    const query = serializeStateToSearch(state);
    const nextUrl = `${window.location.pathname}${query}${window.location.hash}`;
    window.history.replaceState(null, '', nextUrl);
  }, [state]);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  const showToast = useCallback((message: string) => {
    setToast(message);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setToast(null);
      toastTimerRef.current = null;
    }, 2400);
  }, []);

  const handleSelectChain = useCallback((chain: ChainId) => {
    const nextMarket = getMarketsByChain(chain)[0];
    if (!nextMarket) return;
    setState((prev) => ({
      ...prev,
      marketId: nextMarket.id,
      targetHf: getDefaultTargetHf(nextMarket, prev.volRegime),
    }));
  }, []);

  const handleSelectMarket = useCallback((marketId: MarketId) => {
    const nextMarket = MARKET_BY_ID[marketId];
    setState((prev) => ({
      ...prev,
      marketId,
      targetHf: nextMarket.targetHfOptions.includes(prev.targetHf)
        ? prev.targetHf
        : getDefaultTargetHf(nextMarket, prev.volRegime),
    }));
  }, []);

  const handleCollateralChange = useCallback((collateralUsd: number) => {
    setState((prev) => ({ ...prev, collateralUsd }));
  }, []);

  const handleDebtChange = useCallback((debtUsd: number) => {
    setState((prev) => ({ ...prev, debtUsd }));
  }, []);

  const handleVolRegimeChange = useCallback((volRegime: VolRegime) => {
    setState((prev) => {
      const currentMarket = MARKET_BY_ID[prev.marketId];
      return {
        ...prev,
        volRegime,
        targetHf: getDefaultTargetHf(currentMarket, volRegime),
      };
    });
  }, []);

  const handleTargetHfChange = useCallback((targetHf: number) => {
    setState((prev) => ({ ...prev, targetHf }));
  }, []);

  const handleLangChange = useCallback((lang: Lang) => {
    setState((prev) => ({ ...prev, lang }));
  }, []);

  const handleRatioChange = useCallback((ratio: AspectRatio) => {
    setState((prev) => ({ ...prev, ratio }));
  }, []);

  const handleOpenPreview = useCallback(() => {
    setDrawerOpen(true);
  }, []);

  const handleCloseDrawer = useCallback(() => {
    setDrawerOpen(false);
  }, []);

  const handleChangeAmountFromDrawer = useCallback(() => {
    setDrawerOpen(false);
    window.setTimeout(() => {
      const targetId = selectedAction === 'repay' ? 'debt-input' : 'collateral-input';
      const el = document.getElementById(targetId) as HTMLInputElement | null;
      if (el) {
        el.scrollIntoView({ behavior: 'smooth', block: 'center' });
        el.focus();
      }
    }, 60);
  }, [selectedAction]);

  const handleCopyLink = useCallback(async () => {
    const shareUrl = window.location.href;
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(shareUrl);
      } else {
        const temp = document.createElement('textarea');
        temp.value = shareUrl;
        temp.style.position = 'fixed';
        temp.style.opacity = '0';
        document.body.appendChild(temp);
        temp.select();
        document.execCommand('copy');
        document.body.removeChild(temp);
      }
      showToast(copy.toastLinkCopied);
    } catch {
      showToast(copy.toastLinkCopied);
    }
  }, [copy.toastLinkCopied, showToast]);

  const handleDownloadPng = useCallback(async () => {
    const node = shareCardRef.current;
    if (!node || isExporting) return;

    setIsExporting(true);
    try {
      if (document.fonts && document.fonts.ready) {
        await document.fonts.ready;
      }
      const isPortrait = state.ratio === '4:5';
      const width = isPortrait ? 1080 : 1200;
      const height = isPortrait ? 1350 : 675;

      const dataUrl = await toPng(node, {
        pixelRatio: 2,
        width,
        height,
        backgroundColor: '#0F1115',
        cacheBust: true,
      });

      const link = document.createElement('a');
      const ratioSlug = isPortrait ? '4x5' : '16x9';
      link.download = `superguard-${market.id}-${ratioSlug}.png`;
      link.href = dataUrl;
      document.body.appendChild(link);
      link.click();
      document.body.removeChild(link);
      showToast(copy.toastCardDownloaded);
    } catch {
      showToast(copy.toastCardFailed);
    } finally {
      setIsExporting(false);
    }
  }, [
    copy.toastCardDownloaded,
    copy.toastCardFailed,
    isExporting,
    market.id,
    showToast,
    state.ratio,
  ]);

  return (
    <div className="flex min-h-screen flex-col bg-[#F2F4F6] text-[#191F28]">
      <Header lang={state.lang} copy={copy} onLangChange={handleLangChange} />

      <main className="mx-auto w-full max-w-[1040px] flex-1 px-4 py-5 sm:px-6 sm:py-8">
        {deepLink.status !== 'none' && !stripDismissed && (
          <div
            id="tg-deeplink-strip"
            role="status"
            className="mb-4 flex items-center justify-between gap-3 rounded-xl border border-[#DCE1E7] bg-[#EAECEF] px-3.5 py-2.5 text-[13px] font-medium text-[#191F28]"
          >
            <p className="min-w-0 break-keep leading-snug tabular-nums">
              {formatDeepLinkStripText({
                deepLink,
                currentHf: analysis.hf,
                lang: state.lang,
              })}
            </p>
            <button
              type="button"
              id="tg-deeplink-close"
              aria-label={copy.tgDismissStripLabel}
              onClick={() => setStripDismissed(true)}
              className="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-[#6B7684] transition-colors hover:bg-[#DCE1E7] hover:text-[#191F28]"
            >
              <CloseIcon className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        <div className="mb-5 sm:mb-6">
          <p className="break-keep text-[15px] leading-snug text-[#6B7684]">{copy.subtitle}</p>
        </div>

        <div className="grid grid-cols-1 items-start gap-5 lg:grid-cols-12">
          <InputCard
            market={market}
            collateralUsd={state.collateralUsd}
            debtUsd={state.debtUsd}
            volRegime={state.volRegime}
            copy={copy}
            onSelectChain={handleSelectChain}
            onSelectMarket={handleSelectMarket}
            onCollateralChange={handleCollateralChange}
            onDebtChange={handleDebtChange}
            onVolRegimeChange={handleVolRegimeChange}
          />

          <div className="space-y-5 lg:col-span-7">
            <RiskCard
              market={market}
              volRegime={state.volRegime}
              analysis={analysis}
              copy={copy}
            />
            <DefenseCard
              market={market}
              debtUsd={state.debtUsd}
              analysis={analysis}
              selectedAction={selectedAction}
              copy={copy}
              onTargetHfChange={handleTargetHfChange}
              onSelectAction={setSelectedAction}
              onOpenPreview={handleOpenPreview}
            />
            <ActionBar
              ratio={state.ratio}
              isExporting={isExporting}
              copy={copy}
              onRatioChange={handleRatioChange}
              onDownloadPng={handleDownloadPng}
              onCopyLink={handleCopyLink}
            />
            <TelegramAlertCard
              market={market}
              collateralUsd={state.collateralUsd}
              debtUsd={state.debtUsd}
              analysis={analysis}
              lang={state.lang}
              copy={copy}
            />
          </div>
        </div>
      </main>

      {/* Optional Stage 1 Defense TX Preview & Simulation Drawer */}
      <DefenseTxDrawer
        open={drawerOpen}
        market={market}
        analysis={analysis}
        selectedAction={selectedAction}
        copy={copy}
        onClose={handleCloseDrawer}
        onChangeAmount={handleChangeAmountFromDrawer}
      />

      {/* Off-screen Dark Share Card rendered at exact 1200x675 or 1080x1350 logical size */}
      <div
        aria-hidden="true"
        style={{
          position: 'fixed',
          left: '-10000px',
          top: 0,
          pointerEvents: 'none',
          zIndex: -1,
        }}
      >
        <ShareCard
          ref={shareCardRef}
          market={market}
          volRegime={state.volRegime}
          analysis={analysis}
          ratio={state.ratio}
          copy={copy}
        />
      </div>

      {/* Subtle Toast */}
      <div
        role="status"
        aria-live="polite"
        className={`pointer-events-none fixed bottom-6 left-1/2 z-50 -translate-x-1/2 rounded-full bg-[#191F28] px-4 py-2.5 text-[13px] font-semibold text-white shadow-lg transition-opacity duration-200 ${
          toast ? 'opacity-100' : 'opacity-0'
        }`}
      >
        {toast ?? ''}
      </div>
    </div>
  );
}

export default App;
