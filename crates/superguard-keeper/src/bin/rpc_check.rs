use superguard_keeper::{
    verify_live_canonical_addresses, BASE_DEFAULT_RPC_URL, INK_DEFAULT_RPC_URL,
};

/// Read-only on-chain contract verification CLI for Ink Tydro and Base Morpho Blue.
/// Uses strictly read-only JSON-RPC calls (no signers, no keys, no transactions).
#[tokio::main]
async fn main() {
    let ink_rpc = std::env::var("INK_RPC_URL").unwrap_or_else(|_| INK_DEFAULT_RPC_URL.to_string());
    let base_rpc =
        std::env::var("BASE_RPC_URL").unwrap_or_else(|_| BASE_DEFAULT_RPC_URL.to_string());

    match verify_live_canonical_addresses(&ink_rpc, &base_rpc).await {
        Ok(report) => {
            let json = serde_json::to_string_pretty(&report)
                .expect("failed to serialize on-chain address report");
            println!("{json}");
        }
        Err(err) => {
            eprintln!("read-only RPC check failed: {err}");
            std::process::exit(1);
        }
    }
}
