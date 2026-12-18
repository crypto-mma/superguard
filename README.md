# SuperGuard (Stage 0)

No-wallet DeFi lending liquidation risk calculator and collateral defense comparator for **Ink Tydro** and **Base Morpho Blue**.

Live app: [https://crypto-mma.github.io/superguard/](https://crypto-mma.github.io/superguard/)

- **Zero wallet connect**: pure client-side calculator, no wallet libraries, no RPC calls, no external CDNs.
- **Live Fable 5.2 barrier math**: computes Health Factor, drop buffer, 5-day and 20-day liquidation risk, and exact capital requirements for Repay Debt vs Add Collateral.
- **Dark PNG result cards**: export `16:9` (`2400x1350`) or `4:5` (`2160x2700`) share cards locally with bundled Pretendard and JetBrains Mono fonts.
- **URL sync + EN/KO**: all inputs sync to query parameters and switch between English and Korean in one click.

> One-click ERC-8021 defense is planned. Today this is a calculator only.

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

## Development

```bash
npm install
npm test
npm run dev
npm run build
```

## License

MIT. See [LICENSE](./LICENSE).
