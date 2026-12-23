# SuperGuard

Non-custodial DeFi lending liquidation risk calculator, opt-in defense transaction drawer, and dry-run Rust keeper engine for **Base Morpho Blue** and **Ink Tydro**.

Check lending liquidation risk and compare Repay Debt vs Add Collateral (up to 40% less capital on standard markets) with no wallet needed to calculate.

## Project Summary

| Item | Detail |
| --- | --- |
| Live App | [https://crypto-mma.github.io/superguard/](https://crypto-mma.github.io/superguard/) |
| License | MIT ([LICENSE](./LICENSE)) |
| Frontend Test Suite | `vitest` (`npm test`): **47/47 PASS** (Fable 5.2 math, `ERC-8021` Rust parity, exact approval, simulation & staleness guards) |
| Rust Keeper Test Suite | `cargo test --release`: **51/51 PASS** (`tokio` + `alloy`, 3-tier hysteresis, G1-G5 hard guards, `ERC-8021` round-trip, Telegram alert bot) |
| Builder Attribution | None today. No builder code has been issued to this project, so transactions carry no `ERC-8021` tag |
| Protocol Fees | `$0` SuperGuard fee; calls official Base Morpho Blue and Ink Tydro contracts directly |

## Mainnet Contract Registry (Live Read-Only RPC Checked)

All contract addresses below are checked against live public RPCs via `cargo run --release --bin rpc_check` (zero signers, zero private keys, read-only calls only):

| Network | Protocol | Canonical Contract | Coverage | On-Chain RPC Check |
| --- | --- | --- | --- | --- |
| **Base** (`8453`) | **Morpho Blue** | [`0xBBBBBbbBBb9cC5e90e3b3Af64bdAF62C37EEFFCb`](https://basescan.org/address/0xBBBBBbbBBb9cC5e90e3b3Af64bdAF62C37EEFFCb) | 3 active markets: `cbBTC/USDC` (LLTV 86%), `WETH/USDC` (LLTV 86%), `cbBTC/WETH` (LLTV 91.5%) | `market(id)` returns `lastUpdate > 0` for all 3 markets |
| **Ink** (`57073`) | **Tydro Main Pool** | [`0x2816cf15F6d2A220E789aA011D5EE4eB6c47FEbA`](https://explorer.inkonchain.com/address/0x2816cf15F6d2A220E789aA011D5EE4eB6c47FEbA) | 4 registered reserves: `kBTC`, `USDC`, `WETH`, `weETH` (incl. `weETH/WETH` E-Mode) | `PoolAddressesProvider.getPool()` matches Main Pool & `getReservesList()` contains all 4 reserves |

Supporting mainnet addresses:
- Ink Tydro `PoolAddressesProvider`: `0x4172E6aAEC070ACB31aaCE343A58c93E4C70f44D`
- Ink Tydro `ProtocolDataProvider`: `0x96086C25d13943C80Ff9a19791a40Df6aFC08328`
- Base Morpho Blue `AdaptiveCurveIRM`: `0x46415998764C29aB2a25CbeA6254146D50D22687`

## Architecture Overview

```text
+--------------------------------------------+
| 1. Zero-Wallet Fable 5.2 Calculator        |  src/lib/math.ts, src/lib/markets.ts
|    Client-side HF, 5d/20d barrier risk,    |  RiskCard, DefenseCard, ShareCard (PNG)
|    Repay vs Add Collateral comparison      |  Zero RPC / zero wallet calls on load
+---------------------+----------------------+
                      | User clicks "Preview repay" / "Preview top-up"
                      v
+--------------------------------------------+
| 2. Opt-in Defense TX Drawer                |  src/lib/defenseTx.ts
|    viem ABI encoding                       |  src/components/DefenseTxDrawer.tsx
|    EIP-1193 eth_call / eth_estimateGas     |  Exact approval, 60s stale gate
+---------------------+----------------------+
                      | Shared Fable 5.2 math & byte-exact ERC-8021 Schema 0 spec
                      v
+--------------------------------------------+
| 3. Rust Dry-Run Keeper Crate               |  crates/superguard-keeper/
|    tokio + alloy read-only RPC & ABI       |  hysteresis.rs (Tier 1-3, Std & E-Mode)
|    5 hard safety guards (G1-G5) + audit    |  guards.rs, erc8021.rs, bin/rpc_check.rs
+--------------------------------------------+
```

### Layer Breakdown

| Component | Path | What It Does |
| --- | --- | --- |
| **Fable 5.2 Calculator & Share Cards** | `src/lib/math.ts`, `src/lib/markets.ts`, `src/components/ShareCard.tsx` | Computes Health Factor, drop buffer, 5-day and 20-day discrete-monitoring liquidation probability, and Repay vs Add Collateral capital delta. Exports dark `16:9` (`2400x1350`) and `4:5` (`2160x2700`) PNG result cards locally with bundled Pretendard and JetBrains Mono fonts. Syncs full state to URL query params with EN/KO copy. |
| **Opt-in Defense TX Drawer** | `src/lib/defenseTx.ts`, `src/components/DefenseTxDrawer.tsx` | Builds direct calldata for canonical Ink Tydro (`repay`, `supply`) and Base Morpho Blue (`repay`, `supplyCollateral`) contracts using `viem`. Runs live `eth_chainId`, ERC-20 `balanceOf`/`allowance`, on-chain oracle price lookup, `eth_call`, and `eth_estimateGas` simulation before enabling wallet signing. |
| **Rust Keeper (`superguard-keeper`)** | `crates/superguard-keeper/` | Dry-run `tokio` + `alloy` (`#![forbid(unsafe_code)]`) defense engine implementing Fable 5.2 3-tier hysteresis (`Tier 1 Alert` HF <= 1.35 / 1.07 E-Mode or 5d risk >= 10%; `Tier 2 Auto-Defend` HF <= 1.20 / 1.04 E-Mode sustained 2 consecutive blocks or >= 15s; `Tier 3 Emergency` HF <= 1.08 / 1.02 E-Mode immediate) and 5 hard safety guards (G1-G5). |

### Rust Keeper 5 Hard Safety Guards (G1-G5)

1. **G1 (Oracle vs TWAP Divergence)**: Halts if `|oracle - twap| / twap > 3.0%` or either price is non-positive/non-finite.
2. **G2 (Slippage & Pre-Simulation HF Delta)**: Caps slippage at `50 bps` (Tier 2) or `100 bps` (Tier 3) and requires `eth_call` pre-simulation to succeed with `HF_after >= HF_before + 0.10`.
3. **G3 (Per-Position Mutex, Cooldown & 24h Cap)**: Enforces a non-blocking per-position `tokio::sync::Mutex`, `180s` minimum cooldown on Tier 2 (bypassed on Tier 3 Emergency), and a hard `6 actions / 24h` rolling cap on both Tier 2 and Tier 3.
4. **G4 (Gas Economics Cut)**: Enforces `tx_gas_usd <= min($25, 20% * avoided_liquidation_penalty_usd)` on Tier 2 and a `$150` emergency ceiling on Tier 3.
5. **G5 (Strict Selector Allowlist, Canonical Target & ERC-8021 Parity)**: Verifies canonical target contract, `onBehalfOf == position_owner`, allowlisted 4-byte selector only, and round-trip `ERC-8021` Schema 0 suffix integrity.

## Safety Invariants

SuperGuard enforces the following non-custodial invariants in code and automated tests:

1. **Exact-Amount ERC-20 Approve Only (`maxUint256` Rejected)**: `encodeExactApproveCalldata` in `src/lib/defenseTx.ts` strictly encodes `approve(spender, exactAmount)` and throws on `0` or `maxUint256`.
2. **Zero Auto-Reconnect on First Visit**: Initial page load performs zero `eth_accounts`, `eth_requestAccounts`, or wallet provider calls. Wallet interaction happens only when the user opens the Defense TX Drawer and explicitly clicks **Connect wallet to simulate**.
3. **60-Second Stale Simulation Gate**: Passed simulations expire automatically after `60s` (`SIMULATION_STALE_MS = 60_000`) and also invalidate immediately whenever any calculator input changes, blocking Sign until the user re-simulates.
4. **Mandatory Post-Approve Defense Re-Simulation**: When an ERC-20 allowance is below `exactAmount`, Step 1/2 simulates and sends exact-amount approval only; after confirmation, the drawer automatically re-runs full defense `eth_call` + `eth_estimateGas` simulation before enabling Step 2/2 Sign.
5. **Forbidden Withdrawal & Transfer Selectors**: Only 4 defense selectors are encoded across TypeScript and Rust:
   - Allowlisted: Tydro `repay` (`0x573ade81`), Tydro `supply` (`0x617ba037`), Morpho Blue `repay` (`0x20b76e81`), Morpho Blue `supplyCollateral` (`0x238d6579`).
   - Explicitly rejected (zero encoders in codebase): ERC-20 `transfer` (`0xa9059cbb`), `transferFrom` (`0x23b872dd`), Aave/Tydro `withdraw` (`0x69328dec`), Morpho `withdraw` (`0x5c2bea49`), and Morpho `withdrawCollateral` (`0x8720316d`).
6. **Dry-Run-Only Rust Keeper**: `crates/superguard-keeper` enforces `#![forbid(unsafe_code)]`, holds zero private keys or signers, and exposes no transaction broadcast methods. It emits structured JSON `DryRunTxPlan` audit records and performs strictly read-only JSON-RPC checks.

## Base Builder Code Attribution (`ERC-8021`)

No builder code has been issued to this project, so the live app attaches no `ERC-8021` tag and its transactions are not attributed to anyone.

The code can append a Schema 0 tail suffix (`[ascii_codes][codes_len:1B][0x00][0x8021 * 8]`) via `ox/erc8021` in the browser, checked for byte-for-byte parity with `superguard_keeper::erc8021` in Rust. It does so only when a registered code is set at build time:

```bash
VITE_SUPERGUARD_BUILDER_CODE=your_base_builder_code npm run build
```

## Market Parameter Source Table

Snapshot date: **2026-12-18 KST**

| Chain | Protocol | Market | Max LTV | LT / LLTV | Liquidation Penalty / LIF | Volatility Regime | Default Target HF | Reference Source |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Ink | Tydro | `kBTC/USDC` | 85% | LT 87% | 5% (Aave V3 close factor) | 50% Normal / 80% High (default 50%) | 1.45 (alt 1.75) | [Tydro Docs](https://docs.tydro.com) |
| Ink | Tydro | `weETH/WETH` (E-Mode) | 93% | LT 95% | ~1% E-Mode penalty (Aave V3 close factor) | Auto relative 6% | 1.12 | [Tydro Docs](https://docs.tydro.com) |
| Base | Morpho Blue | `cbBTC/USDC` | - | LLTV 86% | ~4.38% LIF (`min(15%, 1/(1-0.3*(1-LLTV))-1)`) | 50% Normal / 80% High (default 50%) | 1.45 (alt 1.75) | [Morpho Blue Docs](https://docs.morpho.org) |
| Base | Morpho Blue | `WETH/USDC` | - | LLTV 86% | ~4.38% LIF | 50% Normal / 80% High (default 50%) | 1.45 (alt 1.75) | [Morpho Blue Docs](https://docs.morpho.org) |
| Base | Morpho Blue | `cbBTC/WETH` | - | LLTV 91.5% | ~2.62% LIF | Auto relative 40% | 1.45 | [Morpho Blue Docs](https://docs.morpho.org) |

## Fable 5.2 Model Summary

- **Health Factor**: `HF = (C * LT) / D` (`debt <= 0` is safe; `HF <= 1.0` sets `d_liq = 0` and `P_liq = 100%`).
- **Drop buffer**: `d_liq = max(0, 1 - 1 / HF)`.
- **Discrete-monitoring barrier**: `b = -ln(1 - d_liq)`, `sigma_daily = sigma_ann / sqrt(365)`, `b_eff = max(0, b - 0.5826 * sigma_daily)`.
- **Horizon liquidation probability (`T in {5, 20}`)**: `P_liq(T) = min(1, 2 * Phi(-b_eff / (sigma_ann * sqrt(T / 365) * 1.12)))`.
- **Defense capital comparison**:
  - Repay Debt: `delta_D = max(0, D - (C * LT) / HF_target)`
  - Add Collateral: `delta_C = max(0, (HF_target * D) / LT - C)`
  - Capital difference: `lessCapPct = (1 - delta_D / delta_C) * 100 = (1 - LT / HF_target) * 100`
- **Liquidation penalty reference**: `D * penaltyRate` (with Aave V3 close-factor note for Tydro and up-to-100% liquidation note for Morpho Blue).

## Honest Scope & Limitations

- **Model assumptions**: Fable 5.2 uses a continuous log-normal barrier with discrete-monitoring correction and static market parameters (Snapshot `2026-12-18 KST`). It is an educational risk estimate, not financial advice, and does not model sudden oracle gaps, borrow-rate accrual over 20 days, or DEX liquidity shocks.
- **Manual calculator inputs**: Because the calculator avoids wallet reads on initial load, collateral and debt USD values come from user input rather than auto-indexing wallet positions. When the user connects a wallet inside the Defense TX Drawer, simulation checks the user's real token balance, allowance, and on-chain debt against the entered defense amount.
- **Oracle price fallback**: For non-stablecoin defense actions, the drawer queries live Ink Tydro / Base Morpho Blue on-chain oracles when connected and falls back to snapshot reference prices (explicitly labeled in the UI) if an oracle call is unavailable.
- **Dry-run keeper stage**: `crates/superguard-keeper` currently operates in dry-run + read-only RPC mode only. Automated on-chain keeper execution (for example via delegated smart-account permissions or scoped session keys) is intentionally deferred to a future stage.
- **No custom smart contracts**: SuperGuard deploys zero custom contracts and routes transactions directly to canonical Morpho Blue and Tydro Pool contracts; therefore no custom contract audit applies in Stage 1.

## Telegram HF Alert Bot (`@SuperGuardAlertBot`)

**Free test service.** The bot runs on one computer. Alerts can be late or missed, so do not rely on it as your only protection.

Message `@SuperGuardAlertBot` with `/watch <0x_addr> <ink|base> <market_slug> [hf<threshold>]` to monitor a public Ink Tydro or Base Morpho Blue position (read-only, no wallet connect, no signing, max 5 positions per chat, `/status` to inspect, `/stop` to stop).
Run the tokenless read-only self-check locally with `cargo run --release --bin tg_alert_bot -- --self-check` (verifies Ink Tydro + Base Morpho Blue public RPC reads, atomic state persistence, and token redaction with zero Telegram API calls).
To run your own copy, export `TELEGRAM_BOT_TOKEN` in your shell and run `cargo run --release --bin tg_alert_bot`. Set the state file with `--state-file <path>` or `SUPERGUARD_STATE_PATH` (default `./superguard-tg-state.json`). The process exits with an error if its monitoring loop stops, so run it under a service manager that restarts it.

## Development & Verification

```bash
# Frontend: calculator, PNG card export, and opt-in transaction drawer
npm install
npm test              # 47/47 vitest tests
npm run build         # TypeScript check + production Vite bundle
npm run dev           # Local dev server

# Rust keeper crate: Fable 5.2 hysteresis, G1-G5 guards, ERC-8021, live RPC check
cargo test --release                          # 51/51 integration tests
cargo clippy --all-targets -- -D warnings     # Zero clippy warnings
cargo run --release --bin rpc_check           # Live read-only Base & Ink RPC check
```

## License

MIT. See [LICENSE](./LICENSE).
