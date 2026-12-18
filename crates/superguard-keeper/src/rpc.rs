use alloy::primitives::{Address, Bytes, FixedBytes, U256};
use alloy::providers::{Provider, ProviderBuilder};
use alloy::rpc::types::TransactionRequest;
use alloy::sol;
use alloy::sol_types::SolCall;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::{
    ChainId, BASE_MORPHO_BLUE, INK_TYDRO_POOL, INK_TYDRO_POOL_ADDRESSES_PROVIDER,
    INK_TYDRO_PROTOCOL_DATA_PROVIDER,
};

// Strictly read-only Solidity view interfaces for Ink Tydro and Base Morpho Blue.
sol! {
    interface IPoolAddressesProviderView {
        function getPool() external view returns (address);
    }

    interface ITydroPoolView {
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
    pub base_chain_id: u64,
    pub base_morpho_blue: Address,
    pub base_morpho_blue_code_bytes: usize,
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

    /// Fetch latest block number and block timestamp (read-only).
    pub async fn get_latest_block_number(&self) -> Result<u64, RpcError> {
        let provider = ProviderBuilder::new().connect_http(self.parse_url()?);
        provider
            .get_block_number()
            .await
            .map_err(|e| RpcError::Transport(e.to_string()))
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

/// Perform a read-only live verification of canonical Ink Tydro and Base Morpho Blue addresses.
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

    let base_chain_id = base.verify_chain_id(ChainId::Base).await?;
    let base_morpho_code = base.get_code_len(BASE_MORPHO_BLUE).await?;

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
        base_chain_id,
        base_morpho_blue: BASE_MORPHO_BLUE,
        base_morpho_blue_code_bytes: base_morpho_code,
    })
}

fn u256_to_f64_scaled(value: U256, scale: f64) -> f64 {
    let as_f64 = value.to_string().parse::<f64>().unwrap_or(f64::INFINITY);
    as_f64 / scale
}
