pub mod files;
mod ipynb;

pub use ipynb::{convert_media, strip_ansi};

use std::path::PathBuf;

use nbformat::v4;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    Code,
    Markdown,
}

#[derive(Debug, Clone)]
pub enum CellOutput {
    Stream {
        is_stderr: bool,
        text: String,
    },
    PlainText(String),
    PngImage {
        base64: String,
        bytes: Vec<u8>,
    },
    Error {
        ename: String,
        evalue: String,
        traceback: Vec<String>,
    },
}

#[derive(Debug, Clone)]
pub struct CellRecord {
    pub id: String,
    pub kind: CellKind,
    pub source: String,
    pub execution_count: Option<i32>,
    pub outputs: Vec<CellOutput>,
}

#[derive(Debug, Clone)]
pub struct NotebookDoc {
    pub path: Option<PathBuf>,
    pub cells: Vec<CellRecord>,
    pub raw_metadata: v4::Metadata,
}

impl NotebookDoc {
    pub fn starter() -> Self {
        Self {
            path: None,
            cells: vec![
                CellRecord {
                    id: Uuid::new_v4().to_string(),
                    kind: CellKind::Markdown,
                    source: "# Mellus\n\nNative Jupyter notebook client written in Rust with GPUI.".into(),
                    execution_count: None,
                    outputs: Vec::new(),
                },
                CellRecord {
                    id: Uuid::new_v4().to_string(),
                    kind: CellKind::Code,
                    source: "name = \"Mellus\"\nvalues = [x ** 2 for x in range(1, 6)]\nprint(f\"Hello from {name}! Squares: {values}\")\nvalues".into(),
                    execution_count: None,
                    outputs: Vec::new(),
                },
                CellRecord {
                    id: Uuid::new_v4().to_string(),
                    kind: CellKind::Code,
                    source: "# Try running a quick computation or plot (requires ipykernel)\nimport sys\nprint(\"Python:\", sys.version.split()[0])".into(),
                    execution_count: None,
                    outputs: Vec::new(),
                },
            ],
            raw_metadata: v4::Metadata::default(),
        }
    }

    pub fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "untitled.ipynb".to_string())
    }
}
