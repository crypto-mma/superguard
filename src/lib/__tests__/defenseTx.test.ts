import { decodeFunctionData, encodeAbiParameters, getAddress, maxUint256, type Address, type Hex } from 'viem';
import { describe, expect, it } from 'vitest';
import {
  BASE_MORPHO_BLUE,
  INK_TYDRO_POOL,
  MARKET_ONCHAIN_CONFIG,
  MORPHO_BLUE_ABI,
  SIMULATION_STALE_MS,
  TYDRO_POOL_ABI,
  canSignTransaction,
  decodeApproveAmount,
  encodeDefenseCalldata,
  encodeErc8021DataSuffix,
  encodeExactApproveCalldata,
  expireSimulationIfStale,
  isSimulationStale,
  markStateStaleOnInputChange,
  runDefenseSimulation,
  usdToExactTokenAmount,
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

describe('Simulation staleness (60s), failure gate, and EIP-1193 flow', () => {
  function buildMockProvider(opts: {
    balance: bigint;
    allowance: bigint;
    defenseReverts?: string;
    gasLimitHex?: Hex;
    gasPriceHex?: Hex;
  }): { provider: Eip1193Provider; methodsCalled: string[] } {
    const methodsCalled: string[] = [];
    const provider: Eip1193Provider = {
      async request({ method, params }) {
        methodsCalled.push(method);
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
      expect(approveSim.simulation.approveCalldata).not.toBeNull();
      const decoded = decodeApproveAmount(approveSim.simulation.approveCalldata!);
      expect(decoded.amount).toBe(exactAmount);
      expect(decoded.amount).not.toBe(maxUint256);
    }
  });

  it('uses Stage 1 approved EN/KO copy with zero forbidden terms', () => {
    const en = getCopy('en');
    const ko = getCopy('ko');

    expect(en.noWalletBadge).toBe('No wallet needed to calculate');
    expect(ko.noWalletBadge).toBe('계산엔 지갑 필요 없음');
    expect(en.previewRepayBtn('$1,200')).toBe('Preview $1,200 repay');
    expect(en.previewTopUpBtn('$2,000')).toBe('Preview $2,000 top-up');
    expect(ko.previewRepayBtn('$1,200')).toBe('상환 $1,200 미리보기');
    expect(ko.previewTopUpBtn('$2,000')).toBe('담보 $2,000 보충 미리보기');
    expect(en.drawerTrustLine('Tydro')).toBe(
      'Non-custodial · Calls the official Tydro contract directly · No SuperGuard fee',
    );
    expect(en.drawerExactApprovalText('1,200', 'USDC')).toBe('Exact 1,200 USDC, not unlimited');
    expect(ko.drawerExactApprovalText('1,200', 'USDC')).toBe(
      '정확히 1,200 USDC만 승인 (무제한 아님)',
    );
  });
});
