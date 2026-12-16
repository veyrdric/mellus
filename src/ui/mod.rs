mod cell;
mod file_actions;
mod kernel_panel;
mod output;
mod packages_section;
mod settings;
mod toolbar;

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::input::{EditorState, InputState};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::kernel::{
    ALL_TEMPLATES, InstalledPackage, KernelEvent, KernelHandle, KernelStatus, PythonEnv,
};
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
    pub(super) envs: Vec<PythonEnv>,
    pub(super) active_env_id: Option<String>,
    pub(super) has_uv: bool,
    pub(super) env_setup_status: Option<String>,
    pub(super) new_env_name: Entity<InputState>,
    pub(super) selected_template: usize,
    pub(super) new_pkg_input: Entity<InputState>,
    pub(super) installed_packages: Vec<InstalledPackage>,
    pub(super) custom_env_parent: Option<PathBuf>,
    pub(super) status_message: Option<String>,
    pub(super) themes: Vec<NamedTheme>,
    pub(super) active_theme: usize,
    pub(super) settings_open: bool,
    pub(super) kernel_panel_open: bool,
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

        let base_dir = notebook
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        kernel.start(base_dir);

        let new_env_name =
            cx.new(|cx| InputState::new(window, cx).placeholder("e.g. data-science"));
        let new_pkg_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("e.g. seaborn, requests"));

        Self {
            notebook,
            cells,
            selected_cell: Some(0),
            kernel,
            kernel_status: KernelStatus::Disconnected,
            kernel_name: None,
            envs: Vec::new(),
            active_env_id: None,
            has_uv: false,
            env_setup_status: None,
            new_env_name,
            selected_template: 1, // Default to Data Science template
            new_pkg_input,
            installed_packages: Vec::new(),
            custom_env_parent: None,
            status_message: None,
            themes: all_themes(),
            active_theme: 0,
            settings_open: false,
            kernel_panel_open: false,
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

    pub(super) fn build_cell_state(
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
                        if let Some(msg) = self.status_message.as_deref()
                            && (matches!(msg, "Interrupting kernel…" | "Restarting kernel…")
                                || msg.starts_with("Switching to ")
                                || msg.starts_with("No kernel"))
                        {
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
            KernelEvent::EnvsUpdated {
                envs,
                active_id,
                has_uv,
            } => {
                self.envs = envs;
                self.active_env_id = active_id;
                self.has_uv = has_uv;
            }
            KernelEvent::PackagesUpdated {
                python_path,
                packages,
            } => {
                if self.active_python_path().as_ref() == Some(&python_path) {
                    self.installed_packages = packages;
                }
            }
            KernelEvent::SetupStatus(msg) => {
                self.env_setup_status = msg;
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

    pub(super) fn notebook_base_dir(&self) -> PathBuf {
        self.notebook
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }

    pub(super) fn refresh_envs(&mut self, cx: &mut Context<Self>) {
        self.kernel.refresh_envs(self.notebook_base_dir());
        cx.notify();
    }

    pub(super) fn select_env(&mut self, env: PythonEnv, cx: &mut Context<Self>) {
        for cell in &mut self.cells {
            cell.running = false;
            cell.execution_count = None;
        }
        self.active_env_id = Some(env.id.clone());
        self.installed_packages.clear();
        self.status_message = Some(format!("Switching to {}…", env.name));
        self.kernel.select_env(env);
        cx.notify();
    }

    pub(super) fn create_env_from_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_env_name.read(cx).value().to_string();
        let parent_dir = self.env_target_parent_dir();
        let base_dir = self.notebook_base_dir();
        let packages = ALL_TEMPLATES
            .get(self.selected_template)
            .unwrap_or(&ALL_TEMPLATES[0])
            .packages
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        self.kernel
            .create_venv(name, parent_dir, base_dir, packages);
        self.new_env_name.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        cx.notify();
    }

    pub(super) fn delete_env(&mut self, env: PythonEnv, cx: &mut Context<Self>) {
        self.kernel.delete_venv(env, self.notebook_base_dir());
        cx.notify();
    }

    pub(super) fn install_ipykernel_in_env(&mut self, env: PythonEnv, cx: &mut Context<Self>) {
        self.kernel.install_ipykernel(env, self.notebook_base_dir());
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
        let side_panel = if self.kernel_panel_open {
            Some(self.render_kernel_panel(cx).into_any_element())
        } else if self.settings_open {
            Some(self.render_settings_panel(cx).into_any_element())
        } else {
            None
        };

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
                    .when_some(side_panel, |el, panel| el.child(panel)),
            )
    }
}

impl Drop for MellusApp {
    fn drop(&mut self) {
        self.kernel.shutdown();
    }
}
