#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

use tokio::signal::unix::{signal, SignalKind};
use tokio::sync::Mutex;

use superguard_keeper::telegram_alert::TelegramAlertEngine;
use superguard_keeper::telegram_runner::{
    current_unix_ts, handle_incoming_message, load_bot_token_from_env, load_state, log_event,
    parse_cli_options, poll_due_positions_once, resolve_state_path, run_self_check,
    run_until_stopped, save_state_atomic, LiveRpcPositionReader, ReqwestTelegramClient, StopReason,
    TELEGRAM_LONG_POLL_TIMEOUT_SEC,
};
use superguard_keeper::{BASE_DEFAULT_RPC_URL, INK_DEFAULT_RPC_URL};

/// Strictly read-only live Telegram HF Alert Bot for SuperGuard Stage 2.
///
/// - Holds zero private keys, zero signers, and zero transaction broadcast methods.
/// - `--self-check`: offline/tokenless read-only Ink Tydro + Base Morpho Blue check (zero Telegram calls).
/// - Live mode: requires `TELEGRAM_BOT_TOKEN` in process environment, runs `getUpdates` long polling
///   (`timeout=25s`) and a background adaptive on-chain monitoring loop (`tokio::spawn`).
///   `--state-file <path>` overrides `SUPERGUARD_STATE_PATH`.
/// - Exits with an error if the monitoring loop stops, so a service manager can restart it.
#[tokio::main]
async fn main() {
    let options = match parse_cli_options(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(err) => {
            log_event(&format!("event=startup_error detail={err}"));
            std::process::exit(2);
        }
    };
    let ink_rpc = std::env::var("INK_RPC_URL").unwrap_or_else(|_| INK_DEFAULT_RPC_URL.to_string());
    let base_rpc =
        std::env::var("BASE_RPC_URL").unwrap_or_else(|_| BASE_DEFAULT_RPC_URL.to_string());

    if options.self_check {
        match run_self_check(&ink_rpc, &base_rpc).await {
            Ok(report) => {
                let json = serde_json::to_string_pretty(&report)
                    .expect("failed to serialize self-check report");
                println!("{json}");
                return;
            }
            Err(err) => {
                eprintln!("tg_alert_bot --self-check FAILED: {err}");
                std::process::exit(1);
            }
        }
    }

    let token = match load_bot_token_from_env() {
        Ok(tok) => tok,
        Err(err) => {
            log_event(&format!("event=startup_error detail={err}"));
            std::process::exit(1);
        }
    };

    let mut sigterm = match signal(SignalKind::terminate()) {
        Ok(stream) => stream,
        Err(err) => {
            log_event(&format!("event=startup_error detail=SIGTERM handler: {err}"));
            std::process::exit(1);
        }
    };

    let state_path = options.state_file.unwrap_or_else(resolve_state_path);
    let initial_state = match load_state(&state_path) {
        Ok(st) => st,
        Err(err) => {
            log_event(&format!("event=startup_error detail=failed to load state: {err}"));
            std::process::exit(1);
        }
    };

    let telegram = match ReqwestTelegramClient::new(token) {
        Ok(client) => Arc::new(client),
        Err(err) => {
            log_event(&format!("event=startup_error detail=HTTP client: {err}"));
            std::process::exit(1);
        }
    };

    let reader = Arc::new(LiveRpcPositionReader::new(ink_rpc, base_rpc));
    let state_lock = Arc::new(Mutex::new(initial_state));

    {
        let st = state_lock.lock().await;
        log_event(&st.format_privacy_kpi_log("startup", None, "mode=live-read-only"));
    }

    // Background adaptive on-chain monitoring loop (Safe 300s, Watch 60s, Urgent/Critical 15s).
    let monitor_state = Arc::clone(&state_lock);
    let monitor_path = state_path.clone();
    let monitor_reader = Arc::clone(&reader);
    let monitor_telegram = Arc::clone(&telegram);
    let monitor = tokio::spawn(async move {
        let engine = TelegramAlertEngine::default();
        let mut ticker = tokio::time::interval(Duration::from_secs(5));
        loop {
            ticker.tick().await;
            let now_ts = current_unix_ts();
            let logs = poll_due_positions_once(
                &monitor_state,
                &monitor_path,
                &engine,
                monitor_reader.as_ref(),
                monitor_telegram.as_ref(),
                now_ts,
            )
            .await;
            for line in logs {
                log_event(&line);
            }
        }
    });

    // Foreground Telegram getUpdates long-polling loop (timeout=25s).
    let updates = async {
        loop {
            let next_offset = {
                let st = state_lock.lock().await;
                st.last_update_id.map(|id| id.saturating_add(1))
            };

            match telegram
                .get_updates(next_offset, TELEGRAM_LONG_POLL_TIMEOUT_SEC)
                .await
            {
                Ok(updates) => {
                    for update in updates {
                        let update_id = update.update_id;
                        if let Some(msg) = update.message {
                            let now_ts = current_unix_ts();
                            match handle_incoming_message(
                                &msg,
                                &state_lock,
                                &state_path,
                                reader.as_ref(),
                                telegram.as_ref(),
                                now_ts,
                            )
                            .await
                            {
                                Ok(outcome) => {
                                    log_event(&outcome.privacy_log.unwrap_or_else(|| {
                                        format!(
                                            "event=message_handled replied={}",
                                            outcome.reply_sent.is_some()
                                        )
                                    }));
                                }
                                Err(err) => {
                                    log_event(&format!("event=command_error detail={err}"));
                                }
                            }
                        }

                        let mut st = state_lock.lock().await;
                        if st.last_update_id.is_none_or(|prev| update_id > prev) {
                            st.last_update_id = Some(update_id);
                            if let Err(err) = save_state_atomic(&state_path, &st) {
                                log_event(&format!("event=state_save_error detail={err}"));
                            }
                        }
                    }
                }
                Err(err) => {
                    log_event(&format!("event=get_updates_error detail={err}"));
                    tokio::time::sleep(Duration::from_secs(3)).await;
                }
            }
        }
    };

    let shutdown = async {
        sigterm.recv().await;
    };

    let reason = run_until_stopped(monitor, updates, shutdown).await;
    match reason {
        StopReason::ShutdownSignal => log_event("event=shutdown signal=SIGTERM"),
        StopReason::MonitorStopped { panicked } => {
            log_event(&format!("event=monitor_stopped panicked={panicked}"));
        }
        StopReason::UpdatesStopped => log_event("event=updates_stopped"),
    }
    std::process::exit(reason.exit_code());
}
