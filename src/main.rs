#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod kernel;
mod notebook;
mod theme;
mod ui;

use std::path::PathBuf;

use gpui::{AppContext, Application, Bounds, WindowBounds, WindowOptions, px, size};
use gpui_component::Root;

use crate::kernel::KernelHandle;
use crate::notebook::NotebookDoc;
use crate::ui::MellusApp;

fn main() {
    let notebook_path = std::env::args().nth(1).map(PathBuf::from);
    let notebook = match notebook_path {
        Some(path) if path.exists() => NotebookDoc::load(&path).unwrap_or_else(|err| {
            eprintln!("Failed to open {}: {err}", path.display());
            NotebookDoc::starter()
        }),
        Some(path) => {
            let mut nb = NotebookDoc::starter();
            nb.path = Some(path);
            nb
        }
        None => NotebookDoc::starter(),
    };

    let (kernel, evt_rx) = KernelHandle::spawn().expect("Failed to initialize kernel runtime");

    Application::with_platform(gpui_platform::current_platform(false)).run(move |cx| {
        gpui_component::init(cx);
        theme::apply_palette(theme::default_palette(), cx);

        let bounds = Bounds::centered(None, size(px(1100.), px(780.)), cx);
        let mut evt_rx = Some(evt_rx);
        let kernel = kernel.clone();
        let notebook = notebook.clone();

        let open_task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| {
                let rx = evt_rx.take().expect("window opened once");
                let view = cx.new(|cx| MellusApp::new(notebook, kernel, rx, window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            },
        );
        cx.spawn(async move |_cx| {
            if let Err(err) = open_task.await {
                eprintln!("Failed to open Mellus window: {err:?}");
            }
        })
        .detach();
        cx.activate(true);
    });
}
