mod cell;
mod file_actions;
mod home;
mod kernel_panel;
mod markdown;
mod outline;
mod output;
mod packages_section;
mod settings;
mod toolbar;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{
    AppContext, Context, Entity, Focusable as _, InteractiveElement, IntoElement, ParentElement,
    Render, ScrollHandle, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::input::{EditorState, InputEvent, InputState};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::kernel::{
    ALL_TEMPLATES, InstalledPackage, KernelEvent, KernelHandle, KernelStatus, PythonEnv,
};
use crate::notebook::{CellKind, CellOutput, CellRecord, NotebookDoc, recent};
use crate::theme::{NamedTheme, Palette, all_themes, apply_palette, default_palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AppScreen {
    Home,
    Notebook,
    Environments,
    Settings,
}

pub struct CellViewState {
    pub id: String,
    pub kind: CellKind,
    pub editor: Entity<EditorState>,
    pub editing: bool,
    pub execution_count: Option<i32>,
    pub running: bool,
    pub started_at: Option<Instant>,
    pub last_duration: Option<Duration>,
    pub outputs: Vec<CellOutput>,
    pub outputs_collapsed: bool,
    pub section_collapsed: bool,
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
    pub(super) env_busy: bool,
    pub(super) busy_tick: u8,
    pub(super) new_env_name: Entity<InputState>,
    pub(super) selected_template: usize,
    pub(super) new_pkg_input: Entity<InputState>,
    pub(super) show_all_packages: bool,
    pub(super) installed_packages: Vec<InstalledPackage>,
    pub(super) custom_env_parent: Option<PathBuf>,
    pub(super) status_message: Option<String>,
    pub(super) themes: Vec<NamedTheme>,
    pub(super) active_theme: usize,
    pub(super) screen: AppScreen,
    pub(super) previous_screen: AppScreen,
    pub(super) has_opened_notebook: bool,
    pub(super) notebook_scroll: ScrollHandle,
    pub(super) recent_notebooks: Vec<PathBuf>,
    _subscriptions: Vec<Subscription>,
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

        // Drain async kernel events onto the GPUI entity and tick busy loader animation.
        cx.spawn(async move |this, cx| {
            let mut sub_tick: u8 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                sub_tick = sub_tick.wrapping_add(1);
                let mut batch = Vec::new();
                while let Ok(evt) = evt_rx.try_recv() {
                    batch.push(evt);
                }
                let tick_anim = sub_tick.is_multiple_of(6);
                if !batch.is_empty() || tick_anim {
                    let ok = this.update(cx, |app, cx| {
                        let mut changed = !batch.is_empty();
                        for evt in batch {
                            app.handle_kernel_event(evt);
                        }
                        if tick_anim && app.env_busy {
                            app.busy_tick = app.busy_tick.wrapping_add(1);
                            changed = true;
                        }
                        if changed {
                            cx.notify();
                        }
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
            cx.new(|cx| InputState::new(window, cx).placeholder("Install package (e.g. seaborn)"));
        let pkg_sub = cx.subscribe_in(
            &new_pkg_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.install_packages_from_input(window, cx);
                }
            },
        );

        let opened_from_cli = notebook.path.is_some();
        let recent_notebooks = if let Some(ref p) = notebook.path {
            recent::record_recent(p)
        } else {
            recent::load_recent()
        };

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
            env_busy: false,
            busy_tick: 0,
            new_env_name,
            selected_template: 1,
            new_pkg_input,
            show_all_packages: false,
            installed_packages: Vec::new(),
            custom_env_parent: None,
            status_message: None,
            themes: all_themes(),
            active_theme: 0,
            screen: if opened_from_cli {
                AppScreen::Notebook
            } else {
                AppScreen::Home
            },
            previous_screen: AppScreen::Home,
            has_opened_notebook: opened_from_cli,
            notebook_scroll: ScrollHandle::new(),
            recent_notebooks,
            _subscriptions: vec![pkg_sub],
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
        let editing = rec.kind == CellKind::Code || rec.source.trim().is_empty();
        CellViewState {
            id: rec.id.clone(),
            kind: rec.kind,
            editor,
            editing,
            execution_count: rec.execution_count,
            running: false,
            started_at: None,
            last_duration: None,
            outputs: rec.outputs.clone(),
            outputs_collapsed: false,
            section_collapsed: false,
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
                let is_err = msg.as_deref().is_some_and(is_setup_error);
                self.env_busy = msg.is_some() && !is_err;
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
                    if let Some(started) = cell.started_at.take() {
                        cell.last_duration = Some(started.elapsed());
                    }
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
        cell.outputs_collapsed = false;
        cell.running = true;
        cell.started_at = Some(Instant::now());
        cell.last_duration = None;
        let id = cell.id.clone();
        self.kernel.execute(id, code);
        cx.notify();
    }

    pub(super) fn set_markdown_editing(
        &mut self,
        idx: usize,
        editing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(cell) = self.cells.get_mut(idx)
            && cell.kind == CellKind::Markdown
        {
            cell.editing = editing;
            self.selected_cell = Some(idx);
            if editing {
                let handle = cell.editor.focus_handle(cx);
                window.focus(&handle, cx);
            }
            cx.notify();
        }
    }

    pub(super) fn toggle_cell_outputs(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(cell) = self.cells.get_mut(idx) {
            cell.outputs_collapsed = !cell.outputs_collapsed;
            cx.notify();
        }
    }

    pub(super) fn clear_cell_outputs(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(cell) = self.cells.get_mut(idx) {
            cell.outputs.clear();
            cell.outputs_collapsed = false;
            cell.last_duration = None;
            cx.notify();
        }
    }

    pub(super) fn toggle_section_collapse(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(cell) = self.cells.get_mut(idx) {
            cell.section_collapsed = !cell.section_collapsed;
            cx.notify();
        }
    }

    pub(super) fn jump_to_cell(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.cells.len() {
            return;
        }
        // Uncollapse any collapsed ancestor section so the target cell is visible.
        for c in self.cells[..idx].iter_mut() {
            if c.section_collapsed {
                c.section_collapsed = false;
            }
        }
        self.selected_cell = Some(idx);
        self.notebook_scroll.scroll_to_item(idx);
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
        if self.env_busy {
            return;
        }
        let name = self.new_env_name.read(cx).value().to_string();
        let parent_dir = self.env_target_parent_dir();
        let base_dir = self.notebook_base_dir();
        let template = ALL_TEMPLATES
            .get(self.selected_template)
            .unwrap_or(&ALL_TEMPLATES[0]);
        let packages = template.packages.iter().map(|s| (*s).to_string()).collect();
        let extra_index_url = template.index_url.map(ToString::to_string);
        self.env_busy = true;
        self.env_setup_status = Some("Starting environment setup…".to_string());
        self.kernel
            .create_venv(name, parent_dir, base_dir, packages, extra_index_url);
        self.new_env_name.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        cx.notify();
    }

    pub(super) fn delete_env(&mut self, env: PythonEnv, cx: &mut Context<Self>) {
        if self.env_busy {
            return;
        }
        self.env_busy = true;
        self.env_setup_status = Some(format!("Deleting {}…", env.name));
        self.kernel.delete_venv(env, self.notebook_base_dir());
        cx.notify();
    }

    pub(super) fn install_ipykernel_in_env(&mut self, env: PythonEnv, cx: &mut Context<Self>) {
        if self.env_busy {
            return;
        }
        self.env_busy = true;
        self.env_setup_status = Some(format!("Installing ipykernel in {}…", env.name));
        self.kernel.install_ipykernel(env, self.notebook_base_dir());
        cx.notify();
    }

    pub(super) fn navigate_to(&mut self, screen: AppScreen, cx: &mut Context<Self>) {
        self.screen = screen;
        cx.notify();
    }

    pub(super) fn open_environments_screen(&mut self, cx: &mut Context<Self>) {
        if matches!(self.screen, AppScreen::Home | AppScreen::Notebook) {
            self.previous_screen = self.screen;
        }
        self.screen = AppScreen::Environments;
        self.refresh_envs(cx);
        self.refresh_active_packages(cx);
    }

    pub(super) fn open_settings_screen(&mut self, cx: &mut Context<Self>) {
        if matches!(self.screen, AppScreen::Home | AppScreen::Notebook) {
            self.previous_screen = self.screen;
        }
        self.screen = AppScreen::Settings;
        cx.notify();
    }

    pub(super) fn go_back(&mut self, cx: &mut Context<Self>) {
        self.screen = self.previous_screen;
        cx.notify();
    }

    fn render_notebook_screen(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette();
        let toolbar = self.render_toolbar(cx);
        let cell_meta: Vec<(Option<u8>, bool)> = self
            .cells
            .iter()
            .map(|c| {
                let heading = if c.kind == CellKind::Markdown {
                    markdown::section_heading(&c.editor.read(cx).value()).map(|(lvl, _)| lvl)
                } else {
                    None
                };
                (heading, c.section_collapsed)
            })
            .collect();
        let (hidden, hidden_counts) = markdown::compute_hidden_cells(&cell_meta);

        let cell_views: Vec<_> = self
            .cells
            .iter()
            .enumerate()
            .filter(|(idx, _)| !hidden[*idx])
            .map(|(idx, cell)| {
                let meta = cell::CellRenderMeta {
                    has_heading: cell_meta[idx].0.is_some(),
                    hidden_count: hidden_counts[idx],
                };
                div()
                    .w_full()
                    .max_w(px(880.))
                    .mx_auto()
                    .pb(px(14.))
                    .child(self.render_cell(idx, cell, meta, cx))
                    .into_any_element()
            })
            .collect();

        let outline = self.render_outline_panel(cx);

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
                    .when_some(outline, |el, panel| el.child(panel))
                    .child(
                        div()
                            .id("notebook-scroll")
                            .track_scroll(&self.notebook_scroll)
                            .flex_1()
                            .h_full()
                            .overflow_y_scroll()
                            .px(px(28.))
                            .py(px(20.))
                            .flex()
                            .flex_col()
                            .children(cell_views)
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(880.))
                                    .mx_auto()
                                    .child(self.render_notebook_footer(p, cx)),
                            ),
                    ),
            )
    }

    fn render_notebook_footer(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .w_full()
            .pt(px(6.))
            .pb(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .child(footer_cell_btn(
                "footer-add-code",
                "+ Code",
                p,
                cx.listener(|this, _, window, cx| {
                    this.add_cell(CellKind::Code, window, cx);
                }),
            ))
            .child(footer_cell_btn(
                "footer-add-md",
                "+ Markdown",
                p,
                cx.listener(|this, _, window, cx| {
                    this.add_cell(CellKind::Markdown, window, cx);
                }),
            ))
    }
}

pub(super) fn is_setup_error(msg: &str) -> bool {
    msg.contains("failed")
        || msg.contains("error")
        || msg.contains("already exists")
        || msg.contains("Cannot uninstall")
}

fn footer_cell_btn(
    id: &'static str,
    label: &'static str,
    p: Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(14.))
        .py(px(6.))
        .rounded(px(8.))
        .text_xs()
        .cursor_pointer()
        .bg(p.surface)
        .text_color(p.text_muted)
        .border_1()
        .border_color(p.border)
        .hover(move |s| {
            s.bg(p.surface_elevated)
                .border_color(p.border_active)
                .text_color(p.text)
        })
        .on_click(on_click)
        .child(label)
}

impl Render for MellusApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let body = match self.screen {
            AppScreen::Home => self.render_home_screen(cx).into_any_element(),
            AppScreen::Notebook => self.render_notebook_screen(cx).into_any_element(),
            AppScreen::Environments => self.render_environments_screen(cx).into_any_element(),
            AppScreen::Settings => self.render_settings_screen(cx).into_any_element(),
        };

        div().size_full().bg(p.bg).text_color(p.text).child(body)
    }
}

impl Drop for MellusApp {
    fn drop(&mut self) {
        self.kernel.shutdown();
    }
}
