# SuperGuard (Stage 1)

No-wallet DeFi lending liquidation risk calculator, optional non-custodial ERC-8021 defense preview drawer, and Rust keeper engine for **Ink Tydro** and **Base Morpho Blue**.

Live app: [https://crypto-mma.github.io/superguard/](https://crypto-mma.github.io/superguard/)

- **No wallet needed to calculate**: the calculator runs purely client-side with zero auto-connect or wallet popups on load.
- **Live Fable 5.2 barrier math**: computes Health Factor, drop buffer, 5-day and 20-day liquidation risk, and exact capital requirements for Repay Debt vs Add Collateral.
- **Optional ERC-8021 Defense TX Drawer**: open directly from the defense comparison card to inspect contract calldata, exact-amount ERC-20 approval (unlimited `maxUint256` approval is forbidden), `ox/erc8021` Schema 0 builder attribution suffix, and live EIP-1193 `eth_call` / `eth_estimateGas` simulation with a 60-second staleness guard.
- **Rust Keeper Crate (`crates/superguard-keeper`)**: Fable 5.2 Tier 1-3 hysteresis engine, 5 hard safety guards (G1 oracle/TWAP divergence, G2 slippage & pre-simulation HF delta, G3 per-position mutex/cooldown/24h cap, G4 gas economics, G5 strict selector allowlist + ERC-8021 Schema 0 byte-exact suffix), and read-only `rpc_check` CLI.
- **Dark PNG result cards**: export `16:9` (`2400x1350`) or `4:5` (`2160x2700`) share cards locally with bundled Pretendard and JetBrains Mono fonts (zero transaction UI on share cards).
- **URL sync + EN/KO**: all calculator inputs sync to query parameters and switch between English and Korean.

## Stage 1 Architecture

| Component | Path | Purpose |
| --- | --- | --- |
| Calculator & Optional TX Drawer | `src/` (`src/lib/defenseTx.ts`, `src/components/DefenseTxDrawer.tsx`) | No-wallet calculator + optional viem & `ox/erc8021` preview/simulation drawer (Ink Tydro Main Pool `0x2816cf15F6d2A220E789aA011D5EE4eB6c47FEbA`, Base Morpho Blue `0xBBBBBbbBBb9cC5e90e3b3Af64bdAF62C37EEFFCb`). |
| Rust Keeper Engine | `crates/superguard-keeper/` | Fable 5.2 risk math, hysteresis state machine, G1-G5 hard guards, `alloy` ABI + ERC-8021 Schema 0 encoder/decoder, read-only RPC verifier (`rpc_check`). |

### Base Builder Code Attribution (ERC-8021)

SuperGuard attaches an ERC-8021 Schema 0 tail suffix (`[ascii_codes][codes_len:1B][0x00][0x8021 * 8]`) to defense calldata via `ox/erc8021` (`Attribution.toDataSuffix`) in the browser and `superguard_keeper::erc8021` in Rust with byte-for-byte parity.

- Default builder code: `superguard`
- Override for a registered Base Builder Dashboard code via Vite environment variable:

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

- **Health Factor**: `HF = (C * LT) / D` (debt `<= 0` is safe; `HF <= 1.0` sets `d_liq = 0` and `P_liq = 100%`).
- **Drop buffer**: `d_liq = max(0, 1 - 1 / HF)`.
- **Discrete-monitoring barrier**: `b = -ln(1 - d_liq)`, `sigma_daily = sigma_ann / sqrt(365)`, `b_eff = max(0, b - 0.5826 * sigma_daily)`.
- **Horizon liquidation probability (`T in {5, 20}`)**: `P_liq(T) = min(1, 2 * Phi(-b_eff / (sigma_ann * sqrt(T / 365) * 1.12)))`.
- **Defense capital comparison**:
  - Repay Debt: `delta_D = max(0, D - (C * LT) / HF_target)`
  - Add Collateral: `delta_C = max(0, (HF_target * D) / LT - C)`
  - Capital difference: `lessCapPct = (1 - delta_D / delta_C) * 100 = (1 - LT / HF_target) * 100`
- **Liquidation penalty reference**: `D * penaltyRate` (with Aave V3 close-factor note for Tydro and up-to-100% liquidation note for Morpho Blue).

## Development & Verification

```bash
# Frontend (calculator + optional ERC-8021 drawer)
npm install
npm test
npm run dev
npm run build

# Rust keeper crate (Fable 5.2 hysteresis, G1-G5 guards, ERC-8021)
cargo test --release
cargo clippy --all-targets -- -D warnings
cargo run --release --bin rpc_check
```

## License

MIT. See [LICENSE](./LICENSE).
