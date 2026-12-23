import {
  decodeFunctionData,
  encodeAbiParameters,
  getAddress,
  keccak256,
  maxUint256,
  type Address,
  type Hex,
} from 'viem';
import { describe, expect, it } from 'vitest';
import {
  BASE_MORPHO_BLUE,
  BASE_MORPHO_MARKET_ID_CBBTC_WETH,
  INK_TYDRO_POOL,
  INK_TYDRO_POOL_ADDRESSES_PROVIDER,
  INK_TYDRO_PROTOCOL_DATA_PROVIDER,
  MARKET_ONCHAIN_CONFIG,
  MORPHO_BLUE_ABI,
  SIMULATION_STALE_MS,
  TYDRO_POOL_ABI,
  canSignTransaction,
  classifySimulationFailure,
  confirmApprovalAndResimulate,
  decodeApproveAmount,
  encodeDefenseCalldata,
  encodeErc8021DataSuffix,
  encodeExactApproveCalldata,
  expireSimulationIfStale,
  fetchOnChainTokenPriceUsd,
  getBuilderCode,
  isSimulationStale,
  markStateStaleOnInputChange,
  runDefenseSimulation,
  shortenAddress,
  usdToExactTokenAmount,
  verifyProviderChainId,
  waitForTransactionReceipt,
  type DrawerTxState,
  type Eip1193Provider,
} from '../defenseTx';
import { getCopy } from '../i18n';

const SAMPLE_OWNER: Address = getAddress('0x1111111111111111111111111111111111111111');

/**
 * Reference Rust ERC-8021 Schema 0 encoder (byte-identical to crates/superguard-keeper/src/erc8021.rs):
 * [ascii_codes][codes_len:1B][schema_id:1B=0x00][marker:16B=0x8021*8]
 */
function rustReferenceErc8021SuffixHex(codes: readonly string[]): Hex {
  const joined = codes.join(',');
  const asciiHex = Array.from(new TextEncoder().encode(joined))
    .map((b) => b.toString(16).padStart(2, '0'))
    .join('');
  const lenHex = joined.length.toString(16).padStart(2, '0');
  const schemaHex = '00';
  const markerHex = '8021'.repeat(8);
  return `0x${asciiHex}${lenHex}${schemaHex}${markerHex}`;
}

describe('Stage 1 ERC-8021 encoding and Rust byte parity', () => {
  it('matches crates/superguard-keeper ERC-8021 Schema 0 bytes identically for single and multi codes', () => {
    const singleOx = encodeErc8021DataSuffix(['superguard']);
    const singleRust = rustReferenceErc8021SuffixHex(['superguard']);
    expect(singleOx).toBe('0x737570657267756172640a0080218021802180218021802180218021');
    expect(singleOx).toBe(singleRust);

    const multiOx = encodeErc8021DataSuffix(['superguard', 'base']);
    const multiRust = rustReferenceErc8021SuffixHex(['superguard', 'base']);
    expect(multiOx).toBe('0x737570657267756172642c626173650f0080218021802180218021802180218021');
    expect(multiOx).toBe(multiRust);
  });

  it('encodes Ink Tydro Pool repay and supply with exact ABI selectors and ERC-8021 tail suffix', () => {
    const repayAmount = 1_200_000_000n;
    const repay = encodeDefenseCalldata({
      marketId: 'tydro-kbtc-usdc',
      action: 'repay',
      exactAmount: repayAmount,
      onBehalfOf: SAMPLE_OWNER,
      builderCodes: ['superguard'],
    });

    expect(repay.targetContract).toBe(INK_TYDRO_POOL);
    expect(repay.chainId).toBe(57073);
    expect(repay.abiCalldata.slice(0, 10)).toBe('0x573ade81'); // SELECTOR_TYDRO_REPAY
    expect(repay.fullCalldata.startsWith(repay.abiCalldata)).toBe(true);
    expect(repay.fullCalldata.endsWith(repay.erc8021Suffix.slice(2))).toBe(true);

    const decodedRepay = decodeFunctionData({
      abi: TYDRO_POOL_ABI,
      data: repay.abiCalldata,
    });
    expect(decodedRepay.functionName).toBe('repay');
    expect(decodedRepay.args).toEqual([
      MARKET_ONCHAIN_CONFIG['tydro-kbtc-usdc'].debtToken.address,
      repayAmount,
      2n,
      SAMPLE_OWNER,
    ]);

    const supplyAmount = 2_105_264n;
    const supply = encodeDefenseCalldata({
      marketId: 'tydro-kbtc-usdc',
      action: 'add_collateral',
      exactAmount: supplyAmount,
      onBehalfOf: SAMPLE_OWNER,
      builderCodes: ['superguard'],
    });

    expect(supply.abiCalldata.slice(0, 10)).toBe('0x617ba037'); // SELECTOR_TYDRO_SUPPLY
    expect(supply.fullCalldata.endsWith(rustReferenceErc8021SuffixHex(['superguard']).slice(2))).toBe(true);

    const decodedSupply = decodeFunctionData({
      abi: TYDRO_POOL_ABI,
      data: supply.abiCalldata,
    });
    expect(decodedSupply.functionName).toBe('supply');
    expect(decodedSupply.args).toEqual([
      MARKET_ONCHAIN_CONFIG['tydro-kbtc-usdc'].collateralToken.address,
      supplyAmount,
      SAMPLE_OWNER,
      0,
    ]);
  });

  it('attaches no ERC-8021 suffix when no builder code is configured', () => {
    expect(getBuilderCode()).toBeNull();
    for (const action of ['repay', 'add_collateral'] as const) {
      const tx = encodeDefenseCalldata({
        marketId: 'morpho-cbbtc-usdc',
        action,
        exactAmount: 1_000_000n,
        onBehalfOf: SAMPLE_OWNER,
      });
      expect(tx.builderCodes).toEqual([]);
      expect(tx.fullCalldata).toBe(tx.abiCalldata);
    }
  });

  it('encodes Base Morpho Blue repay and supplyCollateral with exact selectors and ERC-8021 suffix', () => {
    const repay = encodeDefenseCalldata({
      marketId: 'morpho-cbbtc-usdc',
      action: 'repay',
      exactAmount: 1_500_000_000n,
      onBehalfOf: SAMPLE_OWNER,
      builderCodes: ['superguard', 'base'],
    });

    expect(repay.targetContract).toBe(BASE_MORPHO_BLUE);
    expect(repay.chainId).toBe(8453);
    expect(repay.abiCalldata.slice(0, 10)).toBe('0x20b76e81'); // SELECTOR_MORPHO_REPAY
    expect(
      repay.fullCalldata.endsWith(rustReferenceErc8021SuffixHex(['superguard', 'base']).slice(2)),
    ).toBe(true);

    const decodedRepay = decodeFunctionData({
      abi: MORPHO_BLUE_ABI,
      data: repay.abiCalldata,
    });
    expect(decodedRepay.functionName).toBe('repay');
    expect(decodedRepay.args[1]).toBe(1_500_000_000n);
    expect(decodedRepay.args[2]).toBe(0n);
    expect(decodedRepay.args[3]).toBe(SAMPLE_OWNER);

    const supplyCol = encodeDefenseCalldata({
      marketId: 'morpho-cbbtc-usdc',
      action: 'add_collateral',
      exactAmount: 3_000_000n,
      onBehalfOf: SAMPLE_OWNER,
      builderCodes: ['superguard'],
    });

    expect(supplyCol.abiCalldata.slice(0, 10)).toBe('0x238d6579'); // SELECTOR_MORPHO_SUPPLY_COLLATERAL
    const decodedSupplyCol = decodeFunctionData({
      abi: MORPHO_BLUE_ABI,
      data: supplyCol.abiCalldata,
    });
    expect(decodedSupplyCol.functionName).toBe('supplyCollateral');
    expect(decodedSupplyCol.args[1]).toBe(3_000_000n);
    expect(decodedSupplyCol.args[2]).toBe(SAMPLE_OWNER);
  });
});

describe('Exact-amount ERC-20 approval guard (maxUint256 forbidden)', () => {
  it('encodes approve(spender, exactAmount) with exact amount only', () => {
    const exactAmount = 1_200_000_000n;
    const data = encodeExactApproveCalldata(INK_TYDRO_POOL, exactAmount);
    expect(data.slice(0, 10)).toBe('0x095ea7b3');

    const decoded = decodeApproveAmount(data);
    expect(decoded.spender).toBe(INK_TYDRO_POOL);
    expect(decoded.amount).toBe(exactAmount);
    expect(decoded.amount).not.toBe(maxUint256);
  });

  it('rejects maxUint256 unlimited approval and non-positive amounts', () => {
    const max256 = 2n ** 256n - 1n;
    expect(max256).toBe(maxUint256);
    expect(() => encodeExactApproveCalldata(INK_TYDRO_POOL, max256)).toThrow(/maxUint256/i);
    expect(() => encodeExactApproveCalldata(BASE_MORPHO_BLUE, maxUint256)).toThrow(/maxUint256/i);
    expect(() => encodeExactApproveCalldata(INK_TYDRO_POOL, 0n)).toThrow(/greater than zero/i);
    expect(() => encodeExactApproveCalldata(INK_TYDRO_POOL, -1n)).toThrow(/greater than zero/i);
  });
});

describe('Mainnet verified contract & market addresses (P0-1, P0-2)', () => {
  it('uses verified Ink Tydro Main Pool and real reserve tokens', () => {
    expect(INK_TYDRO_POOL).toBe(getAddress('0x2816cf15F6d2A220E789aA011D5EE4eB6c47FEbA'));
    expect(INK_TYDRO_POOL_ADDRESSES_PROVIDER).toBe(
      getAddress('0x4172E6aAEC070ACB31aaCE343A58c93E4C70f44D'),
    );
    expect(INK_TYDRO_PROTOCOL_DATA_PROVIDER).toBe(
      getAddress('0x96086C25d13943C80Ff9a19791a40Df6aFC08328'),
    );
    expect(MARKET_ONCHAIN_CONFIG['tydro-kbtc-usdc'].collateralToken.address).toBe(
      getAddress('0x73E0C0d45E048D25Fc26Fa3159b0aA04BfA4Db98'),
    );
    expect(MARKET_ONCHAIN_CONFIG['tydro-kbtc-usdc'].debtToken.address).toBe(
      getAddress('0x2D270e6886d130D724215A266106e6832161EAEd'),
    );
    expect(MARKET_ONCHAIN_CONFIG['tydro-weeth-weth'].collateralToken.address).toBe(
      getAddress('0xA3D68b74bF0528fdD07263c60d6488749044914b'),
    );
    expect(MARKET_ONCHAIN_CONFIG['tydro-weeth-weth'].debtToken.address).toBe(
      getAddress('0x4200000000000000000000000000000000000006'),
    );
    expect(shortenAddress(INK_TYDRO_POOL)).toBe('0x2816…FEbA');
  });

  it('uses verified Base Morpho Blue morpho-cbbtc-weth oracle matching canonical marketId', () => {
    const params = MARKET_ONCHAIN_CONFIG['morpho-cbbtc-weth'].morphoParams!;
    expect(params.oracle).toBe(getAddress('0x10b95702a0ce895972C91e432C4f7E19811D320E'));
    const encoded = encodeAbiParameters(
      [
        { type: 'address' },
        { type: 'address' },
        { type: 'address' },
        { type: 'address' },
        { type: 'uint256' },
      ],
      [params.loanToken, params.collateralToken, params.oracle, params.irm, params.lltv],
    );
    expect(keccak256(encoded)).toBe(BASE_MORPHO_MARKET_ID_CBBTC_WETH);
  });
});

describe('Simulation staleness (60s), failure gate, and EIP-1193 flow', () => {
  function buildMockProvider(opts: {
    chainIdHex?: Hex;
    balance: bigint;
    allowance: bigint;
    defenseReverts?: string;
    gasLimitHex?: Hex;
    gasPriceHex?: Hex;
    receiptStatus?: '0x1' | '0x0' | null;
  }): { provider: Eip1193Provider; methodsCalled: string[] } {
    const methodsCalled: string[] = [];
    const provider: Eip1193Provider = {
      async request({ method, params }) {
        methodsCalled.push(method);
        if (method === 'eth_chainId') {
          return opts.chainIdHex ?? '0xdef1';
        }
        if (method === 'eth_getTransactionReceipt') {
          if (opts.receiptStatus === null || opts.receiptStatus === undefined) {
            return null;
          }
          return { status: opts.receiptStatus };
        }
        if (method === 'eth_call') {
          const callObj = (Array.isArray(params) ? params[0] : {}) as { to?: string; data?: string };
          const selector = callObj.data?.slice(0, 10);
          if (selector === '0x70a08231') {
            // balanceOf
            return encodeAbiParameters([{ type: 'uint256' }], [opts.balance]);
          }
          if (selector === '0xdd62ed3e') {
            // allowance
            return encodeAbiParameters([{ type: 'uint256' }], [opts.allowance]);
          }
          if (selector === '0x095ea7b3') {
            // approve
            return encodeAbiParameters([{ type: 'bool' }], [true]);
          }
          if (opts.defenseReverts) {
            throw new Error(opts.defenseReverts);
          }
          return '0x0000000000000000000000000000000000000000000000000000000047868c00';
        }
        if (method === 'eth_estimateGas') {
          return opts.gasLimitHex ?? '0x2d2a8'; // 185,000
        }
        if (method === 'eth_gasPrice') {
          return opts.gasPriceHex ?? '0x2540be400'; // 10 gwei -> ~$0.01 at 185k gas
        }
        throw new Error(`Unexpected RPC method: ${method}`);
      },
    };
    return { provider, methodsCalled };
  }

  it('enforces 60s staleness and disables Sign when stale, inputs changed, or failed', async () => {
    const exactAmount = usdToExactTokenAmount(1200, MARKET_ONCHAIN_CONFIG['tydro-kbtc-usdc'].debtToken);
    expect(exactAmount).toBe(1_200_000_000n);

    const { provider } = buildMockProvider({
      balance: 5_000_000_000n,
      allowance: 5_000_000_000n,
    });

    const t0 = 1_700_000_000_000;
    const simResult = await runDefenseSimulation({
      provider,
      account: SAMPLE_OWNER,
      marketId: 'tydro-kbtc-usdc',
      action: 'repay',
      exactAmount,
      targetHf: 1.45,
      nowMs: () => t0,
    });

    expect(simResult.ok).toBe(true);
    if (!simResult.ok) return;

    const passedState: DrawerTxState = {
      status: 'passed',
      account: SAMPLE_OWNER,
      simulation: simResult.simulation,
      approvalStep: 'none',
    };

    // Fresh (< 60s): sign allowed
    expect(isSimulationStale(t0, t0 + SIMULATION_STALE_MS - 1)).toBe(false);
    expect(canSignTransaction(passedState, t0 + 59_999)).toBe(true);

    // At exactly 60s: stale -> sign disabled and transitions to stale state
    expect(isSimulationStale(t0, t0 + SIMULATION_STALE_MS)).toBe(true);
    expect(canSignTransaction(passedState, t0 + SIMULATION_STALE_MS)).toBe(false);
    const expired = expireSimulationIfStale(passedState, t0 + SIMULATION_STALE_MS);
    expect(expired.status).toBe('stale');
    expect(canSignTransaction(expired, t0 + SIMULATION_STALE_MS)).toBe(false);

    // Input change immediately marks passed state stale and disables sign
    const inputChanged = markStateStaleOnInputChange(passedState);
    expect(inputChanged.status).toBe('stale');
    expect(canSignTransaction(inputChanged, t0 + 1000)).toBe(false);

    // Failed state always disables sign
    const failedState: DrawerTxState = {
      status: 'failed',
      account: SAMPLE_OWNER,
      reason: 'execution reverted: no variable debt',
    };
    expect(canSignTransaction(failedState, t0)).toBe(false);
  });

  it('returns failed state when eth_call reverts and builds exact-amount approve when allowance is low', async () => {
    const exactAmount = 1_200_000_000n;

    // 1) Revert case (non-allowance revert)
    const { provider: revertingProvider } = buildMockProvider({
      balance: 5_000_000_000n,
      allowance: 5_000_000_000n,
      defenseReverts: 'execution reverted: No debt of selected type',
    });
    const failed = await runDefenseSimulation({
      provider: revertingProvider,
      account: SAMPLE_OWNER,
      marketId: 'tydro-kbtc-usdc',
      action: 'repay',
      exactAmount,
      targetHf: 1.45,
    });
    expect(failed.ok).toBe(false);
    if (!failed.ok) {
      expect(failed.reason).toContain('No debt of selected type');
    }

    // 2) Low allowance case: requires exactAmount approve (NEVER maxUint256)
    const { provider: approveNeededProvider } = buildMockProvider({
      balance: 5_000_000_000n,
      allowance: 0n,
      defenseReverts: 'ERC20InsufficientAllowance',
    });
    const approveSim = await runDefenseSimulation({
      provider: approveNeededProvider,
      account: SAMPLE_OWNER,
      marketId: 'tydro-kbtc-usdc',
      action: 'repay',
      exactAmount,
      targetHf: 1.45,
    });
    expect(approveSim.ok).toBe(true);
    if (approveSim.ok) {
      expect(approveSim.simulation.needsApproval).toBe(true);
      expect(approveSim.simulation.defenseSimulated).toBe(false);
      expect(approveSim.simulation.approveCalldata).not.toBeNull();
      const decoded = decodeApproveAmount(approveSim.simulation.approveCalldata!);
      expect(decoded.amount).toBe(exactAmount);
      expect(decoded.amount).not.toBe(maxUint256);
    }
  });

  it('returns timeout (never success) when waitForTransactionReceipt exhausts polling attempts', async () => {
    const { provider: pendingProvider } = buildMockProvider({
      balance: 5_000_000_000n,
      allowance: 5_000_000_000n,
      receiptStatus: null,
    });
    const timedOut = await waitForTransactionReceipt(
      pendingProvider,
      '0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
      3,
      1,
    );
    expect(timedOut.status).toBe('timeout');

    const { provider: confirmedProvider } = buildMockProvider({
      balance: 5_000_000_000n,
      allowance: 5_000_000_000n,
      receiptStatus: '0x1',
    });
    const confirmed = await waitForTransactionReceipt(
      confirmedProvider,
      '0xbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',
      2,
      1,
    );
    expect(confirmed.status).toBe('success');

    const { provider: revertedProvider } = buildMockProvider({
      balance: 5_000_000_000n,
      allowance: 5_000_000_000n,
      receiptStatus: '0x0',
    });
    const reverted = await waitForTransactionReceipt(
      revertedProvider,
      '0xcccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc',
      2,
      1,
    );
    expect(reverted.status).toBe('reverted');
  });

  it('re-simulates real defense TX after 1/2 approve confirms and blocks 2/2 if defense reverts', async () => {
    const exactAmount = 1_200_000_000n;
    const approveTxHash =
      '0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef' as Hex;

    // 1) Approve confirms -> defense TX re-simulation passes with defenseSimulated === true
    const { provider: passAfterApprove, methodsCalled: passMethods } = buildMockProvider({
      balance: 5_000_000_000n,
      allowance: exactAmount,
      receiptStatus: '0x1',
    });
    const okOutcome = await confirmApprovalAndResimulate({
      provider: passAfterApprove,
      account: SAMPLE_OWNER,
      marketId: 'tydro-kbtc-usdc',
      action: 'repay',
      exactAmount,
      targetHf: 1.45,
      approveTxHash,
      maxAttempts: 2,
      intervalMs: 1,
    });
    expect(okOutcome.status).toBe('resimulated');
    if (okOutcome.status === 'resimulated') {
      expect(okOutcome.result.ok).toBe(true);
      if (okOutcome.result.ok) {
        expect(okOutcome.result.simulation.needsApproval).toBe(false);
        expect(okOutcome.result.simulation.defenseSimulated).toBe(true);
      }
    }
    expect(passMethods).toContain('eth_getTransactionReceipt');
    expect(passMethods).toContain('eth_estimateGas');

    // 2) Approve confirms -> defense TX re-simulation reverts (e.g. no debt) -> blocks 2/2 Sign
    const { provider: revertAfterApprove } = buildMockProvider({
      balance: 5_000_000_000n,
      allowance: exactAmount,
      defenseReverts: 'execution reverted: No debt of selected type',
      receiptStatus: '0x1',
    });
    const failOutcome = await confirmApprovalAndResimulate({
      provider: revertAfterApprove,
      account: SAMPLE_OWNER,
      marketId: 'tydro-kbtc-usdc',
      action: 'repay',
      exactAmount,
      targetHf: 1.45,
      approveTxHash,
      maxAttempts: 2,
      intervalMs: 1,
    });
    expect(failOutcome.status).toBe('resimulated');
    if (failOutcome.status === 'resimulated') {
      expect(failOutcome.result.ok).toBe(false);
    }

    // 3) Approve receipt times out -> returns timeout without advancing to 2/2 Sign
    const { provider: timeoutProvider } = buildMockProvider({
      balance: 5_000_000_000n,
      allowance: 0n,
      receiptStatus: null,
    });
    const timeoutOutcome = await confirmApprovalAndResimulate({
      provider: timeoutProvider,
      account: SAMPLE_OWNER,
      marketId: 'tydro-kbtc-usdc',
      action: 'repay',
      exactAmount,
      targetHf: 1.45,
      approveTxHash,
      maxAttempts: 2,
      intervalMs: 1,
    });
    expect(timeoutOutcome.status).toBe('timeout');
  });

  it('re-checks eth_chainId at start of simulation and aborts immediately on wrong chain', async () => {
    const { provider, methodsCalled } = buildMockProvider({
      chainIdHex: '0x1', // Ethereum mainnet instead of Ink (57073 / 0xdef1)
      balance: 5_000_000_000n,
      allowance: 5_000_000_000n,
    });

    const chainCheck = await verifyProviderChainId(provider, 57073);
    expect(chainCheck).toEqual({ ok: false, actualChainId: 1 });

    const simRes = await runDefenseSimulation({
      provider,
      account: SAMPLE_OWNER,
      marketId: 'tydro-kbtc-usdc',
      action: 'repay',
      exactAmount: 1_200_000_000n,
      targetHf: 1.45,
    });
    expect(simRes.ok).toBe(false);
    if (!simRes.ok) {
      expect(simRes.wrongChain).toBe(true);
      if (simRes.wrongChain) {
        expect(simRes.actualChainId).toBe(1);
      }
    }
    // Must abort before any eth_call / eth_estimateGas is dispatched
    expect(methodsCalled.every((m) => m === 'eth_chainId')).toBe(true);
  });

  it('looks up on-chain oracle prices for non-stablecoins and falls back cleanly to snapshot reference', async () => {
    const oracleAddr = getAddress('0x3333333333333333333333333333333333333333');
    // Tydro kBTC live oracle lookup ($96,500 at 8 decimals = 96500_00000000)
    const tydroOracleProvider: Eip1193Provider = {
      async request({ method, params }) {
        if (method === 'eth_call') {
          const callObj = (Array.isArray(params) ? params[0] : {}) as { to?: string; data?: string };
          if (callObj.to?.toLowerCase() === INK_TYDRO_POOL_ADDRESSES_PROVIDER.toLowerCase()) {
            return encodeAbiParameters([{ type: 'address' }], [oracleAddr]);
          }
          if (callObj.to?.toLowerCase() === oracleAddr.toLowerCase()) {
            return encodeAbiParameters([{ type: 'uint256' }], [9_650_000_000_000n]);
          }
        }
        throw new Error('unexpected');
      },
    };
    const liveKbtc = await fetchOnChainTokenPriceUsd(
      tydroOracleProvider,
      'tydro-kbtc-usdc',
      'add_collateral',
    );
    expect(liveKbtc.priceSource).toBe('oracle');
    expect(liveKbtc.priceUsd).toBe(96500);

    // Base Morpho cbBTC/USDC oracle.price() at 10^(36 + 6 - 8) = 10^34 scale ($94,000)
    const morphoOracleProvider: Eip1193Provider = {
      async request({ method }) {
        if (method === 'eth_call') {
          return encodeAbiParameters([{ type: 'uint256' }], [94_000n * 10n ** 34n]);
        }
        throw new Error('unexpected');
      },
    };
    const liveCbbtc = await fetchOnChainTokenPriceUsd(
      morphoOracleProvider,
      'morpho-cbbtc-usdc',
      'add_collateral',
    );
    expect(liveCbbtc.priceSource).toBe('oracle');
    expect(liveCbbtc.priceUsd).toBe(94000);

    // Oracle failure -> clean fallback to snapshot reference price
    const failingOracleProvider: Eip1193Provider = {
      async request() {
        throw new Error('oracle call reverted');
      },
    };
    const fallbackKbtc = await fetchOnChainTokenPriceUsd(
      failingOracleProvider,
      'tydro-kbtc-usdc',
      'add_collateral',
    );
    expect(fallbackKbtc.priceSource).toBe('snapshot');
    expect(fallbackKbtc.priceUsd).toBe(MARKET_ONCHAIN_CONFIG['tydro-kbtc-usdc'].collateralToken.refPriceUsd);

    // Stablecoin USDC needs no oracle lookup
    const stableUsdc = await fetchOnChainTokenPriceUsd(
      failingOracleProvider,
      'tydro-kbtc-usdc',
      'repay',
    );
    expect(stableUsdc).toEqual({ priceUsd: 1, priceSource: 'stablecoin' });
  });

  it('classifies simulation failures into plain-language EN/KO messages', () => {
    const en = getCopy('en');
    const ko = getCopy('ko');

    expect(classifySimulationFailure('execution reverted: No debt of selected type', 'repay')).toBe(
      'no_debt',
    );
    expect(classifySimulationFailure('execution reverted: 39', 'repay')).toBe('no_debt');
    expect(
      classifySimulationFailure('Insufficient USDC balance (10 available, need 1,200)', 'repay'),
    ).toBe('insufficient_balance');
    expect(classifySimulationFailure('User rejected the request', 'repay')).toBe('user_rejected');
    expect(classifySimulationFailure('execution reverted: unknown reason', 'add_collateral')).toBe(
      'reverted',
    );

    expect(en.drawerFailurePlainSummary('no_debt', 'USDC', 'Tydro')).toBe(
      'This wallet has no USDC debt on Tydro, so there is nothing to repay. The amounts above come from the calculator, not your wallet.',
    );
    expect(ko.drawerFailurePlainSummary('no_debt', 'USDC', 'Tydro')).toBe(
      '이 지갑에는 Tydro에 갚을 USDC 대출이 없습니다. 위 금액은 지갑이 아니라 계산기 입력값 기준입니다.',
    );
  });

  it('uses Stage 1 v2 approved EN/KO copy with zero forbidden terms', () => {
    const en = getCopy('en');
    const ko = getCopy('ko');

    expect(en.noWalletBadge).toBe('No wallet needed to calculate');
    expect(ko.noWalletBadge).toBe('계산엔 지갑 필요 없음');
    expect(en.previewRepayBtn('$1,200')).toBe('Preview $1,200 repay');
    expect(en.previewTopUpBtn('$2,000')).toBe('Preview $2,000 top-up');
    expect(ko.previewRepayBtn('$1,200')).toBe('상환 $1,200 미리보기');
    expect(ko.previewTopUpBtn('$2,000')).toBe('담보 $2,000 보충 미리보기');
    expect(en.drawerTrustLine('Tydro')).toBe(
      'Non-custodial · Calls the official Tydro contract directly',
    );
    expect(ko.drawerTrustLine('Tydro')).toBe('비수탁 · 공식 Tydro 컨트랙트 직접 호출');
    expect(en.drawerSimPassedBanner).toBe('Simulation passed');
    expect(ko.drawerSimPassedBanner).toBe('시뮬레이션 통과');
    expect(en.drawerSimApprovalOnlyBanner).toBe(
      'Approval simulated · Defense TX will be simulated after approval',
    );
    expect(ko.drawerSimApprovalOnlyBanner).toBe(
      '승인 시뮬레이션 통과 · 승인 후 방어 TX를 이어서 검증합니다',
    );
    expect(en.drawerApprovalNeededFirstNote).toBe('Needed first');
    expect(ko.drawerApprovalNeededFirstNote).toBe('먼저 필요');
    expect(en.drawerApproveNextRepayNote('1,200', 'USDC')).toBe('Next: 2/2 Repay 1,200 USDC');
    expect(ko.drawerApproveNextRepayNote('1,200', 'USDC')).toBe('다음: 2/2 1,200 USDC 상환');
    expect(en.drawerChangeAmountLink).toBe('Change amount');
    expect(ko.drawerChangeAmountLink).toBe('금액 바꾸기');
    expect(en.drawerExactApprovalText('1,200', 'USDC')).toBe('Exact 1,200 USDC, not unlimited');
    expect(ko.drawerExactApprovalText('1,200', 'USDC')).toBe(
      '정확히 1,200 USDC만 승인 (무제한 아님)',
    );
  });
});
