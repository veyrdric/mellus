use std::path::Path;

use anyhow::{Context, Result};
use base64::Engine as _;
use jupyter_protocol::MediaType;
use nbformat::v4;
use uuid::Uuid;

use super::{CellKind, CellOutput, CellRecord, NotebookDoc};

impl NotebookDoc {
    pub fn load(path: &Path) -> Result<Self> {
        let json = std::fs::read_to_string(path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        let parsed = nbformat::parse_notebook(&json)
            .with_context(|| format!("Failed to parse notebook {}", path.display()))?;

        let nb = match parsed {
            nbformat::Notebook::V4(nb) => nb,
            nbformat::Notebook::V4QuirksMode(q) => q.repair(),
            nbformat::Notebook::Legacy(legacy) => nbformat::upgrade_legacy_notebook(legacy)
                .context("Failed to upgrade v4 legacy notebook")?,
            nbformat::Notebook::V3(_) => {
                anyhow::bail!("nbformat v3 notebooks are not supported yet")
            }
            _ => anyhow::bail!("Unsupported notebook format"),
        };

        let cells = nb
            .cells
            .into_iter()
            .filter_map(|cell| match cell {
                v4::Cell::Code {
                    id,
                    execution_count,
                    source,
                    outputs,
                    ..
                } => Some(CellRecord {
                    id: id.as_str().to_string(),
                    kind: CellKind::Code,
                    source: source.join(""),
                    execution_count,
                    outputs: outputs.into_iter().flat_map(convert_nb_output).collect(),
                }),
                v4::Cell::Markdown { id, source, .. } => Some(CellRecord {
                    id: id.as_str().to_string(),
                    kind: CellKind::Markdown,
                    source: source.join(""),
                    execution_count: None,
                    outputs: Vec::new(),
                }),
                v4::Cell::Raw { .. } => None,
            })
            .collect();

        Ok(Self {
            path: Some(path.to_path_buf()),
            cells,
            raw_metadata: nb.metadata,
        })
    }

    pub fn save(&self, target: &Path) -> Result<()> {
        let v4_cells = self
            .cells
            .iter()
            .map(|cell| {
                let id = v4::CellId::new(&cell.id)
                    .unwrap_or_else(|_| v4::CellId::new(&Uuid::new_v4().to_string()).unwrap());
                let source = split_lines_preserving_newlines(&cell.source);
                match cell.kind {
                    CellKind::Code => v4::Cell::Code {
                        id,
                        metadata: v4::CellMetadata::default(),
                        execution_count: cell.execution_count,
                        source,
                        outputs: cell.outputs.iter().filter_map(to_nb_output).collect(),
                    },
                    CellKind::Markdown => v4::Cell::Markdown {
                        id,
                        metadata: v4::CellMetadata::default(),
                        source,
                        attachments: None,
                    },
                }
            })
            .collect();

        let nb = nbformat::Notebook::V4(v4::Notebook {
            metadata: self.raw_metadata.clone(),
            nbformat: 4,
            nbformat_minor: 5,
            cells: v4_cells,
        });

        let json = nbformat::serialize_notebook(&nb).context("Failed to serialize notebook")?;
        std::fs::write(target, json)
            .with_context(|| format!("Failed to write {}", target.display()))?;
        Ok(())
    }
}

fn split_lines_preserving_newlines(src: &str) -> Vec<String> {
    if src.is_empty() {
        return Vec::new();
    }
    src.split_inclusive('\n').map(|s| s.to_string()).collect()
}

fn convert_nb_output(output: v4::Output) -> Vec<CellOutput> {
    match output {
        v4::Output::Stream { name, text } => vec![CellOutput::Stream {
            is_stderr: name == "stderr",
            text: text.0,
        }],
        v4::Output::DisplayData(dd) => convert_media(&dd.data.content),
        v4::Output::ExecuteResult(er) => convert_media(&er.data.content),
        v4::Output::Error(err) => vec![CellOutput::Error {
            ename: err.ename,
            evalue: err.evalue,
            traceback: err.traceback,
        }],
    }
}

pub fn convert_media(content: &[MediaType]) -> Vec<CellOutput> {
    let mut out = Vec::new();
    let mut has_image = false;

    for media in content {
        if let MediaType::Png(b64) = media {
            let cleaned: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&cleaned) {
                out.push(CellOutput::PngImage {
                    base64: cleaned,
                    bytes,
                });
                has_image = true;
            }
        }
    }

    if !has_image {
        for media in content {
            match media {
                MediaType::Plain(text) | MediaType::Markdown(text) => {
                    out.push(CellOutput::PlainText(text.clone()));
                    break;
                }
                _ => {}
            }
        }
    }

    out
}

fn to_nb_output(output: &CellOutput) -> Option<v4::Output> {
    match output {
        CellOutput::Stream { is_stderr, text } => Some(v4::Output::Stream {
            name: if *is_stderr { "stderr" } else { "stdout" }.to_string(),
            text: v4::MultilineString(text.clone()),
        }),
        CellOutput::PlainText(text) => Some(v4::Output::ExecuteResult(v4::ExecuteResult {
            execution_count: jupyter_protocol::ExecutionCount::new(1),
            data: jupyter_protocol::Media::new(vec![MediaType::Plain(text.clone())]),
            metadata: Default::default(),
        })),
        CellOutput::PngImage { base64, .. } => Some(v4::Output::DisplayData(v4::DisplayData {
            data: jupyter_protocol::Media::new(vec![MediaType::Png(base64.clone())]),
            metadata: Default::default(),
        })),
        CellOutput::Error {
            ename,
            evalue,
            traceback,
        } => Some(v4::Output::Error(v4::ErrorOutput {
            ename: ename.clone(),
            evalue: evalue.clone(),
            traceback: traceback.clone(),
        })),
    }
}

/// Strip ANSI escape codes from Jupyter error tracebacks for clean display.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_ansi_removes_color_codes() {
        let raw = "\x1b[1;31mZeroDivisionError\x1b[0m: division by zero";
        assert_eq!(strip_ansi(raw), "ZeroDivisionError: division by zero");
    }

    #[test]
    fn starter_notebook_roundtrips_via_nbformat() {
        let doc = NotebookDoc::starter();
        let tmp = std::env::temp_dir().join(format!("mellus-test-{}.ipynb", Uuid::new_v4()));
        doc.save(&tmp).expect("save notebook");
        let loaded = NotebookDoc::load(&tmp).expect("load notebook");
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(loaded.cells.len(), doc.cells.len());
        assert_eq!(loaded.cells[0].kind, CellKind::Markdown);
        assert_eq!(loaded.cells[1].kind, CellKind::Code);
        assert_eq!(loaded.cells[1].source, doc.cells[1].source);
    }
}
