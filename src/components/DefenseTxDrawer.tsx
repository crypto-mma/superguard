import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { Hex } from 'viem';
import {
  CHAIN_NETWORK_META,
  MARKET_ONCHAIN_CONFIG,
  canSignTransaction,
  classifySimulationFailure,
  expireSimulationIfStale,
  fetchOnChainTokenPriceUsd,
  formatNetworkFeeUsd,
  formatTokenAmountDisplay,
  getBuilderCode,
  getExplorerAddressUrl,
  getExplorerTxUrl,
  getInjectedEip1193Provider,
  markStateStaleOnInputChange,
  requestWalletConnection,
  runDefenseSimulation,
  shortenAddress,
  switchWalletChain,
  usdToExactTokenAmount,
  verifyProviderChainId,
  waitForTransactionReceipt,
  type DefenseActionKind,
  type DrawerTxState,
  type PriceSource,
} from '../lib/defenseTx';
import type { CopySet } from '../lib/i18n';
import type { MarketConfig } from '../lib/markets';
import { formatHf, formatUsd, type PositionAnalysis, type RiskTier } from '../lib/math';
import {
  CheckIcon,
  ChevronDownIcon,
  CloseIcon,
  CopyIcon,
  ExternalLinkIcon,
  InfoIcon,
  LockIcon,
} from './Icons';
import { buildRulerSegments, computeMarkerPct } from './riskStyles';

interface DefenseTxDrawerProps {
  open: boolean;
  market: MarketConfig;
  analysis: PositionAnalysis;
  selectedAction: DefenseActionKind;
  copy: CopySet;
  onClose: () => void;
  onChangeAmount: () => void;
}

const MINI_TRACK_BG: Record<RiskTier, string> = {
  critical: 'rgba(196, 38, 45, 0.22)',
  high: 'rgba(196, 38, 45, 0.11)',
  moderate: 'rgba(154, 82, 0, 0.15)',
  low: 'rgba(8, 122, 82, 0.15)',
};

export function DefenseTxDrawer({
  open,
  market,
  analysis,
  selectedAction,
  copy,
  onClose,
  onChangeAmount,
}: DefenseTxDrawerProps) {
  const [txState, setTxState] = useState<DrawerTxState>({ status: 'disconnected' });
  const [builderInfoOpen, setBuilderInfoOpen] = useState(false);
  const [techDetailOpen, setTechDetailOpen] = useState(false);
  const [addressCopied, setAddressCopied] = useState(false);
  const [oraclePrice, setOraclePrice] = useState<{
    key: string;
    priceUsd: number;
    priceSource: PriceSource;
  } | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  const onChainCfg = MARKET_ONCHAIN_CONFIG[market.id];
  const networkMeta = CHAIN_NETWORK_META[market.chain];
  const activeToken =
    selectedAction === 'repay' ? onChainCfg.debtToken : onChainCfg.collateralToken;
  const usdAmount = selectedAction === 'repay' ? analysis.repayUsd : analysis.addCollateralUsd;
  const priceKey = `${market.id}:${selectedAction}`;
  const activeOraclePrice = oraclePrice && oraclePrice.key === priceKey ? oraclePrice : null;
  const effectivePriceUsd =
    activeToken.refPriceUsd === 1
      ? 1
      : (activeOraclePrice?.priceUsd ?? activeToken.refPriceUsd);
  const effectivePriceSource: PriceSource =
    activeToken.refPriceUsd === 1
      ? 'stablecoin'
      : (activeOraclePrice?.priceSource ?? 'snapshot');

  const exactAmount = useMemo(
    () =>
      usdToExactTokenAmount(
        usdAmount,
        activeToken,
        activeToken.refPriceUsd === 1 ? undefined : effectivePriceUsd,
      ),
    [usdAmount, activeToken, effectivePriceUsd],
  );
  const amountText = useMemo(
    () => formatTokenAmountDisplay(exactAmount, activeToken),
    [exactAmount, activeToken],
  );
  const builderCode = useMemo(() => getBuilderCode(), []);

  const inputFingerprint = `${market.id}:${selectedAction}:${usdAmount.toFixed(2)}:${analysis.targetHf.toFixed(2)}`;
  const prevFingerprintRef = useRef<string>(inputFingerprint);

  // If calculator inputs change while a passed simulation is displayed, mark it stale immediately.
  useEffect(() => {
    if (prevFingerprintRef.current !== inputFingerprint) {
      prevFingerprintRef.current = inputFingerprint;
      setTechDetailOpen(false);
      setTxState((prev) => markStateStaleOnInputChange(prev));
    }
  }, [inputFingerprint]);

  // Enforce 60-second staleness timeout whenever state is `passed`.
  useEffect(() => {
    if (!open || txState.status !== 'passed') return;
    const interval = window.setInterval(() => {
      setTxState((prev) => expireSimulationIfStale(prev, Date.now()));
    }, 1000);
    return () => window.clearInterval(interval);
  }, [open, txState.status]);

  // Escape key closes drawer.
  useEffect(() => {
    if (!open) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        onClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [open, onClose]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const executeSimulation = useCallback(
    async (account: `0x${string}`, options?: { postApproveTxHash?: Hex }) => {
      const provider = getInjectedEip1193Provider();
      if (!provider) {
        setTxState({ status: 'disconnected', noWalletDetected: true });
        return;
      }

      // Mandatory eth_chainId re-check before any simulation call
      const chainCheck = await verifyProviderChainId(provider, networkMeta.chainId);
      if (!chainCheck.ok) {
        setTxState({
          status: 'wrong_chain',
          account,
          actualChainId: chainCheck.actualChainId,
        });
        return;
      }

      setTechDetailOpen(false);
      setTxState({ status: 'simulating', account });

      // Attempt live on-chain oracle price lookup for non-stablecoins (clean fallback to snapshot ref)
      const priceInfo = await fetchOnChainTokenPriceUsd(provider, market.id, selectedAction);
      setOraclePrice({
        key: priceKey,
        priceUsd: priceInfo.priceUsd,
        priceSource: priceInfo.priceSource,
      });

      const resolvedExactAmount = usdToExactTokenAmount(
        usdAmount,
        activeToken,
        priceInfo.priceSource === 'stablecoin' ? undefined : priceInfo.priceUsd,
      );

      const result = await runDefenseSimulation({
        provider,
        account,
        marketId: market.id,
        action: selectedAction,
        exactAmount: resolvedExactAmount,
        targetHf: analysis.targetHf,
        priceSource: priceInfo.priceSource,
        resolvedPriceUsd: priceInfo.priceUsd,
      });

      if (!result.ok) {
        if (result.wrongChain) {
          setTxState({
            status: 'wrong_chain',
            account,
            actualChainId: result.actualChainId,
          });
          return;
        }
        setTxState({
          status: 'failed',
          account,
          reason: result.reason,
          balanceRaw: result.balanceRaw,
        });
        return;
      }

      const approvalStep = result.simulation.needsApproval
        ? 'approve_needed'
        : options?.postApproveTxHash && result.simulation.defenseSimulated
          ? 'approved_ready'
          : 'none';

      setTxState({
        status: 'passed',
        account,
        simulation: result.simulation,
        approvalStep,
        approveTxHash: options?.postApproveTxHash,
      });
    },
    [
      activeToken,
      analysis.targetHf,
      market.id,
      networkMeta.chainId,
      priceKey,
      selectedAction,
      usdAmount,
    ],
  );

  const handleConnectAndSimulate = useCallback(async () => {
    const provider = getInjectedEip1193Provider();
    if (!provider) {
      setTxState({ status: 'disconnected', noWalletDetected: true });
      return;
    }

    try {
      const { account, chainId } = await requestWalletConnection(provider);
      if (chainId !== networkMeta.chainId) {
        setTxState({ status: 'wrong_chain', account, actualChainId: chainId });
        return;
      }
      await executeSimulation(account);
    } catch (err) {
      const message =
        err instanceof Error && err.message.trim().length > 0
          ? err.message
          : 'Wallet connection cancelled';
      setTxState({ status: 'disconnected', noWalletDetected: false });
      if (message.toLowerCase().includes('reject') || message.toLowerCase().includes('cancel')) {
        return;
      }
    }
  }, [executeSimulation, networkMeta.chainId]);

  const handleSwitchChain = useCallback(async () => {
    if (txState.status !== 'wrong_chain') return;
    const provider = getInjectedEip1193Provider();
    if (!provider) {
      setTxState({ status: 'disconnected', noWalletDetected: true });
      return;
    }

    try {
      await switchWalletChain(provider, market.chain);
      await executeSimulation(txState.account);
    } catch (err) {
      const reason =
        err instanceof Error && err.message.trim().length > 0
          ? err.message
          : `Could not switch to ${networkMeta.name}`;
      setTxState({ status: 'failed', account: txState.account, reason });
    }
  }, [executeSimulation, market.chain, networkMeta.name, txState]);

  const handleSignAction = useCallback(async () => {
    if (txState.status !== 'passed') return;

    const nowMs = Date.now();
    if (!canSignTransaction(txState, nowMs)) {
      setTxState(expireSimulationIfStale(txState, nowMs));
      return;
    }

    const provider = getInjectedEip1193Provider();
    if (!provider) {
      setTxState({ status: 'disconnected', noWalletDetected: true });
      return;
    }

    const { account, simulation, approvalStep } = txState;

    // Step 1/2: Exact-amount ERC-20 approve (NEVER maxUint256)
    if (approvalStep === 'approve_needed' && simulation.approveCalldata) {
      try {
        const approveTxHash = (await provider.request({
          method: 'eth_sendTransaction',
          params: [
            {
              from: account,
              to: simulation.encodedTx.token.address,
              data: simulation.approveCalldata,
            },
          ],
        })) as Hex;

        setTxState({
          status: 'pending',
          account,
          simulation,
          txHash: approveTxHash,
          step: 'approve',
        });

        const receipt = await waitForTransactionReceipt(provider, approveTxHash);
        if (receipt.status === 'reverted') {
          setTxState({
            status: 'failed',
            account,
            reason: 'Token approval transaction reverted',
            balanceRaw: simulation.balanceRaw,
          });
          return;
        }
        if (receipt.status === 'timeout') {
          setTxState({
            status: 'tx_timeout',
            account,
            simulation,
            txHash: approveTxHash,
            step: 'approve',
          });
          return;
        }

        // Approval confirmed: mandatory re-simulation of the real defense TX before 2/2 Sign
        await executeSimulation(account, { postApproveTxHash: approveTxHash });
      } catch (err) {
        const reason =
          err instanceof Error && err.message.trim().length > 0
            ? err.message
            : 'Approval signature rejected';
        setTxState({
          status: 'failed',
          account,
          reason,
          balanceRaw: simulation.balanceRaw,
        });
      }
      return;
    }

    // Step 2/2 (or single step when already approved): Sign ERC-8021 suffixed defense tx
    try {
      const txHash = (await provider.request({
        method: 'eth_sendTransaction',
        params: [
          {
            from: account,
            to: simulation.encodedTx.targetContract,
            data: simulation.encodedTx.fullCalldata,
          },
        ],
      })) as Hex;

      setTxState({
        status: 'pending',
        account,
        simulation,
        txHash,
        step: 'defense',
      });

      const receipt = await waitForTransactionReceipt(provider, txHash);
      if (receipt.status === 'reverted') {
        setTxState({
          status: 'failed',
          account,
          reason: 'Transaction reverted on chain',
          balanceRaw: simulation.balanceRaw,
        });
        return;
      }
      if (receipt.status === 'timeout') {
        setTxState({
          status: 'tx_timeout',
          account,
          simulation,
          txHash,
          step: 'defense',
        });
        return;
      }

      setTxState({
        status: 'confirmed',
        account,
        simulation,
        txHash,
      });
    } catch (err) {
      const reason =
        err instanceof Error && err.message.trim().length > 0
          ? err.message
          : 'Transaction signature rejected';
      setTxState({
        status: 'failed',
        account,
        reason,
        balanceRaw: simulation.balanceRaw,
      });
    }
  }, [executeSimulation, txState]);

  const handleCopyContract = useCallback(async () => {
    const addr = onChainCfg.targetContract;
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(addr);
      }
    } catch {
      // Clipboard may be unavailable in restricted contexts
    }
    setAddressCopied(true);
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
    }
    copyTimerRef.current = window.setTimeout(() => {
      setAddressCopied(false);
      copyTimerRef.current = null;
    }, 1800);
  }, [onChainCfg.targetContract]);

  if (!open) return null;

  const drawerTitle =
    selectedAction === 'repay'
      ? copy.drawerTitleRepay(amountText, activeToken.symbol, market.protocolName)
      : copy.drawerTitleAdd(amountText, activeToken.symbol, market.protocolName);

  const functionDisplay =
    onChainCfg.protocol === 'tydro'
      ? selectedAction === 'repay'
        ? `repay(${activeToken.symbol}, ${amountText})`
        : `supply(${activeToken.symbol}, ${amountText})`
      : selectedAction === 'repay'
        ? `repay(${activeToken.symbol}, ${amountText})`
        : `supplyCollateral(${activeToken.symbol}, ${amountText})`;

  const activeStep: 1 | 2 | 3 =
    txState.status === 'disconnected' || txState.status === 'wrong_chain'
      ? 1
      : txState.status === 'simulating' ||
          txState.status === 'failed' ||
          txState.status === 'stale'
        ? 2
        : 3;

  const isFailed = txState.status === 'failed';
  const hfBeforeText = formatHf(analysis.hf);
  const hfAfterNum =
    txState.status === 'passed' ||
    txState.status === 'pending' ||
    txState.status === 'tx_timeout' ||
    txState.status === 'confirmed'
      ? txState.simulation.hfAfter
      : analysis.targetHf;
  const hfAfterText = formatHf(hfAfterNum);

  const segments = buildRulerSegments(analysis.targetHf, market.isEMode);
  const beforePct = computeMarkerPct(analysis.hf, analysis.targetHf, analysis.isZeroDebt);
  const afterPct = computeMarkerPct(hfAfterNum, analysis.targetHf, false);

  const balanceRaw =
    txState.status === 'passed' ||
    txState.status === 'pending' ||
    txState.status === 'tx_timeout' ||
    txState.status === 'confirmed'
      ? txState.simulation.balanceRaw
      : txState.status === 'stale'
        ? txState.previousSimulation.balanceRaw
        : txState.status === 'failed'
          ? txState.balanceRaw
          : undefined;

  const networkFeeDisplay = (() => {
    if (txState.status === 'disconnected' || txState.status === 'wrong_chain') {
      return copy.drawerNetworkFeePending;
    }
    if (txState.status === 'simulating') {
      return copy.drawerNetworkFeeEstimating;
    }
    if (
      txState.status === 'passed' ||
      txState.status === 'pending' ||
      txState.status === 'tx_timeout' ||
      txState.status === 'confirmed'
    ) {
      return copy.drawerNetworkFeeAbout(formatNetworkFeeUsd(txState.simulation.networkFeeUsd));
    }
    if (txState.status === 'stale') {
      return copy.drawerNetworkFeeAbout(
        formatNetworkFeeUsd(txState.previousSimulation.networkFeeUsd),
      );
    }
    return '-';
  })();

  const isAlreadyApproved =
    (txState.status === 'passed' && txState.approvalStep !== 'approve_needed') ||
    txState.status === 'confirmed';
  const isApproveNeeded = txState.status === 'passed' && txState.approvalStep === 'approve_needed';

  const primaryCta = (() => {
    switch (txState.status) {
      case 'disconnected':
        return {
          label: copy.drawerCtaConnect,
          disabled: false,
          onClick: handleConnectAndSimulate,
        };
      case 'wrong_chain':
        return {
          label: copy.drawerCtaSwitchChain(networkMeta.name),
          disabled: false,
          onClick: handleSwitchChain,
        };
      case 'simulating':
        return {
          label: copy.drawerCtaSimulating,
          disabled: true,
          onClick: () => {},
        };
      case 'passed': {
        if (txState.approvalStep === 'approve_needed') {
          return {
            label: copy.drawerCtaApproveStep(amountText, activeToken.symbol),
            disabled: false,
            onClick: handleSignAction,
          };
        }
        if (txState.approvalStep === 'approved_ready') {
          return {
            label:
              selectedAction === 'repay'
                ? copy.drawerCtaSignStepRepay
                : copy.drawerCtaSignStepAdd,
            disabled: false,
            onClick: handleSignAction,
          };
        }
        return {
          label: copy.drawerCtaSignInWallet,
          disabled: false,
          onClick: handleSignAction,
        };
      }
      case 'failed':
        return null;
      case 'stale':
      case 'tx_timeout':
        return {
          label: copy.drawerCtaResimulate,
          disabled: false,
          onClick: () => void executeSimulation(txState.account),
        };
      case 'pending':
        return {
          label: copy.drawerCtaConfirming,
          disabled: true,
          onClick: () => {},
        };
      case 'confirmed':
        return {
          label: copy.drawerCtaDone,
          disabled: false,
          onClick: onClose,
        };
    }
  })();

  const failureKind =
    txState.status === 'failed'
      ? classifySimulationFailure(txState.reason, selectedAction)
      : null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="defense-drawer-title"
      data-drawer-state={txState.status}
      className="fixed inset-0 z-50 flex items-end justify-center lg:items-stretch lg:justify-end"
    >
      {/* 40% Dim Backdrop */}
      <div
        aria-hidden="true"
        onClick={onClose}
        className="fixed inset-0 bg-[#191F28]/40 transition-opacity"
      />

      {/* Bottom Sheet (390px, max 92vh) / Right Drawer (1440px, 440px) */}
      <div className="relative z-10 flex max-h-[92vh] w-full flex-col overflow-hidden rounded-t-[20px] bg-white shadow-2xl lg:h-full lg:max-h-none lg:w-[440px] lg:rounded-none lg:border-l lg:border-[#E5E8EB]">
        {/* Mobile Grab Handle */}
        <div className="flex justify-center pt-2.5 pb-1 lg:hidden" aria-hidden="true">
          <div className="h-1 w-10 rounded-full bg-[#D0D5DD]" />
        </div>

        {/* Drawer Header */}
        <div className="border-b border-[#E5E8EB] px-5 pt-2.5 pb-3 lg:pt-5 lg:pb-4">
          <div className="flex items-start justify-between gap-3">
            <div className="min-w-0">
              <h2
                id="defense-drawer-title"
                className="text-[18px] font-bold leading-snug tracking-[-0.015em] text-[#191F28] tabular-nums"
              >
                {drawerTitle}
              </h2>
              <p className="mt-0.5 text-[13px] text-[#6B7684]">{copy.drawerSubtitle}</p>
            </div>
            <button
              type="button"
              id="drawer-close-btn"
              aria-label={copy.drawerCloseLabel}
              onClick={onClose}
              className="-mr-1.5 -mt-1 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-[#6B7684] transition-colors hover:bg-[#F2F4F6] hover:text-[#191F28]"
            >
              <CloseIcon className="h-4 w-4" />
            </button>
          </div>

          {/* Step Bar: Preview · Simulate · Sign */}
          <div
            aria-label="Transaction progress steps"
            className="mt-2.5 flex items-center gap-1.5 text-[12.5px]"
          >
            <span
              className={
                activeStep === 1 ? 'font-semibold text-[#191F28]' : 'font-medium text-[#8B95A1]'
              }
            >
              {copy.drawerStepPreview}
            </span>
            <span className="text-[#C5CCD6]" aria-hidden="true">
              ·
            </span>
            <span
              className={
                activeStep === 2 ? 'font-semibold text-[#191F28]' : 'font-medium text-[#8B95A1]'
              }
            >
              {copy.drawerStepSimulate}
            </span>
            <span className="text-[#C5CCD6]" aria-hidden="true">
              ·
            </span>
            <span
              className={
                activeStep === 3 ? 'font-semibold text-[#191F28]' : 'font-medium text-[#8B95A1]'
              }
            >
              {copy.drawerStepSign}
            </span>
          </div>
        </div>

        {/* Scrollable Content */}
        <div className="flex-1 space-y-2.5 overflow-y-auto px-5 py-2.5 lg:space-y-4 lg:py-5">
          {/* Before / After HF Comparison + Mini HF Ruler */}
          <div className="rounded-xl border border-[#E5E8EB] bg-[#F8F9FB] p-3 lg:my-0.5 lg:p-5">
            <div className="flex items-baseline justify-between gap-2">
              <div className="text-[22px] font-bold tracking-[-0.02em] text-[#191F28] tabular-nums">
                <span>HF {hfBeforeText}</span>
                <span className="mx-1.5 font-semibold text-[#8B95A1]">→</span>
                <span className={isFailed ? 'text-[#6B7684]' : 'text-[#087A52]'}>
                  {hfAfterText}
                </span>
              </div>
              <span className="text-[12px] font-medium text-[#6B7684]">
                {market.chainName} · {market.pairLabel}
              </span>
            </div>

            {/* Mini HF Ruler */}
            <div className="mt-3 lg:mt-3.5">
              <div className="relative">
                <div className="relative flex h-2.5 overflow-hidden rounded-full border border-[#E5E8EB]">
                  {segments.map((seg, index) => (
                    <div
                      key={`${seg.tier}-${index}`}
                      className={index < segments.length - 1 ? 'h-full border-r border-white' : 'h-full'}
                      style={{
                        width: `${seg.widthPct}%`,
                        backgroundColor: MINI_TRACK_BG[seg.tier],
                      }}
                    />
                  ))}
                </div>

                {/* Connecting delta highlight */}
                {afterPct > beforePct && (
                  <div
                    aria-hidden="true"
                    className={`pointer-events-none absolute top-1/2 h-1 -translate-y-1/2 rounded-full ${
                      isFailed ? 'bg-[#8B95A1]/35' : 'bg-[#3A4BE0]/50'
                    }`}
                    style={{
                      left: `${beforePct}%`,
                      width: `${Math.max(2, afterPct - beforePct)}%`,
                    }}
                  />
                )}

                {/* Before Marker */}
                <div
                  aria-hidden="true"
                  className="pointer-events-none absolute top-1/2 -translate-x-1/2 -translate-y-1/2"
                  style={{ left: `${beforePct}%` }}
                >
                  <div className="h-3 w-3 rounded-full border-2 border-[#6B7684] bg-white" />
                </div>

                {/* After Marker */}
                <div
                  aria-hidden="true"
                  className="pointer-events-none absolute top-1/2 -translate-x-1/2 -translate-y-1/2"
                  style={{ left: `${afterPct}%` }}
                >
                  <div
                    className={`h-3.5 w-3.5 rounded-full border-[2.5px] bg-white shadow-xs ${
                      isFailed ? 'border-[#8B95A1]' : 'border-[#3A4BE0]'
                    }`}
                  />
                </div>
              </div>

              <div className="mt-1.5 flex items-center justify-between text-[11px] font-medium text-[#6B7684] tabular-nums">
                <span>1.00</span>
                <span>{analysis.targetHf.toFixed(2)}</span>
              </div>
            </div>
          </div>

          {/* 7 Detail Rows */}
          <dl className="divide-y divide-[#F2F4F6] text-[13px]">
            {/* 1. Contract (2 lines, Unicode ellipsis, no comma) */}
            <div className="flex items-start justify-between gap-3 py-1.5 lg:py-2.5">
              <dt className="shrink-0 text-[#6B7684]">{copy.drawerRowContract}</dt>
              <dd className="text-right">
                <div className="font-medium text-[#191F28]">{onChainCfg.contractLabel}</div>
                <div className="mt-0.5 flex items-center justify-end gap-1">
                  <code className="font-mono-code text-[12px] text-[#6B7684]">
                    {shortenAddress(onChainCfg.targetContract)}
                  </code>
                  <button
                    type="button"
                    onClick={handleCopyContract}
                    aria-label={copy.drawerCopyAddressLabel}
                    title={addressCopied ? copy.drawerAddressCopied : copy.drawerCopyAddressLabel}
                    className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[#6B7684] transition-colors hover:bg-[#F2F4F6] hover:text-[#191F28]"
                  >
                    {addressCopied ? (
                      <CheckIcon className="h-3.5 w-3.5 text-[#087A52]" />
                    ) : (
                      <CopyIcon className="h-3.5 w-3.5" />
                    )}
                  </button>
                  <a
                    href={getExplorerAddressUrl(market.chain, onChainCfg.targetContract)}
                    target="_blank"
                    rel="noopener noreferrer"
                    aria-label={copy.drawerExplorerLinkLabel(networkMeta.explorerName)}
                    title={copy.drawerExplorerLinkLabel(networkMeta.explorerName)}
                    className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[#6B7684] transition-colors hover:bg-[#F2F4F6] hover:text-[#191F28]"
                  >
                    <ExternalLinkIcon className="h-3.5 w-3.5" />
                  </a>
                </div>
              </dd>
            </div>

            {/* 2. Function */}
            <div className="flex items-start justify-between gap-3 py-1.5 lg:py-2.5">
              <dt className="shrink-0 text-[#6B7684]">{copy.drawerRowFunction}</dt>
              <dd className="min-w-0 text-right">
                <code className="font-mono-code break-all text-[12px] font-medium text-[#191F28]">
                  {functionDisplay}
                </code>
              </dd>
            </div>

            {/* 3. You pay */}
            <div className="flex items-start justify-between gap-3 py-1.5 lg:py-2.5">
              <dt className="shrink-0 text-[#6B7684]">{copy.drawerRowYouPay}</dt>
              <dd className="text-right tabular-nums">
                <div className="font-semibold text-[#191F28]">
                  {amountText} {activeToken.symbol}
                  {activeToken.refPriceUsd !== 1 && (
                    <span className="ml-1 text-[12px] font-normal text-[#6B7684]">
                      ({formatUsd(usdAmount)})
                    </span>
                  )}
                </div>
                {balanceRaw !== undefined && (
                  <div className="mt-0.5 text-[12px] font-normal text-[#6B7684]">
                    {copy.drawerBalanceLabel(
                      formatTokenAmountDisplay(balanceRaw, activeToken),
                      activeToken.symbol,
                    )}
                  </div>
                )}
                {effectivePriceSource === 'snapshot' && (
                  <div className="mt-0.5 text-[11.5px] font-normal text-[#8B95A1]">
                    {copy.drawerSnapshotPriceNote}
                  </div>
                )}
              </dd>
            </div>

            {/* 4. Token approval */}
            <div className="flex items-start justify-between gap-3 py-1.5 lg:py-2.5">
              <dt className="shrink-0 text-[#6B7684]">{copy.drawerRowApproval}</dt>
              <dd className="text-right font-medium text-[#191F28] tabular-nums">
                <div>{copy.drawerExactApprovalText(amountText, activeToken.symbol)}</div>
                {isAlreadyApproved && (
                  <div className="mt-0.5 text-[12px] font-normal text-[#6B7684]">
                    {copy.drawerAlreadyApprovedNote}
                  </div>
                )}
                {isApproveNeeded && (
                  <div className="mt-0.5 text-[12px] font-normal text-[#6B7684]">
                    {copy.drawerApprovalNeededFirstNote}
                  </div>
                )}
              </dd>
            </div>

            {/* 5. Builder code (only when one is configured) */}
            {builderCode && (
              <div className="py-1.5 lg:py-2.5">
                <div className="flex items-center justify-between gap-3">
                  <dt className="shrink-0 text-[#6B7684]">{copy.drawerRowBuilderCode}</dt>
                  <dd className="flex items-center justify-end gap-1.5 text-right font-medium text-[#191F28]">
                    <span>{copy.drawerBuilderCodeTag}</span>
                    <button
                      type="button"
                      id="builder-code-info-btn"
                      aria-expanded={builderInfoOpen}
                      onClick={() => setBuilderInfoOpen((prev) => !prev)}
                      className="inline-flex items-center gap-0.5 rounded-md px-1.5 py-0.5 text-[12px] font-medium text-[#6B7684] transition-colors hover:bg-[#F2F4F6] hover:text-[#191F28]"
                    >
                      <InfoIcon className="h-3.5 w-3.5" />
                      <span>{copy.drawerBuilderCodeInfoBtn}</span>
                    </button>
                  </dd>
                </div>
                {builderInfoOpen && (
                  <div className="mt-2 rounded-lg border border-[#E5E8EB] bg-[#F8F9FB] px-3 py-2 text-[12px] leading-relaxed text-[#6B7684]">
                    <p>{copy.drawerBuilderCodeDesc}</p>
                    <p className="font-mono-code mt-1 text-[11px] text-[#4B5563]">
                      code: {builderCode} · schema 0 · 0x8021
                    </p>
                  </div>
                )}
              </div>
            )}

            {/* 6. SuperGuard fee */}
            <div className="flex items-center justify-between gap-3 py-1.5 lg:py-2.5">
              <dt className="shrink-0 text-[#6B7684]">{copy.drawerRowSuperGuardFee}</dt>
              <dd className="font-semibold text-[#191F28] tabular-nums">$0</dd>
            </div>

            {/* 7. Network fee */}
            <div className="flex items-center justify-between gap-3 py-1.5 lg:py-2.5">
              <dt className="shrink-0 text-[#6B7684]">{copy.drawerRowNetworkFee}</dt>
              <dd
                className={`text-right tabular-nums ${
                  txState.status === 'passed' || txState.status === 'confirmed'
                    ? 'font-medium text-[#191F28]'
                    : 'font-normal text-[#6B7684]'
                }`}
              >
                {networkFeeDisplay}
              </dd>
            </div>
          </dl>

          {/* Single-Lock Trust Line (1 clean line) */}
          <div className="flex items-center gap-2 rounded-xl border border-[#E5E8EB] bg-[#F8F9FB] px-3 py-2 text-[12px] leading-snug text-[#6B7684]">
            <LockIcon className="h-3.5 w-3.5 shrink-0 text-[#6B7684]" />
            <span>{copy.drawerTrustLine(market.protocolName)}</span>
          </div>
        </div>

        {/* Sticky Footer: Status Banner + Action CTA */}
        <div className="space-y-2 border-t border-[#E5E8EB] bg-white px-5 py-3 lg:space-y-2.5 lg:py-4">
          {/* State Status Line */}
          {txState.status === 'disconnected' && txState.noWalletDetected && (
            <div
              role="status"
              className="rounded-lg border border-[#9A5200]/20 bg-[#9A5200]/5 px-3 py-2 text-[12.5px] leading-snug text-[#9A5200]"
            >
              {copy.drawerNoWalletDetected}
            </div>
          )}

          {txState.status === 'wrong_chain' && (
            <div
              role="status"
              className="rounded-lg border border-[#9A5200]/20 bg-[#9A5200]/5 px-3 py-2 text-[12.5px] leading-snug text-[#9A5200]"
            >
              {copy.drawerWrongChainBanner(
                txState.actualChainId,
                networkMeta.name,
                networkMeta.chainId,
              )}
            </div>
          )}

          {txState.status === 'passed' && (
            <div
              role="status"
              id="drawer-sim-passed-banner"
              className="rounded-lg border border-[#087A52]/20 bg-[#087A52]/8 px-3 py-2 text-[12.5px] font-medium leading-snug text-[#087A52]"
            >
              {txState.simulation.defenseSimulated
                ? copy.drawerSimPassedBanner
                : copy.drawerSimApprovalOnlyBanner}
            </div>
          )}

          {txState.status === 'failed' && failureKind !== null && (
            <div
              role="alert"
              id="drawer-sim-failed-banner"
              className="space-y-1.5 rounded-lg border border-[#C4262D]/20 bg-[#C4262D]/8 px-3 py-2.5"
            >
              <p className="text-[12.5px] font-medium leading-snug text-[#C4262D]">
                {copy.drawerFailurePlainSummary(
                  failureKind,
                  activeToken.symbol,
                  market.protocolName,
                )}
              </p>
              <div>
                <button
                  type="button"
                  id="drawer-tech-detail-toggle"
                  aria-expanded={techDetailOpen}
                  onClick={() => setTechDetailOpen((prev) => !prev)}
                  className="inline-flex items-center gap-1 text-[11.5px] font-medium text-[#6B7684] transition-colors hover:text-[#191F28]"
                >
                  <span>{copy.drawerTechDetailLabel}</span>
                  <ChevronDownIcon
                    className={`h-3 w-3 transition-transform duration-150 ${
                      techDetailOpen ? 'rotate-180' : ''
                    }`}
                  />
                </button>
                {techDetailOpen && (
                  <pre className="font-mono-code mt-1.5 overflow-x-auto whitespace-pre-wrap break-all rounded-md border border-[#E5E8EB] bg-white/80 px-2.5 py-1.5 text-[11px] leading-relaxed text-[#6B7684]">
                    {txState.reason}
                  </pre>
                )}
              </div>
            </div>
          )}

          {txState.status === 'stale' && (
            <div
              role="status"
              id="drawer-sim-stale-banner"
              className="rounded-lg border border-[#9A5200]/20 bg-[#9A5200]/8 px-3 py-2 text-[12.5px] font-medium leading-snug text-[#9A5200]"
            >
              {txState.staleReason === 'inputs_changed'
                ? copy.drawerStaleInputBanner
                : copy.drawerStaleTimeoutBanner}
            </div>
          )}

          {txState.status === 'pending' && (
            <div
              role="status"
              className="flex items-center justify-between gap-2 rounded-lg border border-[#3A4BE0]/20 bg-[#3A4BE0]/5 px-3 py-2 text-[12.5px] font-medium text-[#3A4BE0]"
            >
              <span>
                {txState.step === 'approve'
                  ? copy.drawerPendingApproveBanner
                  : copy.drawerPendingDefenseBanner}
              </span>
              <a
                href={getExplorerTxUrl(market.chain, txState.txHash)}
                target="_blank"
                rel="noopener noreferrer"
                className="shrink-0 underline"
              >
                {copy.drawerViewTxLink(networkMeta.explorerName)}
              </a>
            </div>
          )}

          {txState.status === 'tx_timeout' && (
            <div
              role="status"
              id="drawer-tx-timeout-banner"
              className="space-y-1 rounded-lg border border-[#9A5200]/20 bg-[#9A5200]/8 px-3 py-2 text-[12.5px] font-medium leading-snug text-[#9A5200]"
            >
              <p>{copy.drawerTxTimeoutBanner}</p>
              <a
                href={getExplorerTxUrl(market.chain, txState.txHash)}
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex items-center gap-1 font-mono-code text-[12px] underline"
              >
                <span>{shortenAddress(txState.txHash)}</span>
                <ExternalLinkIcon className="h-3 w-3" />
              </a>
            </div>
          )}

          {txState.status === 'confirmed' && (
            <div
              role="status"
              className="flex items-center justify-between gap-2 rounded-lg border border-[#087A52]/20 bg-[#087A52]/8 px-3 py-2 text-[12.5px] font-medium text-[#087A52]"
            >
              <span>{copy.drawerConfirmedBanner(networkMeta.explorerName)}</span>
              <a
                href={getExplorerTxUrl(market.chain, txState.txHash)}
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex shrink-0 items-center gap-1 underline"
              >
                <span>{shortenAddress(txState.txHash)}</span>
                <ExternalLinkIcon className="h-3 w-3" />
              </a>
            </div>
          )}

          {/* Primary CTA Button (hidden in failed state, replaced by 2 equal-weight buttons) */}
          {primaryCta !== null && (
            <>
              <button
                type="button"
                id="drawer-primary-cta"
                disabled={primaryCta.disabled}
                onClick={primaryCta.onClick}
                className={`inline-flex h-12 w-full items-center justify-center gap-2 rounded-xl px-5 text-[15px] font-semibold transition-all duration-150 ${
                  primaryCta.disabled
                    ? 'cursor-not-allowed bg-[#E5E8EB] text-[#8B95A1]'
                    : 'bg-[#3A4BE0] text-white hover:bg-[#2F3FC9] active:scale-[0.995]'
                }`}
              >
                {txState.status === 'simulating' || txState.status === 'pending' ? (
                  <span
                    aria-hidden="true"
                    className="inline-block h-4 w-4 animate-spin rounded-full border-2 border-[#8B95A1] border-t-transparent"
                  />
                ) : null}
                <span>{primaryCta.label}</span>
              </button>

              {isApproveNeeded && (
                <p
                  id="drawer-approve-next-hint"
                  className="text-center text-[12px] font-medium text-[#6B7684] tabular-nums"
                >
                  {selectedAction === 'repay'
                    ? copy.drawerApproveNextRepayNote(amountText, activeToken.symbol)
                    : copy.drawerApproveNextAddNote(amountText, activeToken.symbol)}
                </p>
              )}
            </>
          )}

          {/* Failed State: Two Equal-Weight Actionable Buttons */}
          {txState.status === 'failed' && (
            <div className="grid grid-cols-2 gap-2.5 pt-0.5">
              <button
                type="button"
                id="drawer-change-amount-btn"
                onClick={onChangeAmount}
                className="inline-flex h-11 items-center justify-center rounded-xl border-[1.5px] border-[#3A4BE0] bg-white px-3 text-[14px] font-semibold text-[#3A4BE0] transition-colors duration-150 hover:bg-[#3A4BE0]/5 active:scale-[0.995]"
              >
                {copy.drawerChangeAmountLink}
              </button>
              <button
                type="button"
                id="drawer-retry-sim-btn"
                onClick={() => void executeSimulation(txState.account)}
                className="inline-flex h-11 items-center justify-center rounded-xl border border-[#D0D5DD] bg-[#F8F9FB] px-3 text-[14px] font-semibold text-[#191F28] transition-colors duration-150 hover:bg-[#F2F4F6] active:scale-[0.995]"
              >
                {copy.drawerRetrySimLink}
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
