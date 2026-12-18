import { Attribution } from 'ox/erc8021';
import {
  concatHex,
  decodeFunctionData,
  decodeFunctionResult,
  encodeFunctionData,
  formatUnits,
  getAddress,
  isAddress,
  maxUint256,
  parseAbi,
  type Address,
  type Hex,
} from 'viem';
import type { ChainId, MarketId } from './markets';

export type DefenseActionKind = 'repay' | 'add_collateral';

export const SIMULATION_STALE_MS = 60_000;
export const DEFAULT_BUILDER_CODE = 'superguard';
export const MAX_UINT256 = maxUint256;

export const INK_TYDRO_POOL: Address = getAddress('0x2816cf15F6d2A220E789aA011D5EE4eB6c47FEbA');
export const INK_TYDRO_POOL_ADDRESSES_PROVIDER: Address = getAddress(
  '0x4172E6aAEC070ACB31aaCE343A58c93E4C70f44D',
);
export const INK_TYDRO_PROTOCOL_DATA_PROVIDER: Address = getAddress(
  '0x96086C25d13943C80Ff9a19791a40Df6aFC08328',
);
export const BASE_MORPHO_BLUE: Address = getAddress('0xBBBBBbbBBb9cC5e90e3b3Af64bdAF62C37EEFFCb');
export const BASE_MORPHO_MARKET_ID_CBBTC_WETH: Hex =
  '0x5dffffc7d75dc5abfa8dbe6fad9cbdadf6680cbe1428bafe661497520c84a94c';

export const TYDRO_VARIABLE_RATE_MODE = 2n;

export interface ChainNetworkMeta {
  chain: ChainId;
  chainId: number;
  chainHex: Hex;
  name: string;
  explorerName: string;
  explorerBaseUrl: string;
  rpcUrl: string;
  nativeSymbol: string;
  ethRefPriceUsd: number;
}

export const CHAIN_NETWORK_META: Record<ChainId, ChainNetworkMeta> = {
  ink: {
    chain: 'ink',
    chainId: 57073,
    chainHex: '0xdef1',
    name: 'Ink',
    explorerName: 'Ink Explorer',
    explorerBaseUrl: 'https://explorer.inkonchain.com',
    rpcUrl: 'https://rpc-gel.inkonchain.com',
    nativeSymbol: 'ETH',
    ethRefPriceUsd: 3200,
  },
  base: {
    chain: 'base',
    chainId: 8453,
    chainHex: '0x2105',
    name: 'Base',
    explorerName: 'Basescan',
    explorerBaseUrl: 'https://basescan.org',
    rpcUrl: 'https://mainnet.base.org',
    nativeSymbol: 'ETH',
    ethRefPriceUsd: 3200,
  },
};

export interface TokenMeta {
  symbol: string;
  address: Address;
  decimals: number;
  refPriceUsd: number;
}

export interface MorphoMarketParams {
  loanToken: Address;
  collateralToken: Address;
  oracle: Address;
  irm: Address;
  lltv: bigint;
}

export interface MarketOnChainConfig {
  marketId: MarketId;
  chain: ChainId;
  protocol: 'tydro' | 'morpho';
  contractLabel: string;
  targetContract: Address;
  collateralToken: TokenMeta;
  debtToken: TokenMeta;
  morphoParams?: MorphoMarketParams;
}

const INK_USDC: TokenMeta = {
  symbol: 'USDC',
  address: getAddress('0x2D270e6886d130D724215A266106e6832161EAEd'),
  decimals: 6,
  refPriceUsd: 1,
};

const INK_KBTC: TokenMeta = {
  symbol: 'kBTC',
  address: getAddress('0x73E0C0d45E048D25Fc26Fa3159b0aA04BfA4Db98'),
  decimals: 8,
  refPriceUsd: 95000,
};

const INK_WETH: TokenMeta = {
  symbol: 'WETH',
  address: getAddress('0x4200000000000000000000000000000000000006'),
  decimals: 18,
  refPriceUsd: 3200,
};

const INK_WEETH: TokenMeta = {
  symbol: 'weETH',
  address: getAddress('0xA3D68b74bF0528fdD07263c60d6488749044914b'),
  decimals: 18,
  refPriceUsd: 3400,
};

const BASE_USDC: TokenMeta = {
  symbol: 'USDC',
  address: getAddress('0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913'),
  decimals: 6,
  refPriceUsd: 1,
};

const BASE_CBBTC: TokenMeta = {
  symbol: 'cbBTC',
  address: getAddress('0xcbB7C0000aB88B473b1f5aFd9ef808440eed33Bf'),
  decimals: 8,
  refPriceUsd: 95000,
};

const BASE_WETH: TokenMeta = {
  symbol: 'WETH',
  address: getAddress('0x4200000000000000000000000000000000000006'),
  decimals: 18,
  refPriceUsd: 3200,
};

const BASE_MORPHO_ADAPTIVE_IRM: Address = getAddress('0x46415998764C29aB2a25CbeA6254146D50D22687');

export const MARKET_ONCHAIN_CONFIG: Record<MarketId, MarketOnChainConfig> = {
  'tydro-kbtc-usdc': {
    marketId: 'tydro-kbtc-usdc',
    chain: 'ink',
    protocol: 'tydro',
    contractLabel: 'Tydro Pool',
    targetContract: INK_TYDRO_POOL,
    collateralToken: INK_KBTC,
    debtToken: INK_USDC,
  },
  'tydro-weeth-weth': {
    marketId: 'tydro-weeth-weth',
    chain: 'ink',
    protocol: 'tydro',
    contractLabel: 'Tydro Pool',
    targetContract: INK_TYDRO_POOL,
    collateralToken: INK_WEETH,
    debtToken: INK_WETH,
  },
  'morpho-cbbtc-usdc': {
    marketId: 'morpho-cbbtc-usdc',
    chain: 'base',
    protocol: 'morpho',
    contractLabel: 'Morpho Blue',
    targetContract: BASE_MORPHO_BLUE,
    collateralToken: BASE_CBBTC,
    debtToken: BASE_USDC,
    morphoParams: {
      loanToken: BASE_USDC.address,
      collateralToken: BASE_CBBTC.address,
      oracle: getAddress('0x663BECd10daE6C4A3Dcd89F1d76c1174199639B9'),
      irm: BASE_MORPHO_ADAPTIVE_IRM,
      lltv: 860_000_000_000_000_000n,
    },
  },
  'morpho-weth-usdc': {
    marketId: 'morpho-weth-usdc',
    chain: 'base',
    protocol: 'morpho',
    contractLabel: 'Morpho Blue',
    targetContract: BASE_MORPHO_BLUE,
    collateralToken: BASE_WETH,
    debtToken: BASE_USDC,
    morphoParams: {
      loanToken: BASE_USDC.address,
      collateralToken: BASE_WETH.address,
      oracle: getAddress('0xFEa2D58cEfCb9fcb597723c6bAE66fFE4193aFE4'),
      irm: BASE_MORPHO_ADAPTIVE_IRM,
      lltv: 860_000_000_000_000_000n,
    },
  },
  'morpho-cbbtc-weth': {
    marketId: 'morpho-cbbtc-weth',
    chain: 'base',
    protocol: 'morpho',
    contractLabel: 'Morpho Blue',
    targetContract: BASE_MORPHO_BLUE,
    collateralToken: BASE_CBBTC,
    debtToken: BASE_WETH,
    morphoParams: {
      loanToken: BASE_WETH.address,
      collateralToken: BASE_CBBTC.address,
      oracle: getAddress('0x10b95702a0ce895972C91e432C4f7E19811D320E'),
      irm: BASE_MORPHO_ADAPTIVE_IRM,
      lltv: 915_000_000_000_000_000n,
    },
  },
};

export const TYDRO_POOL_ABI = parseAbi([
  'function repay(address asset, uint256 amount, uint256 interestRateMode, address onBehalfOf) external returns (uint256)',
  'function supply(address asset, uint256 amount, address onBehalfOf, uint16 referralCode) external',
]);

export const MORPHO_BLUE_ABI = [
  {
    type: 'function',
    name: 'repay',
    stateMutability: 'nonpayable',
    inputs: [
      {
        name: 'marketParams',
        type: 'tuple',
        components: [
          { name: 'loanToken', type: 'address' },
          { name: 'collateralToken', type: 'address' },
          { name: 'oracle', type: 'address' },
          { name: 'irm', type: 'address' },
          { name: 'lltv', type: 'uint256' },
        ],
      },
      { name: 'assets', type: 'uint256' },
      { name: 'shares', type: 'uint256' },
      { name: 'onBehalfOf', type: 'address' },
      { name: 'data', type: 'bytes' },
    ],
    outputs: [
      { name: 'assetsRepaid', type: 'uint256' },
      { name: 'sharesRepaid', type: 'uint256' },
    ],
  },
  {
    type: 'function',
    name: 'supplyCollateral',
    stateMutability: 'nonpayable',
    inputs: [
      {
        name: 'marketParams',
        type: 'tuple',
        components: [
          { name: 'loanToken', type: 'address' },
          { name: 'collateralToken', type: 'address' },
          { name: 'oracle', type: 'address' },
          { name: 'irm', type: 'address' },
          { name: 'lltv', type: 'uint256' },
        ],
      },
      { name: 'assets', type: 'uint256' },
      { name: 'onBehalfOf', type: 'address' },
      { name: 'data', type: 'bytes' },
    ],
    outputs: [],
  },
] as const;

export const ERC20_ABI = parseAbi([
  'function approve(address spender, uint256 amount) external returns (bool)',
  'function allowance(address owner, address spender) external view returns (uint256)',
  'function balanceOf(address account) external view returns (uint256)',
]);

export const TYDRO_ADDRESSES_PROVIDER_ABI = parseAbi([
  'function getPriceOracle() external view returns (address)',
]);

export const TYDRO_PRICE_ORACLE_ABI = parseAbi([
  'function getAssetPrice(address asset) external view returns (uint256)',
]);

export const MORPHO_ORACLE_ABI = parseAbi([
  'function price() external view returns (uint256)',
]);

export function getBuilderCode(overrideCode?: string): string {
  const fromOverride = overrideCode?.trim();
  if (fromOverride) return fromOverride;
  const env = (import.meta as { env?: Record<string, string | undefined> }).env;
  const fromEnv = env?.VITE_SUPERGUARD_BUILDER_CODE?.trim();
  return fromEnv && fromEnv.length > 0 ? fromEnv : DEFAULT_BUILDER_CODE;
}

/**
 * Generates an ERC-8021 Schema 0 data suffix via `ox/erc8021` Attribution.toDataSuffix.
 * Layout: [ascii_codes][codes_len:1B][schema_id:1B=0x00][marker:16B=0x8021*8].
 */
export function encodeErc8021DataSuffix(codes?: readonly string[]): Hex {
  const resolved = codes && codes.length > 0 ? [...codes] : [getBuilderCode()];
  return Attribution.toDataSuffix({ codes: resolved });
}

export function appendErc8021Suffix(abiCalldata: Hex, codes?: readonly string[]): Hex {
  const suffix = encodeErc8021DataSuffix(codes);
  return concatHex([abiCalldata, suffix]);
}

/**
 * Strictly encodes ERC-20 `approve(spender, exactAmount)`.
 * Unlimited approvals (`maxUint256`) and zero amounts are explicitly forbidden.
 */
export function encodeExactApproveCalldata(spender: Address, exactAmount: bigint): Hex {
  if (!isAddress(spender)) {
    throw new Error('Invalid spender address');
  }
  if (exactAmount <= 0n) {
    throw new Error('Approval amount must be greater than zero');
  }
  if (exactAmount >= MAX_UINT256) {
    throw new Error('Unlimited approval (maxUint256) is forbidden; use exactAmount only');
  }

  return encodeFunctionData({
    abi: ERC20_ABI,
    functionName: 'approve',
    args: [getAddress(spender), exactAmount],
  });
}

export function decodeApproveAmount(calldata: Hex): { spender: Address; amount: bigint } {
  const decoded = decodeFunctionData({
    abi: ERC20_ABI,
    data: calldata,
  });
  if (decoded.functionName !== 'approve') {
    throw new Error(`Expected approve calldata, got ${decoded.functionName}`);
  }
  const [spender, amount] = decoded.args;
  return { spender, amount };
}

export interface DefenseTxBuildInput {
  marketId: MarketId;
  action: DefenseActionKind;
  exactAmount: bigint;
  onBehalfOf: Address;
  builderCodes?: readonly string[];
}

export interface EncodedDefenseTx {
  marketId: MarketId;
  chain: ChainId;
  chainId: number;
  protocol: 'tydro' | 'morpho';
  targetContract: Address;
  token: TokenMeta;
  exactAmount: bigint;
  functionName: 'repay' | 'supply' | 'supplyCollateral';
  abiCalldata: Hex;
  erc8021Suffix: Hex;
  fullCalldata: Hex;
  builderCodes: string[];
}

export function encodeDefenseCalldata(input: DefenseTxBuildInput): EncodedDefenseTx {
  const cfg = MARKET_ONCHAIN_CONFIG[input.marketId];
  const network = CHAIN_NETWORK_META[cfg.chain];

  if (!isAddress(input.onBehalfOf)) {
    throw new Error('Invalid onBehalfOf address');
  }
  if (input.exactAmount <= 0n) {
    throw new Error('Defense amount must be greater than zero');
  }
  if (input.exactAmount >= MAX_UINT256) {
    throw new Error('Defense amount cannot be maxUint256');
  }

  const owner = getAddress(input.onBehalfOf);
  const builderCodes =
    input.builderCodes && input.builderCodes.length > 0
      ? [...input.builderCodes]
      : [getBuilderCode()];

  let token: TokenMeta;
  let functionName: 'repay' | 'supply' | 'supplyCollateral';
  let abiCalldata: Hex;

  if (cfg.protocol === 'tydro') {
    if (input.action === 'repay') {
      token = cfg.debtToken;
      functionName = 'repay';
      abiCalldata = encodeFunctionData({
        abi: TYDRO_POOL_ABI,
        functionName: 'repay',
        args: [token.address, input.exactAmount, TYDRO_VARIABLE_RATE_MODE, owner],
      });
    } else {
      token = cfg.collateralToken;
      functionName = 'supply';
      abiCalldata = encodeFunctionData({
        abi: TYDRO_POOL_ABI,
        functionName: 'supply',
        args: [token.address, input.exactAmount, owner, 0],
      });
    }
  } else {
    if (!cfg.morphoParams) {
      throw new Error(`Missing Morpho marketParams for ${input.marketId}`);
    }
    if (input.action === 'repay') {
      token = cfg.debtToken;
      functionName = 'repay';
      abiCalldata = encodeFunctionData({
        abi: MORPHO_BLUE_ABI,
        functionName: 'repay',
        args: [cfg.morphoParams, input.exactAmount, 0n, owner, '0x'],
      });
    } else {
      token = cfg.collateralToken;
      functionName = 'supplyCollateral';
      abiCalldata = encodeFunctionData({
        abi: MORPHO_BLUE_ABI,
        functionName: 'supplyCollateral',
        args: [cfg.morphoParams, input.exactAmount, owner, '0x'],
      });
    }
  }

  const erc8021Suffix = encodeErc8021DataSuffix(builderCodes);
  const fullCalldata = concatHex([abiCalldata, erc8021Suffix]);

  return {
    marketId: input.marketId,
    chain: cfg.chain,
    chainId: network.chainId,
    protocol: cfg.protocol,
    targetContract: cfg.targetContract,
    token,
    exactAmount: input.exactAmount,
    functionName,
    abiCalldata,
    erc8021Suffix,
    fullCalldata,
    builderCodes,
  };
}

/**
 * Converts a USD defense amount into exact token base units using reference/oracle price & decimals.
 * Rounds up to nearest dollar for stablecoins or 4 significant decimals for volatile assets.
 */
export function usdToExactTokenAmount(
  usdAmount: number,
  token: TokenMeta,
  priceUsdOverride?: number,
): bigint {
  const effectivePrice =
    priceUsdOverride !== undefined && Number.isFinite(priceUsdOverride) && priceUsdOverride > 0
      ? priceUsdOverride
      : token.refPriceUsd;

  if (!Number.isFinite(usdAmount) || usdAmount <= 0 || effectivePrice <= 0) {
    return 0n;
  }

  const scale = 10n ** BigInt(token.decimals);
  if (token.refPriceUsd === 1 && priceUsdOverride === undefined) {
    const roundedDollars = Math.max(1, Math.round(usdAmount));
    return BigInt(roundedDollars) * scale;
  }

  const rawTokens = usdAmount / effectivePrice;
  const microPrecision = 10_000;
  const quantized = Math.max(1, Math.round(rawTokens * microPrecision));
  const scaled = (BigInt(quantized) * scale) / BigInt(microPrecision);
  return scaled > 0n ? scaled : 1n;
}

export function formatTokenAmountDisplay(amount: bigint, token: TokenMeta): string {
  const num = Number(formatUnits(amount, token.decimals));
  if (!Number.isFinite(num)) return '0';
  if (token.refPriceUsd === 1) {
    return Math.round(num).toLocaleString('en-US');
  }
  if (num >= 100) {
    return num.toLocaleString('en-US', { maximumFractionDigits: 2 });
  }
  if (num >= 1) {
    return num.toLocaleString('en-US', { maximumFractionDigits: 4 });
  }
  return num.toLocaleString('en-US', { minimumFractionDigits: 4, maximumFractionDigits: 4 });
}

export function shortenAddress(address: string): string {
  if (address.length < 12) return address;
  return `${address.slice(0, 6)}…${address.slice(-4)}`;
}

export function getExplorerAddressUrl(chain: ChainId, address: Address): string {
  return `${CHAIN_NETWORK_META[chain].explorerBaseUrl}/address/${address}`;
}

export function getExplorerTxUrl(chain: ChainId, txHash: Hex): string {
  return `${CHAIN_NETWORK_META[chain].explorerBaseUrl}/tx/${txHash}`;
}

export function formatNetworkFeeUsd(feeUsd: number): string {
  if (!Number.isFinite(feeUsd) || feeUsd < 0) return '$0.01';
  if (feeUsd < 0.01) return '<$0.01';
  return `$${feeUsd.toFixed(2)}`;
}

export interface Eip1193Provider {
  request: (args: { method: string; params?: unknown[] | Record<string, unknown> }) => Promise<unknown>;
  on?: (event: string, listener: (...args: unknown[]) => void) => void;
  removeListener?: (event: string, listener: (...args: unknown[]) => void) => void;
}

export function getInjectedEip1193Provider(): Eip1193Provider | null {
  if (typeof window === 'undefined') return null;
  const candidate = (window as unknown as { ethereum?: Eip1193Provider }).ethereum;
  if (candidate && typeof candidate.request === 'function') {
    return candidate;
  }
  return null;
}

export function parseChainIdHex(raw: unknown): number {
  if (typeof raw === 'number' && Number.isFinite(raw)) return raw;
  if (typeof raw === 'string') {
    return raw.startsWith('0x') ? Number.parseInt(raw, 16) : Number.parseInt(raw, 10);
  }
  return Number.NaN;
}

export async function verifyProviderChainId(
  provider: Eip1193Provider,
  expectedChainId: number,
): Promise<{ ok: true; chainId: number } | { ok: false; actualChainId: number }> {
  try {
    const raw = await provider.request({ method: 'eth_chainId' });
    const actualChainId = parseChainIdHex(raw);
    if (!Number.isFinite(actualChainId) || actualChainId !== expectedChainId) {
      return { ok: false, actualChainId: Number.isFinite(actualChainId) ? actualChainId : 0 };
    }
    return { ok: true, chainId: actualChainId };
  } catch {
    return { ok: false, actualChainId: 0 };
  }
}

export type PriceSource = 'stablecoin' | 'oracle' | 'snapshot';

const ZERO_ADDRESS = '0x0000000000000000000000000000000000000000';

async function readMorphoOraclePriceScaled(
  provider: Eip1193Provider,
  oracleAddress: Address,
  loanDecimals: number,
  collateralDecimals: number,
): Promise<number | null> {
  const data = encodeFunctionData({
    abi: MORPHO_ORACLE_ABI,
    functionName: 'price',
  });
  const raw = await provider.request({
    method: 'eth_call',
    params: [{ to: oracleAddress, data }, 'latest'],
  });
  if (typeof raw !== 'string' || !raw.startsWith('0x') || raw.length < 66) {
    return null;
  }
  const priceRaw = decodeFunctionResult({
    abi: MORPHO_ORACLE_ABI,
    functionName: 'price',
    data: raw as Hex,
  });
  if (priceRaw <= 0n) return null;
  const scaleDecimals = 36 + loanDecimals - collateralDecimals;
  const parsed = Number(formatUnits(priceRaw, scaleDecimals));
  return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
}

/**
 * Attempts an on-chain oracle USD price lookup for non-stablecoin tokens
 * (Ink Tydro PoolAddressesProvider.getPriceOracle() -> getAssetPrice(token),
 * or Base Morpho Blue oracle.price()). Cleanly falls back to the static snapshot
 * reference price and marks `priceSource: 'snapshot'` when unavailable.
 */
export async function fetchOnChainTokenPriceUsd(
  provider: Eip1193Provider,
  marketId: MarketId,
  action: DefenseActionKind,
): Promise<{ priceUsd: number; priceSource: PriceSource }> {
  const cfg = MARKET_ONCHAIN_CONFIG[marketId];
  const token = action === 'repay' ? cfg.debtToken : cfg.collateralToken;

  if (token.refPriceUsd === 1) {
    return { priceUsd: 1, priceSource: 'stablecoin' };
  }

  try {
    if (cfg.protocol === 'tydro') {
      const getOracleData = encodeFunctionData({
        abi: TYDRO_ADDRESSES_PROVIDER_ABI,
        functionName: 'getPriceOracle',
      });
      const rawOracle = await provider.request({
        method: 'eth_call',
        params: [{ to: INK_TYDRO_POOL_ADDRESSES_PROVIDER, data: getOracleData }, 'latest'],
      });
      if (typeof rawOracle !== 'string' || !rawOracle.startsWith('0x') || rawOracle.length < 66) {
        return { priceUsd: token.refPriceUsd, priceSource: 'snapshot' };
      }
      const oracleAddr = decodeFunctionResult({
        abi: TYDRO_ADDRESSES_PROVIDER_ABI,
        functionName: 'getPriceOracle',
        data: rawOracle as Hex,
      });
      if (!isAddress(oracleAddr) || oracleAddr.toLowerCase() === ZERO_ADDRESS) {
        return { priceUsd: token.refPriceUsd, priceSource: 'snapshot' };
      }

      const getAssetPriceData = encodeFunctionData({
        abi: TYDRO_PRICE_ORACLE_ABI,
        functionName: 'getAssetPrice',
        args: [token.address],
      });
      const rawPrice = await provider.request({
        method: 'eth_call',
        params: [{ to: getAddress(oracleAddr), data: getAssetPriceData }, 'latest'],
      });
      if (typeof rawPrice !== 'string' || !rawPrice.startsWith('0x') || rawPrice.length < 66) {
        return { priceUsd: token.refPriceUsd, priceSource: 'snapshot' };
      }
      const priceBase = decodeFunctionResult({
        abi: TYDRO_PRICE_ORACLE_ABI,
        functionName: 'getAssetPrice',
        data: rawPrice as Hex,
      });
      const priceUsd = Number(formatUnits(priceBase, 8));
      if (Number.isFinite(priceUsd) && priceUsd > 0) {
        return { priceUsd, priceSource: 'oracle' };
      }
      return { priceUsd: token.refPriceUsd, priceSource: 'snapshot' };
    }

    // Morpho Blue on Base
    if (cfg.morphoParams) {
      if (cfg.debtToken.refPriceUsd === 1 && action === 'add_collateral') {
        const priceUsd = await readMorphoOraclePriceScaled(
          provider,
          cfg.morphoParams.oracle,
          cfg.debtToken.decimals,
          cfg.collateralToken.decimals,
        );
        if (priceUsd !== null) {
          return { priceUsd, priceSource: 'oracle' };
        }
      } else if (cfg.marketId === 'morpho-cbbtc-weth') {
        const wethUsdcOracle = MARKET_ONCHAIN_CONFIG['morpho-weth-usdc'].morphoParams?.oracle;
        if (wethUsdcOracle) {
          const wethUsd = await readMorphoOraclePriceScaled(provider, wethUsdcOracle, 6, 18);
          if (wethUsd !== null) {
            if (action === 'repay') {
              return { priceUsd: wethUsd, priceSource: 'oracle' };
            }
            const cbbtcInWeth = await readMorphoOraclePriceScaled(
              provider,
              cfg.morphoParams.oracle,
              cfg.debtToken.decimals,
              cfg.collateralToken.decimals,
            );
            if (cbbtcInWeth !== null) {
              const cbbtcUsd = cbbtcInWeth * wethUsd;
              if (Number.isFinite(cbbtcUsd) && cbbtcUsd > 0) {
                return { priceUsd: cbbtcUsd, priceSource: 'oracle' };
              }
            }
          }
        }
      }
    }
  } catch {
    // Clean fallback to static snapshot reference price
  }

  return { priceUsd: token.refPriceUsd, priceSource: 'snapshot' };
}

function parseHexBigInt(raw: unknown, fallback = 0n): bigint {
  if (typeof raw === 'bigint') return raw;
  if (typeof raw === 'number' && Number.isFinite(raw)) return BigInt(Math.trunc(raw));
  if (typeof raw === 'string' && raw.length > 0) {
    try {
      return BigInt(raw);
    } catch {
      return fallback;
    }
  }
  return fallback;
}

function extractRpcErrorMessage(error: unknown): string {
  if (typeof error === 'string' && error.trim().length > 0) return error.trim();
  if (error && typeof error === 'object') {
    const record = error as {
      shortMessage?: unknown;
      reason?: unknown;
      message?: unknown;
      data?: { message?: unknown };
    };
    if (typeof record.reason === 'string' && record.reason.trim()) return record.reason.trim();
    if (typeof record.shortMessage === 'string' && record.shortMessage.trim()) {
      return record.shortMessage.trim();
    }
    if (record.data && typeof record.data.message === 'string' && record.data.message.trim()) {
      return record.data.message.trim();
    }
    if (typeof record.message === 'string' && record.message.trim()) return record.message.trim();
  }
  return 'Transaction would revert on chain';
}

function isLikelyAllowanceRevert(reason: string): boolean {
  const lower = reason.toLowerCase();
  return (
    lower.includes('allowance') ||
    lower.includes('erc20insufficientallowance') ||
    lower.includes('safeerc20') ||
    lower.includes('not approved')
  );
}

export type SimulationFailureKind =
  | 'no_debt'
  | 'insufficient_balance'
  | 'user_rejected'
  | 'reverted';

export function classifySimulationFailure(
  reason: string,
  action: DefenseActionKind,
): SimulationFailureKind {
  const lower = reason.toLowerCase();

  if (
    lower.includes('user rejected') ||
    lower.includes('user denied') ||
    lower.includes('signature rejected') ||
    lower.includes('cancelled') ||
    lower.includes('canceled') ||
    lower.includes('4001')
  ) {
    return 'user_rejected';
  }

  if (
    (lower.includes('insufficient') && lower.includes('balance')) ||
    lower.includes('erc20insufficientbalance') ||
    lower.includes('transfer amount exceeds balance')
  ) {
    return 'insufficient_balance';
  }

  if (
    lower.includes('no debt') ||
    lower.includes('no_debt') ||
    lower.includes('variable debt') ||
    lower.includes('current debt') ||
    lower.includes('nothing to repay') ||
    lower.includes('zero debt') ||
    /\berror\s*39\b/.test(lower) ||
    /reverted.*:\s*39\b/.test(lower) ||
    (action === 'repay' &&
      (lower.includes('arithmetic underflow') || lower.includes('borrowshares')))
  ) {
    return 'no_debt';
  }

  return 'reverted';
}

export interface SimulationOutput {
  encodedTx: EncodedDefenseTx;
  approveCalldata: Hex | null;
  needsApproval: boolean;
  defenseSimulated: boolean;
  priceSource: PriceSource;
  resolvedPriceUsd: number;
  allowanceRaw: bigint;
  balanceRaw?: bigint;
  gasLimit: bigint;
  gasPriceWei: bigint;
  networkFeeUsd: number;
  hfAfter: number;
  simulatedAtMs: number;
}

export type ApprovalStep = 'none' | 'approve_needed' | 'approved_ready';

export type DrawerTxState =
  | { status: 'disconnected'; noWalletDetected?: boolean }
  | { status: 'wrong_chain'; account: Address; actualChainId: number }
  | { status: 'simulating'; account: Address }
  | {
      status: 'passed';
      account: Address;
      simulation: SimulationOutput;
      approvalStep: ApprovalStep;
      approveTxHash?: Hex;
    }
  | {
      status: 'failed';
      account: Address;
      reason: string;
      balanceRaw?: bigint;
    }
  | {
      status: 'stale';
      account: Address;
      previousSimulation: SimulationOutput;
      staleReason: 'timeout' | 'inputs_changed';
    }
  | {
      status: 'pending';
      account: Address;
      simulation: SimulationOutput;
      txHash: Hex;
      step: 'approve' | 'defense';
    }
  | {
      status: 'tx_timeout';
      account: Address;
      simulation: SimulationOutput;
      txHash: Hex;
      step: 'approve' | 'defense';
    }
  | {
      status: 'confirmed';
      account: Address;
      simulation: SimulationOutput;
      txHash: Hex;
    };

export function isSimulationStale(simulatedAtMs: number, nowMs: number): boolean {
  return nowMs - simulatedAtMs >= SIMULATION_STALE_MS;
}

export function canSignTransaction(state: DrawerTxState, nowMs: number): boolean {
  if (state.status !== 'passed') return false;
  return !isSimulationStale(state.simulation.simulatedAtMs, nowMs);
}

export function expireSimulationIfStale(state: DrawerTxState, nowMs: number): DrawerTxState {
  if (state.status !== 'passed') return state;
  if (!isSimulationStale(state.simulation.simulatedAtMs, nowMs)) return state;
  return {
    status: 'stale',
    account: state.account,
    previousSimulation: state.simulation,
    staleReason: 'timeout',
  };
}

export function markStateStaleOnInputChange(state: DrawerTxState): DrawerTxState {
  if (state.status === 'passed') {
    return {
      status: 'stale',
      account: state.account,
      previousSimulation: state.simulation,
      staleReason: 'inputs_changed',
    };
  }
  return state;
}

export async function requestWalletConnection(
  provider: Eip1193Provider,
): Promise<{ account: Address; chainId: number }> {
  const accountsRaw = await provider.request({ method: 'eth_requestAccounts' });
  const accounts = Array.isArray(accountsRaw) ? accountsRaw : [];
  const first = typeof accounts[0] === 'string' ? accounts[0] : '';
  if (!isAddress(first)) {
    throw new Error('No valid wallet account returned');
  }
  const chainRaw = await provider.request({ method: 'eth_chainId' });
  const chainId = parseChainIdHex(chainRaw);
  return { account: getAddress(first), chainId };
}

export async function switchWalletChain(
  provider: Eip1193Provider,
  targetChain: ChainId,
): Promise<void> {
  const meta = CHAIN_NETWORK_META[targetChain];
  try {
    await provider.request({
      method: 'wallet_switchEthereumChain',
      params: [{ chainId: meta.chainHex }],
    });
  } catch (err) {
    const code = (err as { code?: number })?.code;
    if (code === 4902) {
      await provider.request({
        method: 'wallet_addEthereumChain',
        params: [
          {
            chainId: meta.chainHex,
            chainName: meta.name,
            nativeCurrency: { name: 'Ether', symbol: meta.nativeSymbol, decimals: 18 },
            rpcUrls: [meta.rpcUrl],
            blockExplorerUrls: [meta.explorerBaseUrl],
          },
        ],
      });
    } else {
      throw err;
    }
  }
}

export interface RunSimulationParams {
  provider: Eip1193Provider;
  account: Address;
  marketId: MarketId;
  action: DefenseActionKind;
  exactAmount: bigint;
  targetHf: number;
  priceSource?: PriceSource;
  resolvedPriceUsd?: number;
  nowMs?: () => number;
}

export type RunSimulationResult =
  | { ok: true; simulation: SimulationOutput }
  | { ok: false; wrongChain: true; actualChainId: number; reason: string }
  | { ok: false; wrongChain?: false; reason: string; balanceRaw?: bigint };

/**
 * Runs real EIP-1193 read + simulation calls:
 * 0) Re-verifies `eth_chainId` matches the selected market chain (57073 / 8453)
 * 1) ERC-20 balanceOf & allowance via eth_call
 * 2) Defense eth_call & eth_estimateGas (with real ERC-8021 suffixed calldata)
 * 3) If approval is needed and defense reverts on allowance, simulates exact-amount approve only
 *    and marks `defenseSimulated: false` (requiring mandatory defense re-sim after approve confirms)
 * 4) Computes USD network fee from eth_estimateGas * eth_gasPrice
 */
export async function runDefenseSimulation(
  params: RunSimulationParams,
): Promise<RunSimulationResult> {
  const { provider, account, marketId, action, exactAmount, targetHf } = params;
  const now = params.nowMs ?? Date.now;

  let encodedTx: EncodedDefenseTx;
  try {
    encodedTx = encodeDefenseCalldata({
      marketId,
      action,
      exactAmount,
      onBehalfOf: account,
    });
  } catch (err) {
    return { ok: false, reason: extractRpcErrorMessage(err) };
  }

  const network = CHAIN_NETWORK_META[encodedTx.chain];

  // 0) Mandatory eth_chainId guard before any on-chain read or simulation call
  const chainCheck = await verifyProviderChainId(provider, network.chainId);
  if (!chainCheck.ok) {
    return {
      ok: false,
      wrongChain: true,
      actualChainId: chainCheck.actualChainId,
      reason: `Wallet is on chain #${chainCheck.actualChainId}, expected ${network.name} (${network.chainId})`,
    };
  }

  const priceSource: PriceSource =
    params.priceSource ?? (encodedTx.token.refPriceUsd === 1 ? 'stablecoin' : 'snapshot');
  const resolvedPriceUsd = params.resolvedPriceUsd ?? encodedTx.token.refPriceUsd;

  let balanceRaw: bigint | undefined;
  let allowanceRaw = 0n;

  // 1) Read ERC-20 balanceOf (best effort)
  try {
    const balData = encodeFunctionData({
      abi: ERC20_ABI,
      functionName: 'balanceOf',
      args: [account],
    });
    const rawBal = await provider.request({
      method: 'eth_call',
      params: [{ to: encodedTx.token.address, data: balData }, 'latest'],
    });
    if (typeof rawBal === 'string' && rawBal.startsWith('0x') && rawBal.length >= 66) {
      balanceRaw = decodeFunctionResult({
        abi: ERC20_ABI,
        functionName: 'balanceOf',
        data: rawBal as Hex,
      });
    }
  } catch {
    balanceRaw = undefined;
  }

  // 2) Read ERC-20 allowance(account, targetContract)
  try {
    const allowData = encodeFunctionData({
      abi: ERC20_ABI,
      functionName: 'allowance',
      args: [account, encodedTx.targetContract],
    });
    const rawAllow = await provider.request({
      method: 'eth_call',
      params: [{ to: encodedTx.token.address, data: allowData }, 'latest'],
    });
    if (typeof rawAllow === 'string' && rawAllow.startsWith('0x') && rawAllow.length >= 66) {
      allowanceRaw = decodeFunctionResult({
        abi: ERC20_ABI,
        functionName: 'allowance',
        data: rawAllow as Hex,
      });
    }
  } catch {
    allowanceRaw = 0n;
  }

  const needsApproval = allowanceRaw < exactAmount;
  const approveCalldata = needsApproval
    ? encodeExactApproveCalldata(encodedTx.targetContract, exactAmount)
    : null;

  // 3) Balance check if readable
  if (balanceRaw !== undefined && balanceRaw < exactAmount) {
    const haveText = formatTokenAmountDisplay(balanceRaw, encodedTx.token);
    const needText = formatTokenAmountDisplay(exactAmount, encodedTx.token);
    return {
      ok: false,
      reason: `Insufficient ${encodedTx.token.symbol} balance (${haveText} available, need ${needText})`,
      balanceRaw,
    };
  }

  // 4) Simulate defense transaction via eth_call + eth_estimateGas
  let defenseGas = 0n;
  let approveGas = 0n;
  let defenseSimulated = false;

  const defenseTxReq = {
    from: account,
    to: encodedTx.targetContract,
    data: encodedTx.fullCalldata,
  };

  try {
    await provider.request({
      method: 'eth_call',
      params: [defenseTxReq, 'latest'],
    });

    const estRaw = await provider.request({
      method: 'eth_estimateGas',
      params: [defenseTxReq],
    });
    defenseGas = parseHexBigInt(estRaw, 185_000n);
    defenseSimulated = true;
  } catch (err) {
    const reason = extractRpcErrorMessage(err);
    if (needsApproval && approveCalldata && isLikelyAllowanceRevert(reason)) {
      // Contract reverted specifically due to missing ERC-20 allowance while balance is sufficient.
      // Simulate the exact-amount approve step via eth_call + eth_estimateGas; defense TX itself
      // remains unsimulated until approval confirms on-chain.
      try {
        const approveTxReq = {
          from: account,
          to: encodedTx.token.address,
          data: approveCalldata,
        };
        await provider.request({
          method: 'eth_call',
          params: [approveTxReq, 'latest'],
        });
        const approveEstRaw = await provider.request({
          method: 'eth_estimateGas',
          params: [approveTxReq],
        });
        approveGas = parseHexBigInt(approveEstRaw, 52_000n);
        defenseGas = 185_000n;
        defenseSimulated = false;
      } catch (approveErr) {
        return { ok: false, reason: extractRpcErrorMessage(approveErr), balanceRaw };
      }
    } else {
      return { ok: false, reason, balanceRaw };
    }
  }

  if (needsApproval && approveCalldata && approveGas === 0n) {
    try {
      const approveEstRaw = await provider.request({
        method: 'eth_estimateGas',
        params: [
          {
            from: account,
            to: encodedTx.token.address,
            data: approveCalldata,
          },
        ],
      });
      approveGas = parseHexBigInt(approveEstRaw, 50_000n);
    } catch {
      approveGas = 50_000n;
    }
  }

  // 5) Read gas price for realistic USD fee calculation
  let gasPriceWei = 10_000_000n; // 0.01 gwei L2 fallback
  try {
    const gasPriceRaw = await provider.request({ method: 'eth_gasPrice' });
    const parsed = parseHexBigInt(gasPriceRaw, 0n);
    if (parsed > 0n) {
      gasPriceWei = parsed;
    }
  } catch {
    // Keep L2 fallback gasPriceWei
  }

  const totalGas = defenseGas + approveGas;
  const ethFee = Number(formatUnits(totalGas * gasPriceWei, 18));
  const networkFeeUsd = ethFee * network.ethRefPriceUsd;

  return {
    ok: true,
    simulation: {
      encodedTx,
      approveCalldata,
      needsApproval,
      defenseSimulated,
      priceSource,
      resolvedPriceUsd,
      allowanceRaw,
      balanceRaw,
      gasLimit: totalGas,
      gasPriceWei,
      networkFeeUsd,
      hfAfter: targetHf,
      simulatedAtMs: now(),
    },
  };
}

export type ReceiptWaitStatus = 'success' | 'reverted' | 'timeout';

export async function waitForTransactionReceipt(
  provider: Eip1193Provider,
  txHash: Hex,
  maxAttempts = 45,
  intervalMs = 1000,
): Promise<{ status: ReceiptWaitStatus }> {
  for (let i = 0; i < maxAttempts; i += 1) {
    try {
      const receipt = (await provider.request({
        method: 'eth_getTransactionReceipt',
        params: [txHash],
      })) as { status?: string } | null;

      if (receipt && typeof receipt === 'object' && receipt.status !== undefined) {
        return {
          status: receipt.status === '0x1' || receipt.status === '1' ? 'success' : 'reverted',
        };
      }
    } catch {
      // Transient receipt poll error; retry until maxAttempts
    }
    await new Promise((resolve) => setTimeout(resolve, intervalMs));
  }
  return { status: 'timeout' };
}

export type PostApproveOutcome =
  | { status: 'reverted' }
  | { status: 'timeout' }
  | { status: 'resimulated'; result: RunSimulationResult };

/**
 * Waits for the 1/2 approve receipt and, ONLY on confirmed `status === 'success'`,
 * runs a mandatory real defense TX re-simulation before 2/2 Sign can be enabled.
 */
export async function confirmApprovalAndResimulate(
  params: RunSimulationParams & {
    approveTxHash: Hex;
    maxAttempts?: number;
    intervalMs?: number;
  },
): Promise<PostApproveOutcome> {
  const receipt = await waitForTransactionReceipt(
    params.provider,
    params.approveTxHash,
    params.maxAttempts,
    params.intervalMs,
  );
  if (receipt.status === 'reverted') {
    return { status: 'reverted' };
  }
  if (receipt.status === 'timeout') {
    return { status: 'timeout' };
  }
  const result = await runDefenseSimulation(params);
  return { status: 'resimulated', result };
}
