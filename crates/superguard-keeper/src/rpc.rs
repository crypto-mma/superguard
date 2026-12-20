use alloy::primitives::{Address, Bytes, FixedBytes, U256};
use alloy::providers::{Provider, ProviderBuilder};
use alloy::rpc::types::{BlockNumberOrTag, TransactionRequest};
use alloy::sol;
use alloy::sol_types::SolCall;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::{
    ChainId, BASE_CBBTC, BASE_MORPHO_ADAPTIVE_IRM, BASE_MORPHO_BLUE,
    BASE_MORPHO_ORACLE_CBBTC_USDC, BASE_MORPHO_ORACLE_CBBTC_WETH, BASE_MORPHO_ORACLE_WETH_USDC,
    BASE_USDC, BASE_WETH, INK_KBTC, INK_TYDRO_POOL, INK_TYDRO_POOL_ADDRESSES_PROVIDER,
    INK_TYDRO_PROTOCOL_DATA_PROVIDER, INK_USDC, INK_WEETH, INK_WETH,
};
use crate::erc8021::MorphoMarketParams;

// Strictly read-only Solidity view interfaces for Ink Tydro and Base Morpho Blue.
sol! {
    interface IPoolAddressesProviderView {
        function getPool() external view returns (address);
        function getPriceOracle() external view returns (address);
    }

    interface IAaveOracleView {
        function getAssetPrice(address asset) external view returns (uint256);
    }

    interface IMorphoOracleView {
        function price() external view returns (uint256);
    }

    interface ITydroPoolView {
        function getReservesList() external view returns (address[]);

        function getUserAccountData(address user) external view returns (
            uint256 totalCollateralBase,
            uint256 totalDebtBase,
            uint256 availableBorrowsBase,
            uint256 currentLiquidationThreshold,
            uint256 ltv,
            uint256 healthFactor
        );
    }

    interface IMorphoBlueView {
        function position(bytes32 id, address user) external view returns (
            uint256 supplyShares,
            uint128 borrowShares,
            uint128 collateral
        );

        function market(bytes32 id) external view returns (
            uint128 totalSupplyAssets,
            uint128 totalSupplyShares,
            uint128 totalBorrowAssets,
            uint128 totalBorrowShares,
            uint128 lastUpdate,
            uint128 fee
        );
    }
}

/// Errors returned by read-only RPC operations.
#[derive(Debug, Error)]
pub enum RpcError {
    #[error("invalid RPC URL '{url}': {reason}")]
    InvalidUrl { url: String, reason: String },
    #[error("RPC transport error: {0}")]
    Transport(String),
    #[error("ABI decode error: {0}")]
    AbiDecode(String),
    #[error("chain ID mismatch: expected {expected}, got {actual}")]
    ChainIdMismatch { expected: u64, actual: u64 },
}

/// Decoded Ink Tydro (Aave V3) user account data from `getUserAccountData`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TydroAccountSnapshot {
    pub user: Address,
    /// Collateral value in USD (Aave V3 base currency = 8 decimals).
    pub total_collateral_usd: f64,
    /// Debt value in USD (Aave V3 base currency = 8 decimals).
    pub total_debt_usd: f64,
    /// Current liquidation threshold as a fraction (e.g. 0.87 for 8700 bps).
    pub liquidation_threshold: f64,
    /// Max LTV as a fraction (e.g. 0.85 for 8500 bps).
    pub max_ltv: f64,
    /// On-chain health factor scaled from 1e18 (infinity if debt is zero).
    pub health_factor: f64,
}

/// Decoded Base Morpho Blue user position snapshot from `position(id, user)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MorphoPositionSnapshot {
    pub market_id: FixedBytes<32>,
    pub user: Address,
    pub supply_shares: U256,
    pub borrow_shares: u128,
    pub collateral: u128,
}

/// Decoded Base Morpho Blue market totals snapshot from `market(id)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MorphoMarketSnapshot {
    pub market_id: FixedBytes<32>,
    pub total_supply_assets: u128,
    pub total_supply_shares: u128,
    pub total_borrow_assets: u128,
    pub total_borrow_shares: u128,
    pub last_update: u128,
    pub fee: u128,
}

/// Verification result for a required Ink Tydro Main Pool reserve token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TydroReserveCheck {
    pub symbol: String,
    pub address: Address,
    pub registered: bool,
}

/// Verification result for a Base Morpho Blue market via `market(id)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MorphoMarketCheck {
    pub market: String,
    pub market_id: FixedBytes<32>,
    pub oracle: Address,
    pub total_supply_assets: u128,
    pub total_borrow_assets: u128,
    pub last_update: u128,
    pub active: bool,
}

/// Static Base Morpho Blue market parameters needed for read-only position & HF calculation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphoMarketSpec {
    pub slug: &'static str,
    pub loan_token: Address,
    pub collateral_token: Address,
    pub oracle: Address,
    pub irm: Address,
    pub lltv_wad: u128,
    pub lltv_fraction: f64,
    pub loan_decimals: i32,
    pub collateral_decimals: i32,
    pub loan_is_usd: bool,
}

impl MorphoMarketSpec {
    pub fn market_id(&self) -> FixedBytes<32> {
        MorphoMarketParams {
            loan_token: self.loan_token,
            collateral_token: self.collateral_token,
            oracle: self.oracle,
            irm: self.irm,
            lltv: U256::from(self.lltv_wad),
        }
        .market_id()
    }
}

pub const BASE_MORPHO_MARKET_SPECS: [MorphoMarketSpec; 3] = [
    MorphoMarketSpec {
        slug: "morpho-cbbtc-usdc",
        loan_token: BASE_USDC,
        collateral_token: BASE_CBBTC,
        oracle: BASE_MORPHO_ORACLE_CBBTC_USDC,
        irm: BASE_MORPHO_ADAPTIVE_IRM,
        lltv_wad: 860_000_000_000_000_000,
        lltv_fraction: 0.86,
        loan_decimals: 6,
        collateral_decimals: 8,
        loan_is_usd: true,
    },
    MorphoMarketSpec {
        slug: "morpho-weth-usdc",
        loan_token: BASE_USDC,
        collateral_token: BASE_WETH,
        oracle: BASE_MORPHO_ORACLE_WETH_USDC,
        irm: BASE_MORPHO_ADAPTIVE_IRM,
        lltv_wad: 860_000_000_000_000_000,
        lltv_fraction: 0.86,
        loan_decimals: 6,
        collateral_decimals: 18,
        loan_is_usd: true,
    },
    MorphoMarketSpec {
        slug: "morpho-cbbtc-weth",
        loan_token: BASE_WETH,
        collateral_token: BASE_CBBTC,
        oracle: BASE_MORPHO_ORACLE_CBBTC_WETH,
        irm: BASE_MORPHO_ADAPTIVE_IRM,
        lltv_wad: 915_000_000_000_000_000,
        lltv_fraction: 0.915,
        loan_decimals: 18,
        collateral_decimals: 8,
        loan_is_usd: false,
    },
];

pub fn find_morpho_market_spec(slug: &str) -> Option<&'static MorphoMarketSpec> {
    let lower = slug.trim().to_ascii_lowercase();
    BASE_MORPHO_MARKET_SPECS.iter().find(|s| s.slug == lower)
}

/// Normalized read-only on-chain position snapshot across Ink Tydro and Base Morpho Blue.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OnChainPositionRead {
    pub has_active_debt: bool,
    pub health_factor: f64,
    pub collateral_usd: f64,
    pub debt_usd: f64,
    pub oracle_price: f64,
    pub block_number: u64,
    pub block_timestamp: u64,
}

/// Pure Morpho Blue position + market + oracle metric computation (zero network).
///
/// Uses Morpho Blue's `SharesMathLib` virtual offsets (`VIRTUAL_SHARES = 1e6`, `VIRTUAL_ASSETS = 1`)
/// and oracle `price()` scaling (`10^(36 + loanDecimals - collateralDecimals)`).
pub fn compute_morpho_position_read(
    position: &MorphoPositionSnapshot,
    market: &MorphoMarketSnapshot,
    oracle_price_raw: U256,
    loan_usd_price: f64,
    spec: &MorphoMarketSpec,
    block_number: u64,
    block_timestamp: u64,
) -> OnChainPositionRead {
    let oracle_scale_exp = 36 + spec.loan_decimals - spec.collateral_decimals;
    let oracle_price_in_loan = u256_to_f64_scaled(oracle_price_raw, 10_f64.powi(oracle_scale_exp));
    let safe_loan_usd = if loan_usd_price.is_finite() && loan_usd_price > 0.0 {
        loan_usd_price
    } else {
        1.0
    };
    let oracle_price_usd = oracle_price_in_loan * safe_loan_usd;

    let borrow_assets_raw = if position.borrow_shares == 0 {
        U256::ZERO
    } else {
        let num = U256::from(position.borrow_shares)
            .saturating_mul(U256::from(market.total_borrow_assets) + U256::from(1u64));
        let denom = U256::from(market.total_borrow_shares) + U256::from(1_000_000u64);
        (num + denom - U256::from(1u64)) / denom
    };

    let loan_scale = 10_f64.powi(spec.loan_decimals);
    let coll_scale = 10_f64.powi(spec.collateral_decimals);
    let debt_in_loan = u256_to_f64_scaled(borrow_assets_raw, loan_scale);
    let collateral_tokens = (position.collateral as f64) / coll_scale;
    let collateral_in_loan = collateral_tokens * oracle_price_in_loan;

    let collateral_usd = collateral_in_loan * safe_loan_usd;
    let debt_usd = debt_in_loan * safe_loan_usd;
    let has_active_debt = position.borrow_shares > 0 && debt_in_loan > 0.0;
    let health_factor = if !has_active_debt {
        f64::INFINITY
    } else {
        (collateral_in_loan * spec.lltv_fraction) / debt_in_loan
    };

    OnChainPositionRead {
        has_active_debt,
        health_factor,
        collateral_usd,
        debt_usd,
        oracle_price: oracle_price_usd,
        block_number,
        block_timestamp,
    }
}

/// Convert an Ink Tydro `TydroAccountSnapshot` + oracle price + block header into `OnChainPositionRead`.
pub fn compute_tydro_position_read(
    account: &TydroAccountSnapshot,
    oracle_price_usd: f64,
    block_number: u64,
    block_timestamp: u64,
) -> OnChainPositionRead {
    let has_active_debt =
        account.total_debt_usd.is_finite() && account.total_debt_usd > 0.0 && account.health_factor.is_finite();
    OnChainPositionRead {
        has_active_debt,
        health_factor: if has_active_debt {
            account.health_factor
        } else {
            f64::INFINITY
        },
        collateral_usd: account.total_collateral_usd,
        debt_usd: account.total_debt_usd,
        oracle_price: oracle_price_usd,
        block_number,
        block_timestamp,
    }
}

/// On-chain verification report for Ink Tydro and Base Morpho Blue addresses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnChainAddressReport {
    pub ink_chain_id: u64,
    pub ink_pool_addresses_provider: Address,
    pub ink_pool_addresses_provider_code_bytes: usize,
    pub ink_resolved_tydro_pool: Address,
    pub ink_expected_tydro_pool: Address,
    pub ink_tydro_pool_matches_expected: bool,
    pub ink_tydro_pool_code_bytes: usize,
    pub ink_protocol_data_provider: Address,
    pub ink_protocol_data_provider_code_bytes: usize,
    pub ink_tydro_reserves_count: usize,
    pub ink_tydro_required_reserves: Vec<TydroReserveCheck>,
    pub ink_tydro_all_required_reserves_registered: bool,
    pub base_chain_id: u64,
    pub base_morpho_blue: Address,
    pub base_morpho_blue_code_bytes: usize,
    pub base_morpho_markets: Vec<MorphoMarketCheck>,
    pub base_morpho_all_markets_active: bool,
}

/// Strictly read-only HTTP JSON-RPC client built on `alloy`.
///
/// Holds no private keys, no signers, and exposes no transaction broadcasting methods.
#[derive(Debug, Clone)]
pub struct ReadOnlyRpcClient {
    rpc_url: String,
}

impl ReadOnlyRpcClient {
    pub fn new(rpc_url: impl Into<String>) -> Self {
        Self {
            rpc_url: rpc_url.into(),
        }
    }

    pub fn for_chain(chain: ChainId) -> Self {
        Self::new(chain.default_rpc_url())
    }

    pub fn rpc_url(&self) -> &str {
        &self.rpc_url
    }

    fn parse_url(&self) -> Result<alloy::transports::http::reqwest::Url, RpcError> {
        self.rpc_url
            .parse::<alloy::transports::http::reqwest::Url>()
            .map_err(|e| RpcError::InvalidUrl {
                url: self.rpc_url.clone(),
                reason: e.to_string(),
            })
    }

    /// Fetch chain ID and verify it matches `expected`.
    pub async fn verify_chain_id(&self, expected: ChainId) -> Result<u64, RpcError> {
        let provider = ProviderBuilder::new().connect_http(self.parse_url()?);
        let actual = provider
            .get_chain_id()
            .await
            .map_err(|e| RpcError::Transport(e.to_string()))?;
        if actual != expected.as_u64() {
            return Err(RpcError::ChainIdMismatch {
                expected: expected.as_u64(),
                actual,
            });
        }
        Ok(actual)
    }

    /// Fetch latest block number (read-only).
    pub async fn get_latest_block_number(&self) -> Result<u64, RpcError> {
        let provider = ProviderBuilder::new().connect_http(self.parse_url()?);
        provider
            .get_block_number()
            .await
            .map_err(|e| RpcError::Transport(e.to_string()))
    }

    /// Fetch latest block `(block_number, block_timestamp)` via read-only `eth_getBlockByNumber`.
    pub async fn get_latest_block_info(&self) -> Result<(u64, u64), RpcError> {
        let provider = ProviderBuilder::new().connect_http(self.parse_url()?);
        let block = provider
            .get_block_by_number(BlockNumberOrTag::Latest)
            .await
            .map_err(|e| RpcError::Transport(e.to_string()))?
            .ok_or_else(|| RpcError::Transport("latest block not returned by RPC".to_string()))?;
        Ok((block.header.number, block.header.timestamp))
    }

    /// Fetch deployed bytecode length via `eth_getCode`.
    pub async fn get_code_len(&self, address: Address) -> Result<usize, RpcError> {
        let provider = ProviderBuilder::new().connect_http(self.parse_url()?);
        let code = provider
            .get_code_at(address)
            .await
            .map_err(|e| RpcError::Transport(e.to_string()))?;
        Ok(code.len())
    }

    /// Execute a strictly read-only `eth_call` (dry-run simulation, never broadcasts).
    pub async fn dry_run_eth_call(
        &self,
        from: Option<Address>,
        to: Address,
        calldata: Bytes,
    ) -> Result<Bytes, RpcError> {
        let provider = ProviderBuilder::new().connect_http(self.parse_url()?);
        let mut req = TransactionRequest::default().to(to).input(calldata.into());
        if let Some(sender) = from {
            req = req.from(sender);
        }
        provider
            .call(req)
            .await
            .map_err(|e| RpcError::Transport(e.to_string()))
    }

    /// Query Ink Tydro `PoolAddressesProvider.getPool()` via read-only `eth_call`.
    pub async fn resolve_tydro_pool(
        &self,
        addresses_provider: Address,
    ) -> Result<Address, RpcError> {
        let calldata = Bytes::from(IPoolAddressesProviderView::getPoolCall {}.abi_encode());
        let raw = self
            .dry_run_eth_call(None, addresses_provider, calldata)
            .await?;
        let decoded = IPoolAddressesProviderView::getPoolCall::abi_decode_returns(&raw)
            .map_err(|e| RpcError::AbiDecode(e.to_string()))?;
        Ok(decoded)
    }

    /// Query Ink Tydro `PoolAddressesProvider.getPriceOracle()` via read-only `eth_call`.
    pub async fn resolve_tydro_price_oracle(
        &self,
        addresses_provider: Address,
    ) -> Result<Address, RpcError> {
        let calldata = Bytes::from(IPoolAddressesProviderView::getPriceOracleCall {}.abi_encode());
        let raw = self
            .dry_run_eth_call(None, addresses_provider, calldata)
            .await?;
        let decoded = IPoolAddressesProviderView::getPriceOracleCall::abi_decode_returns(&raw)
            .map_err(|e| RpcError::AbiDecode(e.to_string()))?;
        Ok(decoded)
    }

    /// Query Ink Tydro `AaveOracle.getAssetPrice(asset)` (8 decimals USD) via read-only `eth_call`.
    pub async fn fetch_tydro_asset_price_usd(
        &self,
        oracle: Address,
        asset: Address,
    ) -> Result<f64, RpcError> {
        let calldata = Bytes::from(IAaveOracleView::getAssetPriceCall { asset }.abi_encode());
        let raw = self.dry_run_eth_call(None, oracle, calldata).await?;
        let price_raw = IAaveOracleView::getAssetPriceCall::abi_decode_returns(&raw)
            .map_err(|e| RpcError::AbiDecode(e.to_string()))?;
        Ok(u256_to_f64_scaled(price_raw, 1e8))
    }

    /// Query Base Morpho Blue `oracle.price()` via read-only `eth_call`.
    pub async fn fetch_morpho_oracle_price_raw(&self, oracle: Address) -> Result<U256, RpcError> {
        let calldata = Bytes::from(IMorphoOracleView::priceCall {}.abi_encode());
        let raw = self.dry_run_eth_call(None, oracle, calldata).await?;
        let price_raw = IMorphoOracleView::priceCall::abi_decode_returns(&raw)
            .map_err(|e| RpcError::AbiDecode(e.to_string()))?;
        Ok(price_raw)
    }

    /// Perform a full read-only Ink Tydro position read (`getUserAccountData` + oracle + latest block).
    pub async fn fetch_ink_tydro_position_read(
        &self,
        market_slug: &str,
        user: Address,
    ) -> Result<OnChainPositionRead, RpcError> {
        let (block_number, block_timestamp) = self.get_latest_block_info().await?;
        let account = self.fetch_tydro_account(INK_TYDRO_POOL, user).await?;
        let collateral_token = match market_slug.trim().to_ascii_lowercase().as_str() {
            "tydro-weeth-weth" => INK_WEETH,
            _ => INK_KBTC,
        };
        let oracle_addr = self
            .resolve_tydro_price_oracle(INK_TYDRO_POOL_ADDRESSES_PROVIDER)
            .await?;
        let oracle_price = self
            .fetch_tydro_asset_price_usd(oracle_addr, collateral_token)
            .await?;
        Ok(compute_tydro_position_read(
            &account,
            oracle_price,
            block_number,
            block_timestamp,
        ))
    }

    /// Perform a full read-only Base Morpho Blue position read (`position` + `market` + `oracle.price` + block).
    pub async fn fetch_base_morpho_position_read(
        &self,
        market_slug: &str,
        user: Address,
    ) -> Result<OnChainPositionRead, RpcError> {
        let spec = find_morpho_market_spec(market_slug).ok_or_else(|| {
            RpcError::AbiDecode(format!("unsupported Base Morpho market slug: {market_slug}"))
        })?;
        let market_id = spec.market_id();
        let (block_number, block_timestamp) = self.get_latest_block_info().await?;
        let position = self
            .fetch_morpho_position(BASE_MORPHO_BLUE, market_id, user)
            .await?;
        let market = self
            .fetch_morpho_market(BASE_MORPHO_BLUE, market_id)
            .await?;
        let oracle_price_raw = self.fetch_morpho_oracle_price_raw(spec.oracle).await?;
        let loan_usd_price = if spec.loan_is_usd {
            1.0
        } else {
            let weth_usdc_raw = self
                .fetch_morpho_oracle_price_raw(BASE_MORPHO_ORACLE_WETH_USDC)
                .await?;
            // WETH (18 dec) / USDC (6 dec) -> scale = 10^(36 + 6 - 18) = 10^24
            u256_to_f64_scaled(weth_usdc_raw, 1e24)
        };
        Ok(compute_morpho_position_read(
            &position,
            &market,
            oracle_price_raw,
            loan_usd_price,
            spec,
            block_number,
            block_timestamp,
        ))
    }

    /// Query Ink Tydro `Pool.getReservesList()` via read-only `eth_call`.
    pub async fn fetch_tydro_reserves_list(&self, pool: Address) -> Result<Vec<Address>, RpcError> {
        let calldata = Bytes::from(ITydroPoolView::getReservesListCall {}.abi_encode());
        let raw = self.dry_run_eth_call(None, pool, calldata).await?;
        let reserves = ITydroPoolView::getReservesListCall::abi_decode_returns(&raw)
            .map_err(|e| RpcError::AbiDecode(e.to_string()))?;
        Ok(reserves)
    }

    /// Query Ink Tydro `Pool.getUserAccountData(user)` via read-only `eth_call`.
    pub async fn fetch_tydro_account(
        &self,
        pool: Address,
        user: Address,
    ) -> Result<TydroAccountSnapshot, RpcError> {
        let calldata = Bytes::from(ITydroPoolView::getUserAccountDataCall { user }.abi_encode());
        let raw = self.dry_run_eth_call(None, pool, calldata).await?;
        let data = ITydroPoolView::getUserAccountDataCall::abi_decode_returns(&raw)
            .map_err(|e| RpcError::AbiDecode(e.to_string()))?;

        let total_collateral_usd = u256_to_f64_scaled(data.totalCollateralBase, 1e8);
        let total_debt_usd = u256_to_f64_scaled(data.totalDebtBase, 1e8);
        let liquidation_threshold = u256_to_f64_scaled(data.currentLiquidationThreshold, 1e4);
        let max_ltv = u256_to_f64_scaled(data.ltv, 1e4);
        let health_factor = if data.totalDebtBase.is_zero() || data.healthFactor == U256::MAX {
            f64::INFINITY
        } else {
            u256_to_f64_scaled(data.healthFactor, 1e18)
        };

        Ok(TydroAccountSnapshot {
            user,
            total_collateral_usd,
            total_debt_usd,
            liquidation_threshold,
            max_ltv,
            health_factor,
        })
    }

    /// Query Base Morpho Blue `position(id, user)` via read-only `eth_call`.
    pub async fn fetch_morpho_position(
        &self,
        morpho: Address,
        market_id: FixedBytes<32>,
        user: Address,
    ) -> Result<MorphoPositionSnapshot, RpcError> {
        let calldata =
            Bytes::from(IMorphoBlueView::positionCall { id: market_id, user }.abi_encode());
        let raw = self.dry_run_eth_call(None, morpho, calldata).await?;
        let data = IMorphoBlueView::positionCall::abi_decode_returns(&raw)
            .map_err(|e| RpcError::AbiDecode(e.to_string()))?;

        Ok(MorphoPositionSnapshot {
            market_id,
            user,
            supply_shares: data.supplyShares,
            borrow_shares: data.borrowShares,
            collateral: data.collateral,
        })
    }

    /// Query Base Morpho Blue `market(id)` via read-only `eth_call`.
    pub async fn fetch_morpho_market(
        &self,
        morpho: Address,
        market_id: FixedBytes<32>,
    ) -> Result<MorphoMarketSnapshot, RpcError> {
        let calldata = Bytes::from(IMorphoBlueView::marketCall { id: market_id }.abi_encode());
        let raw = self.dry_run_eth_call(None, morpho, calldata).await?;
        let data = IMorphoBlueView::marketCall::abi_decode_returns(&raw)
            .map_err(|e| RpcError::AbiDecode(e.to_string()))?;

        Ok(MorphoMarketSnapshot {
            market_id,
            total_supply_assets: data.totalSupplyAssets,
            total_supply_shares: data.totalSupplyShares,
            total_borrow_assets: data.totalBorrowAssets,
            total_borrow_shares: data.totalBorrowShares,
            last_update: data.lastUpdate,
            fee: data.fee,
        })
    }
}

/// Perform a read-only live verification of canonical Ink Tydro and Base Morpho Blue addresses,
/// Ink Tydro Main Pool reserves (`getReservesList()`), and Base Morpho Blue markets (`market(id)`).
pub async fn verify_live_canonical_addresses(
    ink_rpc_url: &str,
    base_rpc_url: &str,
) -> Result<OnChainAddressReport, RpcError> {
    let ink = ReadOnlyRpcClient::new(ink_rpc_url);
    let base = ReadOnlyRpcClient::new(base_rpc_url);

    let ink_chain_id = ink.verify_chain_id(ChainId::Ink).await?;
    let ink_pap_code = ink.get_code_len(INK_TYDRO_POOL_ADDRESSES_PROVIDER).await?;
    let resolved_pool = ink
        .resolve_tydro_pool(INK_TYDRO_POOL_ADDRESSES_PROVIDER)
        .await?;
    let ink_pool_code = ink.get_code_len(resolved_pool).await?;
    let ink_pdp_code = ink.get_code_len(INK_TYDRO_PROTOCOL_DATA_PROVIDER).await?;
    let reserves = ink.fetch_tydro_reserves_list(resolved_pool).await?;

    let required_tokens = [
        ("kBTC", INK_KBTC),
        ("USDC", INK_USDC),
        ("WETH", INK_WETH),
        ("weETH", INK_WEETH),
    ];
    let ink_tydro_required_reserves: Vec<TydroReserveCheck> = required_tokens
        .into_iter()
        .map(|(symbol, address)| TydroReserveCheck {
            symbol: symbol.to_string(),
            address,
            registered: reserves.contains(&address),
        })
        .collect();
    let ink_tydro_all_required_reserves_registered = ink_tydro_required_reserves
        .iter()
        .all(|item| item.registered);

    let base_chain_id = base.verify_chain_id(ChainId::Base).await?;
    let base_morpho_code = base.get_code_len(BASE_MORPHO_BLUE).await?;

    let morpho_specs = [
        (
            "morpho-cbbtc-usdc",
            MorphoMarketParams {
                loan_token: BASE_USDC,
                collateral_token: BASE_CBBTC,
                oracle: BASE_MORPHO_ORACLE_CBBTC_USDC,
                irm: BASE_MORPHO_ADAPTIVE_IRM,
                lltv: U256::from(860_000_000_000_000_000_u128),
            },
        ),
        (
            "morpho-weth-usdc",
            MorphoMarketParams {
                loan_token: BASE_USDC,
                collateral_token: BASE_WETH,
                oracle: BASE_MORPHO_ORACLE_WETH_USDC,
                irm: BASE_MORPHO_ADAPTIVE_IRM,
                lltv: U256::from(860_000_000_000_000_000_u128),
            },
        ),
        (
            "morpho-cbbtc-weth",
            MorphoMarketParams {
                loan_token: BASE_WETH,
                collateral_token: BASE_CBBTC,
                oracle: BASE_MORPHO_ORACLE_CBBTC_WETH,
                irm: BASE_MORPHO_ADAPTIVE_IRM,
                lltv: U256::from(915_000_000_000_000_000_u128),
            },
        ),
    ];

    let mut base_morpho_markets = Vec::with_capacity(morpho_specs.len());
    for (label, params) in morpho_specs {
        let market_id = params.market_id();
        let snap = base.fetch_morpho_market(BASE_MORPHO_BLUE, market_id).await?;
        base_morpho_markets.push(MorphoMarketCheck {
            market: label.to_string(),
            market_id,
            oracle: params.oracle,
            total_supply_assets: snap.total_supply_assets,
            total_borrow_assets: snap.total_borrow_assets,
            last_update: snap.last_update,
            active: snap.last_update > 0,
        });
    }
    let base_morpho_all_markets_active = base_morpho_markets.iter().all(|m| m.active);

    Ok(OnChainAddressReport {
        ink_chain_id,
        ink_pool_addresses_provider: INK_TYDRO_POOL_ADDRESSES_PROVIDER,
        ink_pool_addresses_provider_code_bytes: ink_pap_code,
        ink_resolved_tydro_pool: resolved_pool,
        ink_expected_tydro_pool: INK_TYDRO_POOL,
        ink_tydro_pool_matches_expected: resolved_pool == INK_TYDRO_POOL,
        ink_tydro_pool_code_bytes: ink_pool_code,
        ink_protocol_data_provider: INK_TYDRO_PROTOCOL_DATA_PROVIDER,
        ink_protocol_data_provider_code_bytes: ink_pdp_code,
        ink_tydro_reserves_count: reserves.len(),
        ink_tydro_required_reserves,
        ink_tydro_all_required_reserves_registered,
        base_chain_id,
        base_morpho_blue: BASE_MORPHO_BLUE,
        base_morpho_blue_code_bytes: base_morpho_code,
        base_morpho_markets,
        base_morpho_all_markets_active,
    })
}

fn u256_to_f64_scaled(value: U256, scale: f64) -> f64 {
    let as_f64 = value.to_string().parse::<f64>().unwrap_or(f64::INFINITY);
    as_f64 / scale
}
