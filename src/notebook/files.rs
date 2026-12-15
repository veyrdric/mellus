use std::path::{Path, PathBuf};

use gpui::{App, PathPromptOptions};

pub fn prompt_open_notebook(
    cx: &App,
) -> impl std::future::Future<Output = Option<PathBuf>> + use<> {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Open Jupyter Notebook".into()),
    });
    async move {
        rx.await
            .ok()
            .and_then(|res| res.ok())
            .flatten()
            .and_then(|mut paths| paths.pop())
    }
}

pub fn prompt_save_notebook(
    start_dir: &Path,
    default_name: &str,
    cx: &App,
) -> impl std::future::Future<Output = Option<PathBuf>> + use<> {
    let rx = cx.prompt_for_new_path(start_dir, Some(default_name));
    async move {
        rx.await
            .ok()
            .and_then(|res| res.ok())
            .flatten()
            .map(ensure_ipynb_extension)
    }
}

pub fn prompt_env_folder(cx: &App) -> impl std::future::Future<Output = Option<PathBuf>> + use<> {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Select Folder for Python Environment".into()),
    });
    async move {
        rx.await
            .ok()
            .and_then(|res| res.ok())
            .flatten()
            .and_then(|mut paths| paths.pop())
    }
}

pub fn ensure_ipynb_extension(path: PathBuf) -> PathBuf {
    let has_ipynb = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ipynb"));
    if has_ipynb {
        path
    } else {
        let mut os = path.into_os_string();
        os.push(".ipynb");
        PathBuf::from(os)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_ipynb_extension_appends_when_missing() {
        assert_eq!(
            ensure_ipynb_extension(PathBuf::from("/tmp/notes")),
            PathBuf::from("/tmp/notes.ipynb")
        );
        assert_eq!(
            ensure_ipynb_extension(PathBuf::from("/tmp/notes.ipynb")),
            PathBuf::from("/tmp/notes.ipynb")
        );
        assert_eq!(
            ensure_ipynb_extension(PathBuf::from("/tmp/v1.2")),
            PathBuf::from("/tmp/v1.2.ipynb")
        );
    }
}
