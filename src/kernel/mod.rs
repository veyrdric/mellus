pub mod envs;
pub mod packages;
mod zmq;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::sync::mpsc;

pub use envs::{EnvKind, PythonEnv, mellus_envs_root_dir, resolve_new_venv_target};
pub use packages::{
    ALL_TEMPLATES, CatalogPackage, InstalledPackage, parse_package_specs, suggest_packages,
};

use crate::notebook::CellOutput;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelStatus {
    Disconnected,
    Starting,
    Idle,
    Busy,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum KernelEvent {
    Status {
        status: KernelStatus,
        kernel_name: Option<String>,
    },
    EnvsUpdated {
        envs: Vec<PythonEnv>,
        active_id: Option<String>,
        has_uv: bool,
    },
    PackagesUpdated {
        python_path: PathBuf,
        packages: Vec<InstalledPackage>,
    },
    SetupStatus(Option<String>),
    Output {
        cell_id: String,
        output: CellOutput,
    },
    ExecutionCount {
        cell_id: String,
        count: i32,
    },
    ExecutionDone {
        cell_id: String,
    },
}

pub(crate) enum KernelCommand {
    Start {
        base_dir: PathBuf,
    },
    RefreshEnvs {
        base_dir: PathBuf,
    },
    SelectEnv {
        env: PythonEnv,
    },
    CreateVenv {
        name: String,
        parent_dir: PathBuf,
        base_dir: PathBuf,
        packages: Vec<String>,
        extra_index_url: Option<String>,
    },
    ListPackages {
        python_path: PathBuf,
    },
    InstallPackages {
        python_path: PathBuf,
        packages: Vec<String>,
    },
    UninstallPackage {
        python_path: PathBuf,
        package: String,
    },
    DeleteVenv {
        env: PythonEnv,
        base_dir: PathBuf,
    },
    InstallIpykernel {
        env: PythonEnv,
        base_dir: PathBuf,
    },
    Execute {
        cell_id: String,
        code: String,
    },
    Interrupt,
    Restart,
    Shutdown,
}

#[derive(Clone)]
pub struct KernelHandle {
    cmd_tx: mpsc::UnboundedSender<KernelCommand>,
    _runtime: Arc<tokio::runtime::Runtime>,
}

impl KernelHandle {
    pub fn spawn() -> Result<(Self, mpsc::UnboundedReceiver<KernelEvent>)> {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .context("Failed to start Tokio runtime")?,
        );
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (evt_tx, evt_rx) = mpsc::unbounded_channel();

        let rt = runtime.clone();
        rt.spawn(async move {
            zmq::kernel_actor(cmd_rx, evt_tx).await;
        });

        Ok((
            Self {
                cmd_tx,
                _runtime: runtime,
            },
            evt_rx,
        ))
    }

    pub fn start(&self, base_dir: PathBuf) {
        let _ = self.cmd_tx.send(KernelCommand::Start { base_dir });
    }

    pub fn refresh_envs(&self, base_dir: PathBuf) {
        let _ = self.cmd_tx.send(KernelCommand::RefreshEnvs { base_dir });
    }

    pub fn select_env(&self, env: PythonEnv) {
        let _ = self.cmd_tx.send(KernelCommand::SelectEnv { env });
    }

    pub fn create_venv(
        &self,
        name: String,
        parent_dir: PathBuf,
        base_dir: PathBuf,
        packages: Vec<String>,
        extra_index_url: Option<String>,
    ) {
        let _ = self.cmd_tx.send(KernelCommand::CreateVenv {
            name,
            parent_dir,
            base_dir,
            packages,
            extra_index_url,
        });
    }

    pub fn list_packages(&self, python_path: PathBuf) {
        let _ = self
            .cmd_tx
            .send(KernelCommand::ListPackages { python_path });
    }

    pub fn install_packages(&self, python_path: PathBuf, packages: Vec<String>) {
        let _ = self.cmd_tx.send(KernelCommand::InstallPackages {
            python_path,
            packages,
        });
    }

    pub fn uninstall_package(&self, python_path: PathBuf, package: String) {
        let _ = self.cmd_tx.send(KernelCommand::UninstallPackage {
            python_path,
            package,
        });
    }

    pub fn delete_venv(&self, env: PythonEnv, base_dir: PathBuf) {
        let _ = self
            .cmd_tx
            .send(KernelCommand::DeleteVenv { env, base_dir });
    }

    pub fn install_ipykernel(&self, env: PythonEnv, base_dir: PathBuf) {
        let _ = self
            .cmd_tx
            .send(KernelCommand::InstallIpykernel { env, base_dir });
    }

    pub fn execute(&self, cell_id: String, code: String) {
        let _ = self.cmd_tx.send(KernelCommand::Execute { cell_id, code });
    }

    pub fn interrupt(&self) {
        let _ = self.cmd_tx.send(KernelCommand::Interrupt);
    }

    pub fn restart(&self) {
        let _ = self.cmd_tx.send(KernelCommand::Restart);
    }

    pub fn shutdown(&self) {
        let _ = self.cmd_tx.send(KernelCommand::Shutdown);
    }
}
