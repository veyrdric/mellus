mod zmq;

use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::sync::mpsc;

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
    Start,
    Execute { cell_id: String, code: String },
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

    pub fn start(&self) {
        let _ = self.cmd_tx.send(KernelCommand::Start);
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
