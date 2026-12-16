use std::path::PathBuf;

use gpui::{App, Context, Window};

use super::{AppScreen, MellusApp};
use crate::kernel::mellus_envs_root_dir;
use crate::notebook::{CellRecord, NotebookDoc, files, recent};

impl MellusApp {
    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        if self.cells.len() != self.notebook.cells.len() {
            return true;
        }
        self.cells
            .iter()
            .zip(self.notebook.cells.iter())
            .any(|(view, saved)| {
                view.kind != saved.kind || view.editor.read(cx).value() != saved.source
            })
    }

    pub(super) fn env_target_parent_dir(&self) -> PathBuf {
        if let Some(ref custom) = self.custom_env_parent {
            return custom.clone();
        }
        if let Some(dir) = self
            .notebook
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| !p.as_os_str().is_empty())
        {
            return dir.to_path_buf();
        }
        mellus_envs_root_dir()
    }

    pub(super) fn pick_env_folder_dialog(&mut self, cx: &mut Context<Self>) {
        let prompt = files::prompt_env_folder(cx);
        cx.spawn(async move |this, cx| {
            if let Some(dir) = prompt.await {
                let _ = this.update(cx, |app, cx| {
                    app.custom_env_parent = Some(dir);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn clear_custom_env_folder(&mut self, cx: &mut Context<Self>) {
        self.custom_env_parent = None;
        cx.notify();
    }

    pub(super) fn new_notebook(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let doc = NotebookDoc::starter();
        self.load_notebook_doc(doc, window, cx);
        self.status_message = None;
        cx.notify();
    }

    pub(super) fn open_notebook_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match NotebookDoc::load(&path) {
            Ok(doc) => {
                self.recent_notebooks = recent::record_recent(&path);
                self.load_notebook_doc(doc, window, cx);
            }
            Err(err) => {
                self.status_message = Some(format!("Open error: {err}"));
                cx.notify();
            }
        }
    }

    pub(super) fn open_notebook_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = files::prompt_open_notebook(cx);
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = prompt.await else {
                return;
            };
            let _ = this.update_in(cx, |app, window, cx| {
                app.open_notebook_path(path, window, cx);
            });
        })
        .detach();
    }

    fn load_notebook_doc(&mut self, doc: NotebookDoc, window: &mut Window, cx: &mut Context<Self>) {
        let name = doc.display_name();
        let cells = doc
            .cells
            .iter()
            .map(|rec| Self::build_cell_state(rec, window, cx))
            .collect();
        self.notebook = doc;
        self.cells = cells;
        self.selected_cell = (!self.cells.is_empty()).then_some(0);
        self.has_opened_notebook = true;
        self.screen = AppScreen::Notebook;
        self.status_message = Some(format!("Opened {name}"));
        self.refresh_envs(cx);
        cx.notify();
    }

    pub(super) fn save_notebook(&mut self, cx: &mut Context<Self>) {
        if let Some(target) = self.notebook.path.clone() {
            self.save_notebook_to_path(target, cx);
        } else {
            self.save_notebook_as_dialog(cx);
        }
    }

    pub(super) fn save_notebook_as_dialog(&mut self, cx: &mut Context<Self>) {
        let start_dir = self.notebook_base_dir();
        let default_name = self.notebook.display_name();
        let prompt = files::prompt_save_notebook(&start_dir, &default_name, cx);
        cx.spawn(async move |this, cx| {
            if let Some(path) = prompt.await {
                let _ = this.update(cx, |app, cx| {
                    app.save_notebook_to_path(path, cx);
                });
            }
        })
        .detach();
    }

    fn save_notebook_to_path(&mut self, target: PathBuf, cx: &mut Context<Self>) {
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

        match self.notebook.save(&target) {
            Ok(()) => {
                self.recent_notebooks = recent::record_recent(&target);
                self.notebook.path = Some(target);
                self.status_message = Some(format!("Saved {}", self.notebook.display_name()));
            }
            Err(err) => {
                self.status_message = Some(format!("Save error: {err}"));
            }
        }
        cx.notify();
    }
}
