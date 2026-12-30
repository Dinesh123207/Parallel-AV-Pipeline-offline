#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod commands;

use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::env;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::protocol::Message;

type Clients = Arc<Mutex<HashMap<String, mpsc::UnboundedSender<Message>>>>;

#[tokio::main]
async fn main() {
    // Shared client map for local IPC broadcasting
    let clients: Clients = Arc::new(Mutex::new(HashMap::new()));

    // Bind WebSocket server to loopback by default (override via WS_BIND_ADDR)
    tokio::spawn({
        let clients = clients.clone();
        async move {
            let addr = env::var("WS_BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8008".to_string());
            let listener = match TcpListener::bind(&addr).await {
                Ok(l) => l,
                Err(err) => {
                    eprintln!("Failed to bind WebSocket server on {}: {}", addr, err);
                    return;
                }
            };
            println!("WebSocket server listening on {}", addr);

            while let Ok((stream, _)) = listener.accept().await {
                let clients = clients.clone();
                tokio::spawn(async move {
                    let ws_stream = match accept_async(stream).await {
                        Ok(ws) => ws,
                        Err(err) => {
                            eprintln!("WebSocket handshake error: {}", err);
                            return;
                        }
                    };
                    println!("New WebSocket connection established!");

                    let (mut write, mut read) = ws_stream.split();

                    let (tx, mut rx) = mpsc::unbounded_channel();
                    let client_id = uuid::Uuid::new_v4().to_string();
                    if let Ok(mut guard) = clients.lock() {
                        guard.insert(client_id.clone(), tx);
                    }

                    tokio::spawn(async move {
                        while let Some(msg) = rx.recv().await {
                            if write.send(msg).await.is_err() {
                                break;
                            }
                        }
                    });

                    while let Some(Ok(msg)) = read.next().await {
                        if msg.is_text() {
                            if let Ok(text) = msg.to_text() {
                                if let Ok(guard) = clients.lock() {
                                    for (id, client_tx) in guard.iter() {
                                        if id != &client_id {
                                            let _ = client_tx.send(Message::text(text.to_string()));
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if let Ok(mut guard) = clients.lock() {
                        guard.remove(&client_id);
                    }
                    println!("Client {} disconnected", client_id);
                });
            }
        }
    });

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::button::scan,
            commands::button::execute_commands,
            commands::folder_path::open_folder_dialog,
            commands::folder_path::get_absolute_path,
            commands::folder_path::remove_folder_path,
            commands::logs::generate_logs,
            commands::full_scan::scan_all_drives,
            commands::network::list_folders,
            commands::network::add_network_device,
            commands::network::remove_network_device,
            commands::network::select_network_folder,
            commands::network::remove_folder,
            commands::network::scan_network_pc,
            commands::update::update_antivirus,
            commands::update::has_internet,
            commands::pipeline_cmd::compute_file_sha256,
            commands::pipeline_cmd::list_static_rules,
            commands::pipeline_cmd::inspect_file_offline,
            commands::pipeline_cmd::evaluate_scan_consensus,
            commands::pipeline_cmd::quarantine_list,
            commands::pipeline_cmd::quarantine_file,
            commands::pipeline_cmd::quarantine_restore,
            commands::pipeline_cmd::quarantine_purge,
            commands::pipeline_cmd::audit_list,
            commands::pipeline_cmd::audit_append,
            commands::pipeline_cmd::audit_verify,
            commands::pipeline_cmd::export_sarif_report,
            commands::pipeline_cmd::get_default_guardrails,
            commands::pipeline_cmd::evaluate_guardrails,
            commands::pipeline_cmd::verify_offline_bundle,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
