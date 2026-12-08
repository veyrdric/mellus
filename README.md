# Mellus

Native Jupyter notebook client written in Rust with GPUI.

Named after *Spicomellus*. Built to be fast, lightweight, and easy to use without needing a browser or Electron.

> Early prototype (`v0.1`). Things are still moving fast.

## What works right now

- Native Wayland/X11 window using `gpui` and `gpui-component`
- Open, edit, and save `.ipynb` (v4) files via `nbformat`
- Code (Python) and Markdown cells with Tree-sitter highlighting
- Local Jupyter kernel execution over ZeroMQ (`jupyter-zmq-client`)
- Inline stdout/stderr, tracebacks, and PNG plots (`matplotlib`)

## Requirements

- Rust toolchain (`cargo`)
- A local Jupyter Python kernel (`ipykernel`):

```bash
pip install ipykernel
python -m ipykernel install --user
```

## Running

```bash
cargo run
# or open an existing notebook
cargo run -- path/to/notebook.ipynb
```

## Layout

```text
src/
├── main.rs
├── theme/
│   ├── mod.rs
│   └── amber.rs
├── notebook/
│   ├── mod.rs
│   └── ipynb.rs
├── kernel/
│   ├── mod.rs
│   └── zmq.rs
└── ui/
    ├── mod.rs
    ├── toolbar.rs
    ├── cell.rs
    └── output.rs
```
