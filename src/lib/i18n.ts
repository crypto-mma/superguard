import type { SimulationFailureKind } from './defenseTx';
import type { VolRegime } from './markets';
import type { RiskTier } from './math';
import type { Lang } from './urlState';

export interface VerdictParts {
  lead: string;
  tierSuffix: string;
}

export interface VerdictInput {
  hfText: string;
  p20dText: string;
  tier: RiskTier;
  isZeroDebt: boolean;
  isLiquidatable: boolean;
}

export interface CopySet {
  noWalletBadge: string;
  openSourceBadge: string;
  subtitle: string;
  networkLabel: string;
  marketLabel: string;
  collateralLabel: string;
  debtLabel: string;
  volRegimeLabel: string;
  volNormal: string;
  volHigh: string;
  autoVolNote: (pct: number) => string;
  volAssumptionLine: (volRegime: VolRegime, isCorrelated: boolean, sigmaPct: number) => string;
  cardVolChip: (volRegime: VolRegime, isCorrelated: boolean, sigmaPct: number) => string;
  liquidationLabel: string;
  targetLabel: (hf: string) => string;
  cardLiquidationWord: string;
  cardTargetWord: string;
  dropBufferText: (pct: string) => string;
  liquidatableBufferText: string;
  zeroDebtBufferText: string;
  risk5dTitle: string;
  risk20dTitle: string;
  twoWaysTitle: (targetHf: string) => string;
  targetSelectorLabel: string;
  repayTitle: string;
  addCollateralTitle: string;
  lessCapitalBadge: (pct: number) => string;
  needsAsset: (asset: string) => string;
  alreadyAboveTarget: (targetHf: string) => string;
  penaltyPlainLine: (usdText: string, rateText: string) => string;
  previewRepayBtn: (usdText: string) => string;
  previewTopUpBtn: (usdText: string) => string;
  previewOptionalNote: string;
  drawerTitleRepay: (amountText: string, symbol: string, protocol: string) => string;
  drawerTitleAdd: (amountText: string, symbol: string, protocol: string) => string;
  drawerSubtitle: string;
  drawerStepPreview: string;
  drawerStepSimulate: string;
  drawerStepSign: string;
  drawerCloseLabel: string;
  drawerCopyAddressLabel: string;
  drawerAddressCopied: string;
  drawerExplorerLinkLabel: (explorerName: string) => string;
  drawerRowContract: string;
  drawerRowFunction: string;
  drawerRowYouPay: string;
  drawerRowApproval: string;
  drawerRowBuilderCode: string;
  drawerRowSuperGuardFee: string;
  drawerRowNetworkFee: string;
  drawerBalanceLabel: (balanceText: string, symbol: string) => string;
  drawerSnapshotPriceNote: string;
  drawerExactApprovalText: (amountText: string, symbol: string) => string;
  drawerAlreadyApprovedNote: string;
  drawerApprovalNeededFirstNote: string;
  drawerApproveNextRepayNote: (amountText: string, symbol: string) => string;
  drawerApproveNextAddNote: (amountText: string, symbol: string) => string;
  drawerBuilderCodeTag: string;
  drawerBuilderCodeInfoBtn: string;
  drawerBuilderCodeDesc: string;
  drawerNetworkFeePending: string;
  drawerNetworkFeeEstimating: string;
  drawerNetworkFeeAbout: (feeText: string) => string;
  drawerTrustLine: (protocol: string) => string;
  drawerCtaConnect: string;
  drawerCtaSwitchChain: (chainName: string) => string;
  drawerCtaSimulating: string;
  drawerCtaSignInWallet: string;
  drawerCtaApproveStep: (amountText: string, symbol: string) => string;
  drawerCtaSignStepRepay: string;
  drawerCtaSignStepAdd: string;
  drawerCtaSignDisabled: string;
  drawerCtaResimulate: string;
  drawerCtaConfirming: string;
  drawerCtaDone: string;
  drawerNoWalletDetected: string;
  drawerWrongChainBanner: (actualChainId: number, expectedChainName: string, expectedChainId: number) => string;
  drawerSimPassedBanner: string;
  drawerSimApprovalOnlyBanner: string;
  drawerFailurePlainSummary: (
    kind: SimulationFailureKind,
    symbol: string,
    protocol: string,
  ) => string;
  drawerTechDetailLabel: string;
  drawerTxTimeoutBanner: string;
  drawerStaleTimeoutBanner: string;
  drawerStaleInputBanner: string;
  drawerPendingApproveBanner: string;
  drawerPendingDefenseBanner: string;
  drawerConfirmedBanner: (explorerName: string) => string;
  drawerChangeAmountLink: string;
  drawerRetrySimLink: string;
  drawerViewTxLink: (explorerName: string) => string;
  howCalculated: string;
  downloadCardBtn: string;
  exportingCardBtn: string;
  copyLinkBtn: string;
  disclaimerLine: string;
  toastLinkCopied: string;
  toastCardDownloaded: string;
  toastCardFailed: string;
  riskTierWord: Record<RiskTier, string>;
  verdictParts: (input: VerdictInput) => VerdictParts;
  cardDropBuffer: (pct: string, isLiquidatable: boolean, isZeroDebt: boolean) => string;
  card5dLabel: string;
  card20dLabel: string;
  cardRepayPrefix: string;
  cardAddPrefix: string;
  cardSnapshotPrefix: string;
  cardModelEstimate: string;
  cardNotAdvice: string;
  calcHfLine: string;
  calcBufferLine: string;
  calcProbLine: (sigmaPct: number) => string;
  calcDefenseLine: (ltPct: string, targetHf: string) => string;
  calcPenaltyAaveLine: (rateText: string, usdText: string, debtText: string, isEMode: boolean) => string;
  calcPenaltyMorphoLine: (rateText: string, usdText: string, debtText: string) => string;
  calcMarketParamsLine: (
    thresholdLabel: string,
    ltPct: string,
    maxLtvText: string | null,
    penaltyText: string,
  ) => string;
  tgCardTitle: string;
  tgCardDesc: string;
  tgPreviewBadge: string;
  tgAddressLabel: string;
  tgAddressPlaceholder: string;
  tgAddressInvalidError: string;
  tgThresholdLabel: string;
  tgAlreadyBelowLabel: string;
  tgPreviewHeaderMeta: string;
  tgPreviewCaption: string;
  tgCopyCommandBtn: string;
  tgCopiedBtn: string;
  tgOpenBotLink: (handle: string) => string;
  tgCardFooter: string;
  tgDismissStripLabel: string;
}

const EN_COPY: CopySet = {
  noWalletBadge: 'No wallet needed to calculate',
  openSourceBadge: 'Open source',
  subtitle: 'Check lending liquidation risk and capital-efficient defense in 3 seconds',
  networkLabel: 'Network',
  marketLabel: 'Market',
  collateralLabel: 'Collateral USD',
  debtLabel: 'Debt USD',
  volRegimeLabel: 'Volatility regime',
  volNormal: 'Normal 50%',
  volHigh: 'High vol 80%',
  autoVolNote: (pct) => `Correlated pair: relative volatility ${pct}% auto-applied`,
  volAssumptionLine: (volRegime, isCorrelated, sigmaPct) => {
    if (isCorrelated) return `Correlated pair volatility (${sigmaPct}%)`;
    return volRegime === 'normal'
      ? `Normal volatility (${sigmaPct}%)`
      : `High volatility (${sigmaPct}%)`;
  },
  cardVolChip: (volRegime, isCorrelated, sigmaPct) => {
    if (isCorrelated) return `Pair vol ${sigmaPct}%`;
    return volRegime === 'normal' ? `Normal vol ${sigmaPct}%` : `High vol ${sigmaPct}%`;
  },
  liquidationLabel: '1.00 Liquidation',
  targetLabel: (hf) => `${hf} Target`,
  cardLiquidationWord: 'Liquidation',
  cardTargetWord: 'Target',
  dropBufferText: (pct) => `${pct} drop buffer to liquidation`,
  liquidatableBufferText: '0.0% buffer (liquidatable now)',
  zeroDebtBufferText: 'No active debt (safe)',
  risk5dTitle: '5-Day Liquidation Risk',
  risk20dTitle: '20-Day Liquidation Risk',
  twoWaysTitle: (targetHf) => `Two ways to reach HF ${targetHf}`,
  targetSelectorLabel: 'Target HF',
  repayTitle: 'Repay Debt',
  addCollateralTitle: 'Add Collateral',
  lessCapitalBadge: (pct) => `${pct}% less capital`,
  needsAsset: (asset) => `Needs ${asset}`,
  alreadyAboveTarget: (targetHf) => `Already at or above HF ${targetHf}. No defense capital needed.`,
  penaltyPlainLine: (usdText, rateText) =>
    `If liquidated, you lose about ${usdText} (${rateText} penalty).`,
  previewRepayBtn: (usdText) => `Preview ${usdText} repay`,
  previewTopUpBtn: (usdText) => `Preview ${usdText} top-up`,
  previewOptionalNote: 'Optional. Nothing is sent until you sign in your wallet.',
  drawerTitleRepay: (amountText, symbol, protocol) => `Repay ${amountText} ${symbol} on ${protocol}`,
  drawerTitleAdd: (amountText, symbol, protocol) => `Add ${amountText} ${symbol} on ${protocol}`,
  drawerSubtitle: 'Preview only until you sign',
  drawerStepPreview: 'Preview',
  drawerStepSimulate: 'Simulate',
  drawerStepSign: 'Sign',
  drawerCloseLabel: 'Close transaction preview',
  drawerCopyAddressLabel: 'Copy contract address',
  drawerAddressCopied: 'Copied',
  drawerExplorerLinkLabel: (explorerName) => `View on ${explorerName}`,
  drawerRowContract: 'Contract',
  drawerRowFunction: 'Function',
  drawerRowYouPay: 'You pay',
  drawerRowApproval: 'Token approval',
  drawerRowBuilderCode: 'Builder code',
  drawerRowSuperGuardFee: 'SuperGuard fee',
  drawerRowNetworkFee: 'Network fee',
  drawerBalanceLabel: (balanceText, symbol) => `Balance: ${balanceText} ${symbol}`,
  drawerSnapshotPriceNote: 'Estimated using snapshot reference price',
  drawerExactApprovalText: (amountText, symbol) => `Exact ${amountText} ${symbol}, not unlimited`,
  drawerAlreadyApprovedNote: 'Already approved',
  drawerApprovalNeededFirstNote: 'Needed first',
  drawerApproveNextRepayNote: (amountText, symbol) => `Next: 2/2 Repay ${amountText} ${symbol}`,
  drawerApproveNextAddNote: (amountText, symbol) => `Next: 2/2 Add ${amountText} ${symbol}`,
  drawerBuilderCodeTag: 'ERC-8021 tag attached',
  drawerBuilderCodeInfoBtn: 'Details',
  drawerBuilderCodeDesc:
    'Marks this transaction as sent from SuperGuard. It does not change what the contract does.',
  drawerNetworkFeePending: 'Shown after simulation',
  drawerNetworkFeeEstimating: 'Estimating...',
  drawerNetworkFeeAbout: (feeText) => `About ${feeText}`,
  drawerTrustLine: (protocol) =>
    `Non-custodial · Calls the official ${protocol} contract directly`,
  drawerCtaConnect: 'Connect wallet to simulate',
  drawerCtaSwitchChain: (chainName) => `Switch to ${chainName}`,
  drawerCtaSimulating: 'Simulating...',
  drawerCtaSignInWallet: 'Sign in wallet',
  drawerCtaApproveStep: (amountText, symbol) => `1/2 Approve ${amountText} ${symbol}`,
  drawerCtaSignStepRepay: '2/2 Sign repay',
  drawerCtaSignStepAdd: '2/2 Sign top-up',
  drawerCtaSignDisabled: 'Sign unavailable',
  drawerCtaResimulate: 'Re-simulate',
  drawerCtaConfirming: 'Confirming...',
  drawerCtaDone: 'Done',
  drawerNoWalletDetected:
    'No browser wallet detected. Open in a wallet-enabled browser to simulate.',
  drawerWrongChainBanner: (actualChainId, expectedChainName, expectedChainId) =>
    `Wallet is on chain #${actualChainId}. Switch to ${expectedChainName} (${expectedChainId}) to simulate.`,
  drawerSimPassedBanner: 'Simulation passed',
  drawerSimApprovalOnlyBanner: 'Approval simulated · Defense TX will be simulated after approval',
  drawerFailurePlainSummary: (kind, symbol, protocol) => {
    switch (kind) {
      case 'no_debt':
        return `This wallet has no ${symbol} debt on ${protocol}, so there is nothing to repay. The amounts above come from the calculator, not your wallet.`;
      case 'insufficient_balance':
        return `This wallet does not have enough ${symbol} for this amount. The amounts above come from the calculator, not your wallet.`;
      case 'user_rejected':
        return 'Signature was cancelled in your wallet. Nothing was sent.';
      default:
        return `The ${protocol} contract rejected this transaction during simulation. Check your wallet position or adjust the amount.`;
    }
  },
  drawerTechDetailLabel: 'Technical detail',
  drawerTxTimeoutBanner: 'Still pending on-chain. Check the explorer or re-simulate.',
  drawerStaleTimeoutBanner: 'Quote expired after 60s · Re-simulate before signing',
  drawerStaleInputBanner: 'Inputs changed · Re-simulate before signing',
  drawerPendingApproveBanner: 'Step 1/2: Waiting for exact-amount approval confirmation...',
  drawerPendingDefenseBanner: 'Waiting for transaction confirmation...',
  drawerConfirmedBanner: (explorerName) => `Transaction confirmed · View on ${explorerName}`,
  drawerChangeAmountLink: 'Change amount',
  drawerRetrySimLink: 'Retry simulation',
  drawerViewTxLink: (explorerName) => `Open on ${explorerName}`,
  howCalculated: "How it's calculated",
  downloadCardBtn: 'Download result card (PNG)',
  exportingCardBtn: 'Generating PNG...',
  copyLinkBtn: 'Copy share link',
  disclaimerLine:
    'Snapshot 2026-12-18 KST · Public protocol docs · Model estimate · Not financial advice',
  toastLinkCopied: 'Share link copied',
  toastCardDownloaded: 'Result card PNG downloaded',
  toastCardFailed: 'PNG export failed. Please try again.',
  riskTierWord: {
    low: 'Low',
    moderate: 'Moderate',
    high: 'High',
    critical: 'Critical',
  },
  verdictParts: ({ hfText, p20dText, tier, isZeroDebt, isLiquidatable }) => {
    const tierWord = EN_COPY.riskTierWord[tier];
    if (isZeroDebt) {
      return {
        lead: 'No active debt; 20-day liquidation risk is 0%',
        tierSuffix: `(${tierWord})`,
      };
    }
    if (isLiquidatable) {
      return {
        lead: `HF ${hfText} is liquidatable now; 20-day liquidation risk is ${p20dText}`,
        tierSuffix: `(${tierWord})`,
      };
    }
    if (tier === 'low') {
      return {
        lead: `HF ${hfText} is in a safe range; 20-day liquidation risk is ${p20dText}`,
        tierSuffix: `(${tierWord})`,
      };
    }
    return {
      lead: `HF ${hfText} looks safe, but 20-day liquidation risk is ${p20dText}`,
      tierSuffix: `(${tierWord})`,
    };
  },
  cardDropBuffer: (pct, isLiquidatable, isZeroDebt) => {
    if (isZeroDebt) return 'No active debt';
    if (isLiquidatable) return 'Liquidatable now';
    return `${pct} drop buffer`;
  },
  card5dLabel: '5d risk',
  card20dLabel: '20d risk',
  cardRepayPrefix: 'Repay',
  cardAddPrefix: 'Add collateral',
  cardSnapshotPrefix: 'Snapshot',
  cardModelEstimate: 'Model estimate',
  cardNotAdvice: 'Not financial advice',
  calcHfLine: 'Health Factor (HF) = (Collateral USD x LT or LLTV) / Debt USD.',
  calcBufferLine: 'Drop buffer d_liq = max(0, 1 - 1 / HF). Barrier b = -ln(1 - d_liq).',
  calcProbLine: (sigmaPct) =>
    `Fable 5.2 discrete-monitoring barrier: b_eff = max(0, b - 0.5826 * sigma_daily), P_liq(T) = min(1, 2 * Phi(-b_eff / (sigma_ann * sqrt(T / 365) * 1.12))) at ${sigmaPct}% annualized volatility.`,
  calcDefenseLine: (ltPct, targetHf) =>
    `Repay delta_D = max(0, D - C * ${ltPct} / ${targetHf}); Add delta_C = max(0, ${targetHf} * D / ${ltPct} - C). Less capital % = (1 - delta_D / delta_C) * 100 = (1 - LT / HF_target) * 100.`,
  calcPenaltyAaveLine: (rateText, usdText, debtText, isEMode) =>
    isEMode
      ? `Liquidation penalty (Aave V3 E-Mode): ~1% penalty (${usdText} on ${debtText} debt). Aave V3 close factor applies: up to 50% of debt if HF >= 0.95, up to 100% if HF < 0.95.`
      : `Liquidation penalty (Aave V3): ~${rateText} (${usdText} on ${debtText} debt). Aave V3 close factor applies: up to 50% of debt if HF >= 0.95, up to 100% if HF < 0.95.`,
  calcPenaltyMorphoLine: (rateText, usdText, debtText) =>
    `Liquidation incentive (Morpho Blue): LIF = min(15%, 1 / (1 - 0.3 * (1 - LLTV)) - 1) = ~${rateText} (${usdText} on ${debtText} debt). Morpho Blue allows up to 100% debt liquidation.`,
  calcMarketParamsLine: (thresholdLabel, ltPct, maxLtvText, penaltyText) =>
    maxLtvText
      ? `Market parameters (Snapshot 2026-12-18 KST): Max LTV ${maxLtvText}, ${thresholdLabel} ${ltPct}, Liquidation penalty ${penaltyText}.`
      : `Market parameters (Snapshot 2026-12-18 KST): ${thresholdLabel} ${ltPct}, Liquidation incentive (LIF) ${penaltyText}.`,
  tgCardTitle: 'Telegram alert when HF drops (free test)',
  tgCardDesc:
    'This is a free test service that runs on one computer. Alerts can be late or missed, so do not rely on it as your only protection. It only reads public data: no wallet connection, no signing.',
  tgPreviewBadge: 'Preview',
  tgAddressLabel: 'Public address',
  tgAddressPlaceholder: '0x\u2026 (public address)',
  tgAddressInvalidError: "That doesn't look like a 0x address (42 characters).",
  tgThresholdLabel: 'Alert threshold',
  tgAlreadyBelowLabel: 'Already below',
  tgPreviewHeaderMeta: 'Telegram \u00B7 SuperGuard \u00B7 now',
  tgPreviewCaption: 'The alert bot is not live yet. This is what an alert will look like.',
  tgCopyCommandBtn: 'Copy /watch command',
  tgCopiedBtn: 'Copied',
  tgOpenBotLink: (handle) => `Open @${handle} \u203A`,
  tgCardFooter: 'Stop anytime with /stop. Not financial advice.',
  tgDismissStripLabel: 'Dismiss alert notice',
};

const KO_COPY: CopySet = {
  noWalletBadge: '계산엔 지갑 필요 없음',
  openSourceBadge: '오픈소스',
  subtitle: '3초 만에 디파이 대출 청산 리스크와 최소 자본 방어 경로를 확인하세요',
  networkLabel: '네트워크',
  marketLabel: '마켓',
  collateralLabel: '담보 가치 (USD)',
  debtLabel: '대출 규모 (USD)',
  volRegimeLabel: '변동성 구간',
  volNormal: '보통 50%',
  volHigh: '고변동 80%',
  autoVolNote: (pct) => `상관 페어: 상대 변동성 ${pct}% 자동 적용`,
  volAssumptionLine: (volRegime, isCorrelated, sigmaPct) => {
    if (isCorrelated) return `상관 페어 변동성 (${sigmaPct}%)`;
    return volRegime === 'normal'
      ? `보통 변동성 (${sigmaPct}%)`
      : `고변동성 (${sigmaPct}%)`;
  },
  cardVolChip: (volRegime, isCorrelated, sigmaPct) => {
    if (isCorrelated) return `페어 변동성 ${sigmaPct}%`;
    return volRegime === 'normal' ? `보통 변동성 ${sigmaPct}%` : `고변동성 ${sigmaPct}%`;
  },
  liquidationLabel: '1.00 청산선',
  targetLabel: (hf) => `${hf} 목표`,
  cardLiquidationWord: '청산선',
  cardTargetWord: '목표',
  dropBufferText: (pct) => `청산까지 하락 여유 ${pct}`,
  liquidatableBufferText: '하락 여유 0.0% (청산 가능 구간)',
  zeroDebtBufferText: '활성 부채 없음 (안전)',
  risk5dTitle: '5일 청산 확률',
  risk20dTitle: '20일 청산 확률',
  twoWaysTitle: (targetHf) => `HF ${targetHf}까지 올리는 두 가지 방법`,
  targetSelectorLabel: '목표 HF',
  repayTitle: '부채 상환',
  addCollateralTitle: '담보 보충',
  lessCapitalBadge: (pct) => `필요 자본 ${pct}% 적음`,
  needsAsset: (asset) => `필요 자산: ${asset}`,
  alreadyAboveTarget: (targetHf) => `이미 목표 HF ${targetHf} 이상입니다. 추가 방어 자본이 필요하지 않습니다.`,
  penaltyPlainLine: (usdText, rateText) =>
    `청산되면 페널티로 약 ${usdText}(${rateText})를 잃습니다.`,
  previewRepayBtn: (usdText) => `상환 ${usdText} 미리보기`,
  previewTopUpBtn: (usdText) => `담보 ${usdText} 보충 미리보기`,
  previewOptionalNote: '선택 기능입니다. 지갑에서 서명하기 전에는 아무것도 보내지 않습니다.',
  drawerTitleRepay: (amountText, symbol, protocol) => `${protocol}에서 ${amountText} ${symbol} 상환`,
  drawerTitleAdd: (amountText, symbol, protocol) => `${protocol}에 ${amountText} ${symbol} 담보 보충`,
  drawerSubtitle: '서명 전까지는 미리보기만 표시됩니다',
  drawerStepPreview: '미리보기',
  drawerStepSimulate: '시뮬레이션',
  drawerStepSign: '서명',
  drawerCloseLabel: '트랜잭션 미리보기 닫기',
  drawerCopyAddressLabel: '컨트랙트 주소 복사',
  drawerAddressCopied: '복사됨',
  drawerExplorerLinkLabel: (explorerName) => `${explorerName}에서 보기`,
  drawerRowContract: '컨트랙트',
  drawerRowFunction: '호출 함수',
  drawerRowYouPay: '지불 금액',
  drawerRowApproval: '토큰 승인',
  drawerRowBuilderCode: '빌더 코드',
  drawerRowSuperGuardFee: 'SuperGuard 수수료',
  drawerRowNetworkFee: '네트워크 수수료',
  drawerBalanceLabel: (balanceText, symbol) => `잔고: ${balanceText} ${symbol}`,
  drawerSnapshotPriceNote: '스냅샷 기준가 추정치',
  drawerExactApprovalText: (amountText, symbol) => `정확히 ${amountText} ${symbol}만 승인 (무제한 아님)`,
  drawerAlreadyApprovedNote: '승인 완료',
  drawerApprovalNeededFirstNote: '먼저 필요',
  drawerApproveNextRepayNote: (amountText, symbol) => `다음: 2/2 ${amountText} ${symbol} 상환`,
  drawerApproveNextAddNote: (amountText, symbol) => `다음: 2/2 ${amountText} ${symbol} 담보 보충`,
  drawerBuilderCodeTag: 'ERC-8021 태그 포함',
  drawerBuilderCodeInfoBtn: '설명',
  drawerBuilderCodeDesc:
    '이 트랜잭션이 SuperGuard에서 생성되었음을 표시합니다. 컨트랙트 실행 내용에는 영향을 주지 않습니다.',
  drawerNetworkFeePending: '시뮬레이션 후 표시',
  drawerNetworkFeeEstimating: '추정 중...',
  drawerNetworkFeeAbout: (feeText) => `약 ${feeText}`,
  drawerTrustLine: (protocol) =>
    `비수탁 · 공식 ${protocol} 컨트랙트 직접 호출`,
  drawerCtaConnect: '지갑 연결 후 시뮬레이션',
  drawerCtaSwitchChain: (chainName) => `${chainName}로 전환`,
  drawerCtaSimulating: '시뮬레이션 중...',
  drawerCtaSignInWallet: '지갑에서 서명',
  drawerCtaApproveStep: (amountText, symbol) => `1/2 ${amountText} ${symbol} 승인`,
  drawerCtaSignStepRepay: '2/2 상환 서명',
  drawerCtaSignStepAdd: '2/2 담보 보충 서명',
  drawerCtaSignDisabled: '서명 불가',
  drawerCtaResimulate: '다시 시뮬레이션',
  drawerCtaConfirming: '확인 중...',
  drawerCtaDone: '닫기',
  drawerNoWalletDetected:
    '브라우저 지갑이 감지되지 않았습니다. 지갑 확장 프로그램이 있는 브라우저에서 시뮬레이션할 수 있습니다.',
  drawerWrongChainBanner: (actualChainId, expectedChainName, expectedChainId) =>
    `지갑이 체인 #${actualChainId}에 연결되어 있습니다. ${expectedChainName}(${expectedChainId})로 전환해 주세요.`,
  drawerSimPassedBanner: '시뮬레이션 통과',
  drawerSimApprovalOnlyBanner: '승인 시뮬레이션 통과 · 승인 후 방어 TX를 이어서 검증합니다',
  drawerFailurePlainSummary: (kind, symbol, protocol) => {
    switch (kind) {
      case 'no_debt':
        return `이 지갑에는 ${protocol}에 갚을 ${symbol} 대출이 없습니다. 위 금액은 지갑이 아니라 계산기 입력값 기준입니다.`;
      case 'insufficient_balance':
        return `이 지갑에 필요한 ${symbol} 잔고가 부족합니다. 위 금액은 지갑이 아니라 계산기 입력값 기준입니다.`;
      case 'user_rejected':
        return '지갑에서 서명이 취소되었습니다. 아무것도 전송되지 않았습니다.';
      default:
        return `${protocol} 컨트랙트 시뮬레이션에서 트랜잭션이 거절되었습니다. 지갑 포지션이나 금액을 확인해 주세요.`;
    }
  },
  drawerTechDetailLabel: '기술 상세',
  drawerTxTimeoutBanner:
    '온체인 확인이 지연되고 있습니다. 익스플로러에서 확인하거나 다시 시뮬레이션해 주세요.',
  drawerStaleTimeoutBanner: '60초 경과로 만료됨 · 서명 전 다시 시뮬레이션하세요',
  drawerStaleInputBanner: '입력값이 변경됨 · 서명 전 다시 시뮬레이션하세요',
  drawerPendingApproveBanner: '1/2 단계: 정확한 금액 승인 확인 대기 중...',
  drawerPendingDefenseBanner: '트랜잭션 확인 대기 중...',
  drawerConfirmedBanner: (explorerName) => `트랜잭션 완료 · ${explorerName}에서 보기`,
  drawerChangeAmountLink: '금액 바꾸기',
  drawerRetrySimLink: '다시 시뮬레이션',
  drawerViewTxLink: (explorerName) => `${explorerName}에서 보기`,
  howCalculated: '계산 방법',
  downloadCardBtn: '결과 카드 다운로드 (PNG)',
  exportingCardBtn: 'PNG 생성 중...',
  copyLinkBtn: '공유 링크 복사',
  disclaimerLine:
    '스냅샷 2026-12-18 KST · 공개 프로토콜 문서 기준 · 모델 추정 · 투자 조언 아님',
  toastLinkCopied: '공유 링크를 복사했습니다',
  toastCardDownloaded: '결과 카드 PNG를 다운로드했습니다',
  toastCardFailed: 'PNG 생성에 실패했습니다. 다시 시도해 주세요.',
  riskTierWord: {
    low: '낮음',
    moderate: '보통',
    high: '높음',
    critical: '위험',
  },
  verdictParts: ({ hfText, p20dText, tier, isZeroDebt, isLiquidatable }) => {
    const tierWord = KO_COPY.riskTierWord[tier];
    if (isZeroDebt) {
      return {
        lead: '활성 부채 없음, 20일 청산 위험 0%',
        tierSuffix: `(${tierWord})`,
      };
    }
    if (isLiquidatable) {
      return {
        lead: `HF ${hfText}, 즉시 청산 가능 상태이며 20일 청산 위험 ${p20dText}`,
        tierSuffix: `(${tierWord})`,
      };
    }
    if (tier === 'low') {
      return {
        lead: `HF ${hfText}, 안정 구간이며 20일 청산 위험 ${p20dText}`,
        tierSuffix: `(${tierWord})`,
      };
    }
    return {
      lead: `HF ${hfText}, 안전해 보이지만 20일 청산 위험 ${p20dText}`,
      tierSuffix: `(${tierWord})`,
    };
  },
  cardDropBuffer: (pct, isLiquidatable, isZeroDebt) => {
    if (isZeroDebt) return '활성 부채 없음';
    if (isLiquidatable) return '즉시 청산 가능 구간';
    return `하락 여유 ${pct}`;
  },
  card5dLabel: '5일 위험',
  card20dLabel: '20일 위험',
  cardRepayPrefix: '부채 상환',
  cardAddPrefix: '담보 보충',
  cardSnapshotPrefix: '스냅샷',
  cardModelEstimate: '모델 추정치',
  cardNotAdvice: '투자 조언 아님',
  calcHfLine: 'Health Factor (HF) = (담보 USD x LT 또는 LLTV) / 대출 USD.',
  calcBufferLine: '하락 여유 d_liq = max(0, 1 - 1 / HF). 배리어 b = -ln(1 - d_liq).',
  calcProbLine: (sigmaPct) =>
    `Fable 5.2 이산 관측 배리어: b_eff = max(0, b - 0.5826 * sigma_daily), P_liq(T) = min(1, 2 * Phi(-b_eff / (sigma_ann * sqrt(T / 365) * 1.12))) (연 변동성 ${sigmaPct}% 적용).`,
  calcDefenseLine: (ltPct, targetHf) =>
    `부채 상환 delta_D = max(0, D - C * ${ltPct} / ${targetHf}); 담보 보충 delta_C = max(0, ${targetHf} * D / ${ltPct} - C). 필요 자본 차이 = (1 - delta_D / delta_C) * 100 = (1 - LT / HF_target) * 100.`,
  calcPenaltyAaveLine: (rateText, usdText, debtText, isEMode) =>
    isEMode
      ? `청산 페널티 (Aave V3 E-Mode): 약 1% 페널티 (대출 ${debtText} 기준 ${usdText}). Aave V3 close factor 적용: HF >= 0.95 시 부채의 최대 50%, HF < 0.95 시 최대 100% 청산.`
      : `청산 페널티 (Aave V3): 약 ${rateText} (대출 ${debtText} 기준 ${usdText}). Aave V3 close factor 적용: HF >= 0.95 시 부채의 최대 50%, HF < 0.95 시 최대 100% 청산.`,
  calcPenaltyMorphoLine: (rateText, usdText, debtText) =>
    `청산 인센티브 (Morpho Blue): LIF = min(15%, 1 / (1 - 0.3 * (1 - LLTV)) - 1) = 약 ${rateText} (대출 ${debtText} 기준 ${usdText}). Morpho Blue는 최대 100% 부채 청산 가능.`,
  calcMarketParamsLine: (thresholdLabel, ltPct, maxLtvText, penaltyText) =>
    maxLtvText
      ? `마켓 파라미터 (스냅샷 2026-12-18 KST): Max LTV ${maxLtvText}, ${thresholdLabel} ${ltPct}, 청산 페널티 ${penaltyText}.`
      : `마켓 파라미터 (스냅샷 2026-12-18 KST): ${thresholdLabel} ${ltPct}, 청산 인센티브(LIF) ${penaltyText}.`,
  tgCardTitle: 'HF가 내려가면 텔레그램 알림 (무료 시험 서비스)',
  tgCardDesc:
    '컴퓨터 한 대로 운영하는 무료 시험 서비스예요. 알림이 늦거나 오지 않을 수 있으니 이 알림에만 의지하지 마세요. 공개 정보를 읽기만 하고, 지갑 연결도 서명도 없어요.',
  tgPreviewBadge: '미리보기',
  tgAddressLabel: '공개 지갑 주소',
  tgAddressPlaceholder: '0x\u2026 (공개 지갑 주소)',
  tgAddressInvalidError: '0x로 시작하는 42자 주소가 아니에요.',
  tgThresholdLabel: '알림 기준',
  tgAlreadyBelowLabel: '이미 기준 아래',
  tgPreviewHeaderMeta: 'Telegram \u00B7 SuperGuard \u00B7 방금',
  tgPreviewCaption: '경보 봇은 아직 열리지 않았어요. 경보는 이렇게 와요.',
  tgCopyCommandBtn: '/watch 명령어 복사',
  tgCopiedBtn: '복사됨',
  tgOpenBotLink: (handle) => `@${handle} 열기 \u203A`,
  tgCardFooter: '/stop으로 언제든 중지할 수 있어요. 투자 조언 아님.',
  tgDismissStripLabel: '경보 안내 닫기',
};

export function getCopy(lang: Lang): CopySet {
  return lang === 'ko' ? KO_COPY : EN_COPY;
}
