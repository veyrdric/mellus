mod cell;
mod output;
mod settings;
mod toolbar;

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::input::EditorState;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::kernel::{KernelEvent, KernelHandle, KernelStatus};
use crate::notebook::{CellKind, CellOutput, CellRecord, NotebookDoc};
use crate::theme::{NamedTheme, Palette, all_themes, apply_palette, default_palette};

pub struct CellViewState {
    pub id: String,
    pub kind: CellKind,
    pub editor: Entity<EditorState>,
    pub execution_count: Option<i32>,
    pub running: bool,
    pub outputs: Vec<CellOutput>,
}

pub struct MellusApp {
    pub(super) notebook: NotebookDoc,
    pub(super) cells: Vec<CellViewState>,
    pub(super) selected_cell: Option<usize>,
    pub(super) kernel: KernelHandle,
    pub(super) kernel_status: KernelStatus,
    pub(super) kernel_name: Option<String>,
    pub(super) status_message: Option<String>,
    pub(super) themes: Vec<NamedTheme>,
    pub(super) active_theme: usize,
    pub(super) settings_open: bool,
}

impl MellusApp {
    pub fn new(
        notebook: NotebookDoc,
        kernel: KernelHandle,
        mut evt_rx: mpsc::UnboundedReceiver<KernelEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let cells = notebook
            .cells
            .iter()
            .map(|rec| Self::build_cell_state(rec, window, cx))
            .collect();

        // Drain async kernel events onto the GPUI entity.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let mut batch = Vec::new();
                while let Ok(evt) = evt_rx.try_recv() {
                    batch.push(evt);
                }
                if !batch.is_empty() {
                    let ok = this.update(cx, |app, cx| {
                        for evt in batch {
                            app.handle_kernel_event(evt);
                        }
                        cx.notify();
                    });
                    if ok.is_err() {
                        break;
                    }
                }
            }
        })
        .detach();

        kernel.start();

        Self {
            notebook,
            cells,
            selected_cell: Some(0),
            kernel,
            kernel_status: KernelStatus::Disconnected,
            kernel_name: None,
            status_message: None,
            themes: all_themes(),
            active_theme: 0,
            settings_open: false,
        }
    }

    pub(super) fn palette(&self) -> Palette {
        self.themes
            .get(self.active_theme)
            .map(|t| t.palette)
            .unwrap_or_else(default_palette)
    }

    pub(super) fn select_theme(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(theme) = self.themes.get(idx) {
            self.active_theme = idx;
            apply_palette(theme.palette, cx);
            cx.notify();
        }
    }

    pub(super) fn reload_themes(&mut self, cx: &mut Context<Self>) {
        let current_name = self
            .themes
            .get(self.active_theme)
            .map(|t| t.name.clone())
            .unwrap_or_default();
        self.themes = all_themes();
        self.active_theme = self
            .themes
            .iter()
            .position(|t| t.name == current_name)
            .unwrap_or(0);
        apply_palette(self.palette(), cx);
        cx.notify();
    }

    fn build_cell_state(
        rec: &CellRecord,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CellViewState {
        let lang = match rec.kind {
            CellKind::Code => "python",
            CellKind::Markdown => "markdown",
        };
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(lang)
                .default_value(rec.source.clone())
        });
        CellViewState {
            id: rec.id.clone(),
            kind: rec.kind,
            editor,
            execution_count: rec.execution_count,
            running: false,
            outputs: rec.outputs.clone(),
        }
    }

    fn handle_kernel_event(&mut self, evt: KernelEvent) {
        match evt {
            KernelEvent::Status {
                status,
                kernel_name,
            } => {
                match &status {
                    KernelStatus::Idle => {
                        if matches!(
                            self.status_message.as_deref(),
                            Some("Interrupting kernel…" | "Restarting kernel…")
                        ) {
                            self.status_message = None;
                        }
                    }
                    KernelStatus::Error(_) => {
                        self.status_message =
                            Some("No kernel running — install ipykernel".to_string());
                    }
                    KernelStatus::Disconnected => {
                        if matches!(
                            self.status_message.as_deref(),
                            Some("Interrupting kernel…" | "Restarting kernel…")
                        ) {
                            self.status_message = Some("No kernel running".to_string());
                        }
                    }
                    KernelStatus::Starting | KernelStatus::Busy => {}
                }
                self.kernel_status = status;
                if let Some(name) = kernel_name {
                    self.kernel_name = Some(name);
                }
            }
            KernelEvent::Output { cell_id, output } => {
                if let Some(cell) = self.cells.iter_mut().find(|c| c.id == cell_id) {
                    cell.outputs.push(output);
                }
            }
            KernelEvent::ExecutionCount { cell_id, count } => {
                if let Some(cell) = self.cells.iter_mut().find(|c| c.id == cell_id) {
                    cell.execution_count = Some(count);
                }
            }
            KernelEvent::ExecutionDone { cell_id } => {
                if let Some(cell) = self.cells.iter_mut().find(|c| c.id == cell_id) {
                    cell.running = false;
                }
            }
        }
    }

    pub(super) fn add_cell(&mut self, kind: CellKind, window: &mut Window, cx: &mut Context<Self>) {
        let rec = CellRecord {
            id: Uuid::new_v4().to_string(),
            kind,
            source: String::new(),
            execution_count: None,
            outputs: Vec::new(),
        };
        let cell = Self::build_cell_state(&rec, window, cx);
        let insert_at = self
            .selected_cell
            .map(|i| (i + 1).min(self.cells.len()))
            .unwrap_or(self.cells.len());
        self.cells.insert(insert_at, cell);
        self.selected_cell = Some(insert_at);
        cx.notify();
    }

    pub(super) fn delete_cell(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.cells.len() && self.cells.len() > 1 {
            self.cells.remove(idx);
            self.selected_cell = Some(idx.min(self.cells.len() - 1));
            cx.notify();
        }
    }

    pub(super) fn move_cell(&mut self, idx: usize, delta: isize, cx: &mut Context<Self>) {
        let target = idx as isize + delta;
        if target >= 0 && (target as usize) < self.cells.len() {
            self.cells.swap(idx, target as usize);
            self.selected_cell = Some(target as usize);
            cx.notify();
        }
    }

    pub(super) fn run_cell(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(cell) = self.cells.get_mut(idx) else {
            return;
        };
        if cell.kind != CellKind::Code {
            return;
        }
        let code = cell.editor.read(cx).value().to_string();
        cell.outputs.clear();
        cell.running = true;
        let id = cell.id.clone();
        self.kernel.execute(id, code);
        cx.notify();
    }

    pub(super) fn run_all(&mut self, cx: &mut Context<Self>) {
        for idx in 0..self.cells.len() {
            if self.cells[idx].kind == CellKind::Code {
                self.run_cell(idx, cx);
            }
        }
    }

    pub(super) fn interrupt_kernel(&mut self, cx: &mut Context<Self>) {
        if self.kernel_status != KernelStatus::Busy {
            return;
        }
        self.status_message = Some("Interrupting kernel…".to_string());
        self.kernel.interrupt();
        cx.notify();
    }

    pub(super) fn restart_kernel(&mut self, cx: &mut Context<Self>) {
        for cell in &mut self.cells {
            cell.running = false;
            cell.execution_count = None;
        }
        self.status_message = Some("Restarting kernel…".to_string());
        self.kernel.restart();
        cx.notify();
    }

    pub(super) fn restart_and_run_all(&mut self, cx: &mut Context<Self>) {
        for cell in &mut self.cells {
            cell.running = false;
            cell.execution_count = None;
        }
        self.status_message = Some("Restarting kernel…".to_string());
        self.kernel.restart();
        self.run_all(cx);
    }

    pub(super) fn save_notebook(&mut self, cx: &mut Context<Self>) {
        self.notebook.cells = self
            .cells
            .iter()
            .map(|c| CellRecord {
                id: c.id.clone(),
                kind: c.kind,
                source: c.editor.read(cx).value().to_string(),
                execution_count: c.execution_count,
                outputs: c.outputs.clone(),
            })
            .collect();

        let target = self
            .notebook
            .path
            .clone()
            .unwrap_or_else(|| PathBuf::from("untitled.ipynb"));

        match self.notebook.save(&target) {
            Ok(()) => {
                self.notebook.path = Some(target.clone());
                self.status_message = Some(format!("Saved {}", target.display()));
            }
            Err(err) => {
                self.status_message = Some(format!("Save error: {err}"));
            }
        }
        cx.notify();
    }
}

impl Render for MellusApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let toolbar = self.render_toolbar(cx);
        let cell_views: Vec<_> = self
            .cells
            .iter()
            .enumerate()
            .map(|(idx, cell)| self.render_cell(idx, cell, cx).into_any_element())
            .collect();
        let settings = self
            .settings_open
            .then(|| self.render_settings_panel(cx).into_any_element());

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.text)
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .min_h(px(0.))
                    .flex()
                    .flex_row()
                    .child(
                        div()
                            .id("notebook-scroll")
                            .flex_1()
                            .h_full()
                            .overflow_y_scroll()
                            .px(px(24.))
                            .py(px(20.))
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(920.))
                                    .mx_auto()
                                    .flex()
                                    .flex_col()
                                    .gap(px(14.))
                                    .children(cell_views),
                            ),
                    )
                    .when_some(settings, |el, panel| el.child(panel)),
            )
    }
}

impl Drop for MellusApp {
    fn drop(&mut self) {
        self.kernel.shutdown();
    }
}
