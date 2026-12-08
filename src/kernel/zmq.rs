use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use jupyter_protocol::{
    ConnectionInfo, ExecuteRequest, ExecutionState, JupyterMessage, JupyterMessageContent,
    StreamContent, Transport,
};
use jupyter_zmq_client::{
    create_client_iopub_connection, create_client_shell_connection_with_identity, list_kernelspecs,
    peek_ports, peer_identity_for_session,
};
use tokio::process::Child;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::{KernelCommand, KernelEvent, KernelStatus};
use crate::notebook::{CellOutput, convert_media};

struct RunningKernel {
    _child: Child,
    _conn_file: PathBuf,
    shell_tx: mpsc::UnboundedSender<(String, String)>,
}

pub(crate) async fn kernel_actor(
    mut cmd_rx: mpsc::UnboundedReceiver<KernelCommand>,
    evt_tx: mpsc::UnboundedSender<KernelEvent>,
) {
    let mut running: Option<RunningKernel> = None;

    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            KernelCommand::Start => {
                if running.is_some() {
                    continue;
                }
                let _ = evt_tx.send(KernelEvent::Status {
                    status: KernelStatus::Starting,
                    kernel_name: None,
                });
                match start_python_kernel(evt_tx.clone()).await {
                    Ok((rk, name)) => {
                        running = Some(rk);
                        let _ = evt_tx.send(KernelEvent::Status {
                            status: KernelStatus::Idle,
                            kernel_name: Some(name),
                        });
                    }
                    Err(err) => {
                        let _ = evt_tx.send(KernelEvent::Status {
                            status: KernelStatus::Error(err.to_string()),
                            kernel_name: None,
                        });
                    }
                }
            }
            KernelCommand::Execute { cell_id, code } => {
                if running.is_none() {
                    let _ = evt_tx.send(KernelEvent::Status {
                        status: KernelStatus::Starting,
                        kernel_name: None,
                    });
                    match start_python_kernel(evt_tx.clone()).await {
                        Ok((rk, name)) => {
                            running = Some(rk);
                            let _ = evt_tx.send(KernelEvent::Status {
                                status: KernelStatus::Idle,
                                kernel_name: Some(name),
                            });
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            let _ = evt_tx.send(KernelEvent::Status {
                                status: KernelStatus::Error(msg.clone()),
                                kernel_name: None,
                            });
                            let _ = evt_tx.send(KernelEvent::Output {
                                cell_id: cell_id.clone(),
                                output: CellOutput::Error {
                                    ename: "KernelError".into(),
                                    evalue: msg,
                                    traceback: vec![
                                        "Install a Python Jupyter kernel with:".into(),
                                        "  pip install ipykernel".into(),
                                        "  python -m ipykernel install --user".into(),
                                    ],
                                },
                            });
                            let _ = evt_tx.send(KernelEvent::ExecutionDone { cell_id });
                            continue;
                        }
                    }
                }

                if let Some(ref rk) = running {
                    let _ = rk.shell_tx.send((cell_id, code));
                }
            }
            KernelCommand::Shutdown => {
                if let Some(mut rk) = running.take() {
                    let _ = rk._child.kill().await;
                    let _ = std::fs::remove_file(&rk._conn_file);
                }
                let _ = evt_tx.send(KernelEvent::Status {
                    status: KernelStatus::Disconnected,
                    kernel_name: None,
                });
            }
        }
    }
}

async fn start_python_kernel(
    evt_tx: mpsc::UnboundedSender<KernelEvent>,
) -> Result<(RunningKernel, String)> {
    let specs = list_kernelspecs().await;
    let spec = specs
        .iter()
        .find(|s| s.kernelspec.language.eq_ignore_ascii_case("python"))
        .or_else(|| specs.first())
        .cloned()
        .context("No Jupyter kernelspec found. Run: pip install ipykernel && python -m ipykernel install --user")?;

    let display_name = spec.kernelspec.display_name.clone();
    let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let ports = peek_ports(ip, 5)
        .await
        .context("Failed to allocate local ZMQ ports")?;

    let session_id = Uuid::new_v4().to_string();
    let conn_info = ConnectionInfo {
        ip: ip.to_string(),
        transport: Transport::TCP,
        shell_port: ports[0],
        iopub_port: ports[1],
        stdin_port: ports[2],
        control_port: ports[3],
        hb_port: ports[4],
        key: Uuid::new_v4().to_string(),
        signature_scheme: "hmac-sha256".to_string(),
        kernel_name: Some(spec.kernel_name.clone()),
    };

    let conn_file = std::env::temp_dir().join(format!("mellus-kernel-{}.json", Uuid::new_v4()));
    let conn_json = serde_json::to_string_pretty(&conn_info)?;
    std::fs::write(&conn_file, conn_json)?;

    let mut command = spec.command(&conn_file, None, None)?;
    command
        .env("MPLBACKEND", "module://matplotlib_inline.backend_inline")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let child = command
        .spawn()
        .with_context(|| format!("Failed to spawn kernel '{}'", display_name))?;

    let identity =
        peer_identity_for_session(&session_id).context("Failed to create ZMQ peer identity")?;
    let mut shell = create_client_shell_connection_with_identity(&conn_info, &session_id, identity)
        .await
        .context("Failed to connect shell ZMQ socket")?;
    let mut iopub = create_client_iopub_connection(&conn_info, "", &session_id)
        .await
        .context("Failed to connect iopub ZMQ socket")?;

    // Track which msg_id belongs to which cell_id
    let cell_map: Arc<tokio::sync::Mutex<HashMap<String, String>>> =
        Arc::new(tokio::sync::Mutex::new(HashMap::new()));

    // Spawn iopub listener
    let iopub_evt = evt_tx.clone();
    let iopub_map = cell_map.clone();
    tokio::spawn(async move {
        while let Ok(msg) = iopub.read().await {
            let parent_id = msg
                .parent_header
                .as_ref()
                .map(|h| h.msg_id.clone())
                .unwrap_or_default();
            let cell_id = iopub_map.lock().await.get(&parent_id).cloned();

            match msg.content {
                JupyterMessageContent::Status(status) => {
                    let st = match status.execution_state {
                        ExecutionState::Busy => KernelStatus::Busy,
                        ExecutionState::Dead | ExecutionState::Terminating => {
                            KernelStatus::Disconnected
                        }
                        _ => KernelStatus::Idle,
                    };
                    let _ = iopub_evt.send(KernelEvent::Status {
                        status: st.clone(),
                        kernel_name: None,
                    });
                    if st == KernelStatus::Idle
                        && let Some(cid) = cell_id
                    {
                        let _ = iopub_evt.send(KernelEvent::ExecutionDone { cell_id: cid });
                    }
                }
                JupyterMessageContent::StreamContent(StreamContent { name, text }) => {
                    if let Some(cid) = cell_id {
                        let _ = iopub_evt.send(KernelEvent::Output {
                            cell_id: cid,
                            output: CellOutput::Stream {
                                is_stderr: matches!(name, jupyter_protocol::Stdio::Stderr),
                                text,
                            },
                        });
                    }
                }
                JupyterMessageContent::ExecuteResult(res) => {
                    if let Some(cid) = cell_id {
                        let _ = iopub_evt.send(KernelEvent::ExecutionCount {
                            cell_id: cid.clone(),
                            count: res.execution_count.value() as i32,
                        });
                        for out in convert_media(&res.data.content) {
                            let _ = iopub_evt.send(KernelEvent::Output {
                                cell_id: cid.clone(),
                                output: out,
                            });
                        }
                    }
                }
                JupyterMessageContent::DisplayData(dd) => {
                    if let Some(cid) = cell_id {
                        for out in convert_media(&dd.data.content) {
                            let _ = iopub_evt.send(KernelEvent::Output {
                                cell_id: cid.clone(),
                                output: out,
                            });
                        }
                    }
                }
                JupyterMessageContent::ErrorOutput(err) => {
                    if let Some(cid) = cell_id {
                        let _ = iopub_evt.send(KernelEvent::Output {
                            cell_id: cid,
                            output: CellOutput::Error {
                                ename: err.ename,
                                evalue: err.evalue,
                                traceback: err.traceback,
                            },
                        });
                    }
                }
                JupyterMessageContent::ExecuteInput(inp) => {
                    if let Some(cid) = cell_id {
                        let _ = iopub_evt.send(KernelEvent::ExecutionCount {
                            cell_id: cid,
                            count: inp.execution_count.value() as i32,
                        });
                    }
                }
                _ => {}
            }
        }
    });

    // Spawn shell sender
    let (shell_tx, mut shell_rx) = mpsc::unbounded_channel::<(String, String)>();
    let shell_map = cell_map.clone();
    tokio::spawn(async move {
        while let Some((cell_id, code)) = shell_rx.recv().await {
            let req = ExecuteRequest::new(code);
            let msg: JupyterMessage = req.into();
            let msg_id = msg.header.msg_id.clone();
            shell_map.lock().await.insert(msg_id, cell_id);
            if shell.send(msg).await.is_ok() {
                let _ = shell.read().await;
            }
        }
    });

    Ok((
        RunningKernel {
            _child: child,
            _conn_file: conn_file,
            shell_tx,
        },
        display_name,
    ))
}
