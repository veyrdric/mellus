use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, bail};
use jupyter_protocol::{
    ConnectionInfo, ExecuteRequest, ExecutionState, InterruptRequest, JupyterMessage,
    JupyterMessageContent, StreamContent, Transport,
};
use jupyter_zmq_client::{
    create_client_control_connection, create_client_iopub_connection,
    create_client_shell_connection_with_identity, list_kernelspecs, peek_ports,
    peer_identity_for_session,
};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use uuid::Uuid;

use super::envs::{self, PythonEnv};
use super::packages;
use super::{KernelCommand, KernelEvent, KernelStatus};
use crate::notebook::{CellOutput, convert_media};

struct RunningKernel {
    child: Child,
    conn_file: PathBuf,
    shell_tx: mpsc::UnboundedSender<(u64, String, String)>,
    control_tx: mpsc::UnboundedSender<()>,
    interrupt_mode: String,
    generation: Arc<AtomicU64>,
    iopub_task: JoinHandle<()>,
    shell_task: JoinHandle<()>,
    control_task: JoinHandle<()>,
}

async fn stop_kernel(mut rk: RunningKernel) {
    rk.iopub_task.abort();
    rk.shell_task.abort();
    rk.control_task.abort();
    let _ = rk.child.kill().await;
    let _ = rk.child.wait().await;
    let _ = std::fs::remove_file(&rk.conn_file);
}

async fn interrupt_kernel(rk: &RunningKernel) {
    // Cancel any cells queued behind the currently executing one.
    rk.generation.fetch_add(1, Ordering::SeqCst);

    if rk.interrupt_mode.eq_ignore_ascii_case("message") {
        let _ = rk.control_tx.send(());
        return;
    }

    #[cfg(unix)]
    if let Some(pid) = rk.child.id() {
        let _ = Command::new("kill")
            .args(["-INT", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .await;
        return;
    }

    // Fallback (e.g. non-Unix or PID already gone): send interrupt_request on control socket.
    let _ = rk.control_tx.send(());
}

async fn refresh_packages_for_env(env: &PythonEnv, evt_tx: &mpsc::UnboundedSender<KernelEvent>) {
    let Some(ref py) = env.python_path else {
        return;
    };
    if let Ok(pkgs) = packages::list_packages(py).await {
        let _ = evt_tx.send(KernelEvent::PackagesUpdated {
            python_path: py.clone(),
            packages: pkgs,
        });
    }
}

async fn launch_and_report(
    env: &PythonEnv,
    evt_tx: &mpsc::UnboundedSender<KernelEvent>,
) -> Option<RunningKernel> {
    let _ = evt_tx.send(KernelEvent::Status {
        status: KernelStatus::Starting,
        kernel_name: Some(env.name.clone()),
    });
    match start_kernel_for_env(env, evt_tx.clone()).await {
        Ok((rk, name)) => {
            let _ = evt_tx.send(KernelEvent::Status {
                status: KernelStatus::Idle,
                kernel_name: Some(name),
            });
            Some(rk)
        }
        Err(err) => {
            let _ = evt_tx.send(KernelEvent::Status {
                status: KernelStatus::Error(err.to_string()),
                kernel_name: None,
            });
            None
        }
    }
}

pub(crate) async fn kernel_actor(
    mut cmd_rx: mpsc::UnboundedReceiver<KernelCommand>,
    evt_tx: mpsc::UnboundedSender<KernelEvent>,
) {
    let mut running: Option<RunningKernel> = None;
    let mut selected_env: Option<PythonEnv> = None;
    let mut last_base_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut custom_env_dirs: Vec<PathBuf> = Vec::new();

    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            KernelCommand::Start { base_dir } => {
                last_base_dir = base_dir.clone();
                if running.is_some() {
                    continue;
                }
                let discovered = envs::discover_envs(&base_dir, &custom_env_dirs).await;
                let uv = envs::has_uv().await;
                let best = envs::pick_best_env(&discovered);
                selected_env = best.clone();

                let _ = evt_tx.send(KernelEvent::EnvsUpdated {
                    envs: discovered,
                    active_id: selected_env.as_ref().map(|e| e.id.clone()),
                    has_uv: uv,
                });

                if let Some(ref env) = selected_env {
                    running = launch_and_report(env, &evt_tx).await;
                    refresh_packages_for_env(env, &evt_tx).await;
                } else {
                    let _ = evt_tx.send(KernelEvent::Status {
                        status: KernelStatus::Error(
                            "No Python environment with ipykernel found".to_string(),
                        ),
                        kernel_name: None,
                    });
                }
            }
            KernelCommand::RefreshEnvs { base_dir } => {
                last_base_dir = base_dir.clone();
                let discovered = envs::discover_envs(&base_dir, &custom_env_dirs).await;
                let uv = envs::has_uv().await;
                let _ = evt_tx.send(KernelEvent::EnvsUpdated {
                    envs: discovered,
                    active_id: selected_env.as_ref().map(|e| e.id.clone()),
                    has_uv: uv,
                });
            }
            KernelCommand::SelectEnv { env } => {
                if let Some(rk) = running.take() {
                    stop_kernel(rk).await;
                }
                selected_env = Some(env.clone());
                let discovered = envs::discover_envs(&last_base_dir, &custom_env_dirs).await;
                let uv = envs::has_uv().await;
                let _ = evt_tx.send(KernelEvent::EnvsUpdated {
                    envs: discovered,
                    active_id: Some(env.id.clone()),
                    has_uv: uv,
                });

                if env.has_ipykernel {
                    running = launch_and_report(&env, &evt_tx).await;
                    refresh_packages_for_env(&env, &evt_tx).await;
                } else {
                    let _ = evt_tx.send(KernelEvent::Status {
                        status: KernelStatus::Error(format!(
                            "{} does not have ipykernel installed",
                            env.name
                        )),
                        kernel_name: Some(env.name),
                    });
                }
            }
            KernelCommand::CreateVenv {
                name,
                parent_dir,
                base_dir,
                packages: template_pkgs,
                extra_index_url,
            } => {
                last_base_dir = base_dir.clone();
                let uv = envs::has_uv().await;
                let tool = if uv { "uv" } else { "python3 -m venv" };
                let _ = evt_tx.send(KernelEvent::SetupStatus(Some(format!(
                    "Creating env & installing {} package(s) with {tool}…",
                    template_pkgs.len().max(1)
                ))));

                match envs::create_named_venv(
                    &name,
                    &parent_dir,
                    &template_pkgs,
                    extra_index_url.as_deref(),
                )
                .await
                {
                    Ok(new_env) => {
                        if let Some(ref dir) = new_env.venv_dir
                            && !custom_env_dirs.contains(dir)
                        {
                            custom_env_dirs.push(dir.clone());
                        }
                        if let Some(rk) = running.take() {
                            stop_kernel(rk).await;
                        }
                        selected_env = Some(new_env.clone());
                        let discovered = envs::discover_envs(&base_dir, &custom_env_dirs).await;
                        let _ = evt_tx.send(KernelEvent::EnvsUpdated {
                            envs: discovered,
                            active_id: Some(new_env.id.clone()),
                            has_uv: uv,
                        });
                        let _ = evt_tx.send(KernelEvent::SetupStatus(None));
                        running = launch_and_report(&new_env, &evt_tx).await;
                        refresh_packages_for_env(&new_env, &evt_tx).await;
                    }
                    Err(err) => {
                        let _ = evt_tx.send(KernelEvent::SetupStatus(Some(format!(
                            "Env setup failed: {err}"
                        ))));
                    }
                }
            }
            KernelCommand::ListPackages { python_path } => {
                if let Ok(pkgs) = packages::list_packages(&python_path).await {
                    let _ = evt_tx.send(KernelEvent::PackagesUpdated {
                        python_path,
                        packages: pkgs,
                    });
                }
            }
            KernelCommand::InstallPackages {
                python_path,
                packages: to_install,
            } => {
                if to_install.is_empty() {
                    continue;
                }
                let _ = evt_tx.send(KernelEvent::SetupStatus(Some(format!(
                    "Installing {}…",
                    to_install.join(", ")
                ))));
                match packages::install_packages(&python_path, &to_install).await {
                    Ok(()) => {
                        if let Ok(pkgs) = packages::list_packages(&python_path).await {
                            let _ = evt_tx.send(KernelEvent::PackagesUpdated {
                                python_path,
                                packages: pkgs,
                            });
                        }
                        let _ = evt_tx.send(KernelEvent::SetupStatus(None));
                    }
                    Err(err) => {
                        let _ = evt_tx.send(KernelEvent::SetupStatus(Some(err.to_string())));
                    }
                }
            }
            KernelCommand::UninstallPackage {
                python_path,
                package,
            } => {
                let _ = evt_tx.send(KernelEvent::SetupStatus(Some(format!(
                    "Removing {package}…"
                ))));
                match packages::uninstall_package(&python_path, &package).await {
                    Ok(()) => {
                        if let Ok(pkgs) = packages::list_packages(&python_path).await {
                            let _ = evt_tx.send(KernelEvent::PackagesUpdated {
                                python_path,
                                packages: pkgs,
                            });
                        }
                        let _ = evt_tx.send(KernelEvent::SetupStatus(None));
                    }
                    Err(err) => {
                        let _ = evt_tx.send(KernelEvent::SetupStatus(Some(err.to_string())));
                    }
                }
            }
            KernelCommand::DeleteVenv { env, base_dir } => {
                last_base_dir = base_dir.clone();
                let _ = evt_tx.send(KernelEvent::SetupStatus(Some(format!(
                    "Deleting {}…",
                    env.name
                ))));
                let was_active = selected_env
                    .as_ref()
                    .is_some_and(|active| active.id == env.id);
                if was_active {
                    if let Some(rk) = running.take() {
                        stop_kernel(rk).await;
                    }
                    selected_env = None;
                }

                match envs::delete_venv(&env).await {
                    Ok(()) => {
                        let discovered = envs::discover_envs(&base_dir, &custom_env_dirs).await;
                        let uv = envs::has_uv().await;
                        let _ = evt_tx.send(KernelEvent::EnvsUpdated {
                            envs: discovered,
                            active_id: selected_env.as_ref().map(|e| e.id.clone()),
                            has_uv: uv,
                        });
                        if was_active {
                            let _ = evt_tx.send(KernelEvent::Status {
                                status: KernelStatus::Disconnected,
                                kernel_name: None,
                            });
                        }
                        let _ = evt_tx.send(KernelEvent::SetupStatus(None));
                    }
                    Err(err) => {
                        let _ = evt_tx.send(KernelEvent::SetupStatus(Some(format!(
                            "Delete failed: {err}"
                        ))));
                    }
                }
            }
            KernelCommand::InstallIpykernel { mut env, base_dir } => {
                last_base_dir = base_dir.clone();
                let uv = envs::has_uv().await;
                let _ = evt_tx.send(KernelEvent::SetupStatus(Some(format!(
                    "Installing ipykernel in {}…",
                    env.name
                ))));

                match envs::install_ipykernel(&env).await {
                    Ok(()) => {
                        env.has_ipykernel = true;
                        if let Some(rk) = running.take() {
                            stop_kernel(rk).await;
                        }
                        selected_env = Some(env.clone());
                        let discovered = envs::discover_envs(&base_dir, &custom_env_dirs).await;
                        let _ = evt_tx.send(KernelEvent::EnvsUpdated {
                            envs: discovered,
                            active_id: Some(env.id.clone()),
                            has_uv: uv,
                        });
                        let _ = evt_tx.send(KernelEvent::SetupStatus(None));
                        running = launch_and_report(&env, &evt_tx).await;
                    }
                    Err(err) => {
                        let _ = evt_tx.send(KernelEvent::SetupStatus(Some(format!(
                            "Install failed: {err}"
                        ))));
                    }
                }
            }
            KernelCommand::Execute { cell_id, code } => {
                if running.is_none() {
                    if selected_env.is_none() {
                        let discovered =
                            envs::discover_envs(&last_base_dir, &custom_env_dirs).await;
                        let uv = envs::has_uv().await;
                        selected_env = envs::pick_best_env(&discovered);
                        let _ = evt_tx.send(KernelEvent::EnvsUpdated {
                            envs: discovered,
                            active_id: selected_env.as_ref().map(|e| e.id.clone()),
                            has_uv: uv,
                        });
                    }

                    if let Some(ref env) = selected_env
                        && env.has_ipykernel
                    {
                        running = launch_and_report(env, &evt_tx).await;
                    }

                    if running.is_none() {
                        let msg = "No Python environment with ipykernel is ready.".to_string();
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
                                    "Click the kernel status pill in the top-right toolbar to:".into(),
                                    "  • Create a Python environment automatically (1 click), or".into(),
                                    "  • Select an existing .venv / conda / system Python and install ipykernel.".into(),
                                ],
                            },
                        });
                        let _ = evt_tx.send(KernelEvent::ExecutionDone { cell_id });
                        continue;
                    }
                }

                if let Some(ref rk) = running {
                    let run_gen = rk.generation.load(Ordering::SeqCst);
                    let _ = rk.shell_tx.send((run_gen, cell_id, code));
                }
            }
            KernelCommand::Interrupt => {
                if let Some(ref rk) = running {
                    interrupt_kernel(rk).await;
                }
            }
            KernelCommand::Restart => {
                if let Some(rk) = running.take() {
                    stop_kernel(rk).await;
                }
                if selected_env.is_none() {
                    let discovered = envs::discover_envs(&last_base_dir, &custom_env_dirs).await;
                    let uv = envs::has_uv().await;
                    selected_env = envs::pick_best_env(&discovered);
                    let _ = evt_tx.send(KernelEvent::EnvsUpdated {
                        envs: discovered,
                        active_id: selected_env.as_ref().map(|e| e.id.clone()),
                        has_uv: uv,
                    });
                }

                if let Some(ref env) = selected_env
                    && env.has_ipykernel
                {
                    running = launch_and_report(env, &evt_tx).await;
                } else {
                    let _ = evt_tx.send(KernelEvent::Status {
                        status: KernelStatus::Error(
                            "No Python environment with ipykernel found".to_string(),
                        ),
                        kernel_name: None,
                    });
                }
            }
            KernelCommand::Shutdown => {
                if let Some(rk) = running.take() {
                    stop_kernel(rk).await;
                }
                let _ = evt_tx.send(KernelEvent::Status {
                    status: KernelStatus::Disconnected,
                    kernel_name: None,
                });
            }
        }
    }
}

async fn start_kernel_for_env(
    env: &PythonEnv,
    evt_tx: mpsc::UnboundedSender<KernelEvent>,
) -> Result<(RunningKernel, String)> {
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
        kernel_name: env.kernelspec_name.clone(),
    };

    let conn_file = std::env::temp_dir().join(format!("mellus-kernel-{}.json", Uuid::new_v4()));
    let conn_json = serde_json::to_string_pretty(&conn_info)?;
    std::fs::write(&conn_file, conn_json)?;

    let (mut command, display_name, interrupt_mode) = if let Some(ref python_path) = env.python_path
    {
        let mut cmd = Command::new(python_path);
        cmd.args([
            "-m",
            "ipykernel_launcher",
            "-f",
            &conn_file.to_string_lossy(),
        ]);
        (cmd, env.name.clone(), "signal".to_string())
    } else if let Some(ref spec_name) = env.kernelspec_name {
        let specs = list_kernelspecs().await;
        let spec = specs
            .into_iter()
            .find(|s| s.kernel_name == *spec_name)
            .with_context(|| format!("Kernelspec '{spec_name}' is no longer available"))?;
        let display = spec.kernelspec.display_name.clone();
        let mode = spec
            .kernelspec
            .interrupt_mode
            .clone()
            .unwrap_or_else(|| "signal".to_string());
        let cmd = spec.command(&conn_file, None, None)?;
        (cmd, display, mode)
    } else {
        bail!(
            "Environment '{}' has neither a python path nor a kernelspec",
            env.name
        );
    };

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
    let mut control = create_client_control_connection(&conn_info, &session_id)
        .await
        .context("Failed to connect control ZMQ socket")?;

    // Track which msg_id belongs to which cell_id
    let cell_map: Arc<tokio::sync::Mutex<HashMap<String, String>>> =
        Arc::new(tokio::sync::Mutex::new(HashMap::new()));
    let generation = Arc::new(AtomicU64::new(0));

    // Spawn iopub listener
    let iopub_evt = evt_tx.clone();
    let iopub_map = cell_map.clone();
    let iopub_task = tokio::spawn(async move {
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
    let (shell_tx, mut shell_rx) = mpsc::unbounded_channel::<(u64, String, String)>();
    let shell_map = cell_map.clone();
    let shell_gen = generation.clone();
    let shell_evt = evt_tx.clone();
    let shell_task = tokio::spawn(async move {
        while let Some((run_gen, cell_id, code)) = shell_rx.recv().await {
            if run_gen < shell_gen.load(Ordering::SeqCst) {
                let _ = shell_evt.send(KernelEvent::ExecutionDone { cell_id });
                continue;
            }
            let req = ExecuteRequest::new(code);
            let msg: JupyterMessage = req.into();
            let msg_id = msg.header.msg_id.clone();
            shell_map.lock().await.insert(msg_id, cell_id);
            if shell.send(msg).await.is_ok() {
                let _ = shell.read().await;
            }
        }
    });

    // Spawn control sender (for message-based interrupts)
    let (control_tx, mut control_rx) = mpsc::unbounded_channel::<()>();
    let control_task = tokio::spawn(async move {
        while control_rx.recv().await.is_some() {
            let msg: JupyterMessage = InterruptRequest {}.into();
            if control.send(msg).await.is_ok() {
                let _ = control.read().await;
            }
        }
    });

    Ok((
        RunningKernel {
            child,
            conn_file,
            shell_tx,
            control_tx,
            interrupt_mode,
            generation,
            iopub_task,
            shell_task,
            control_task,
        },
        display_name,
    ))
}
