# Mellus

A fast, native GPU-accelerated Jupyter notebook client written in Rust with GPUI.

Named after *Spicomellus*. Built to be fast, lightweight, and effortless to set up on your local machine.

> Current release: **`v0.2.0`**

## Highlights

- **Native GPU interface:** Wayland / X11 on Linux (including Hyprland and Sway) and native Windows support — low memory footprint and instant startup.
- **Zero-friction Python environments:** Auto-detects local `.venv`, Mellus envs, Conda, and Jupyter kernelspecs. Create isolated environments in 1 click using `uv` (or `python3 -m venv`).
- **Project templates & visual package manager:** Bootstrap ready-to-run environments (*Python Basic*, *Data Science*, *PyTorch CPU*, *PyTorch CUDA*, *AI Agents*) and install/remove packages with live typo-tolerant suggestions.
- **Academic notebook experience:** Editorial rendered Markdown (double-click to edit), collapsible `#`/`##`/`###` sections, floating **On This Page** outline, per-cell execution timers, and collapsible/clearable outputs.
- **Full `.ipynb` (v4) support:** Open, edit, and save standard Jupyter notebooks with inline stdout, tracebacks, and `matplotlib` PNG plots.
- **Curated themes:** Built-in *Amber*, *Paper*, *Washi*, and *Slate* themes plus custom JSON themes in `~/.config/mellus/themes/*.json`.

---

## Quick Start

### 1. Download Mellus

Grab the latest prebuilt binary from the **Releases** page:

- **Linux (`x86_64`):** download `mellus-v0.2.0-linux-x86_64.tar.gz`, extract it, and run `./mellus` (optionally move it to `~/.local/bin/mellus`).
- **Windows (`x86_64`):** download `mellus-v0.2.0-windows-x86_64.zip`, extract it, and double-click `mellus.exe`.

### 2. Create your Python environment (1 click)

1. Open Mellus and click **Environments & Packages** on the Home screen.
2. Type a name (e.g. `data-science`), pick a template (*Data Science*, *PyTorch CPU*, *AI Agents*, etc.), and click **+ Create Env**.
3. Mellus creates the environment, installs `ipykernel` + your template packages, and connects the kernel automatically.

### 3. Start working

- Click **New Notebook** (or **Open Notebook…** to open any existing `.ipynb`).
- Press **▶ Run All** or **▶ Run** on individual code cells.
- Double-click any Markdown block to edit it, or click `▾` on the left of a heading to collapse its section.

---

## Requirements

- **Python 3** installed on your system.
- *(Optional, recommended)* **[`uv`](https://docs.astral.sh/uv/)** for dramatically faster environment creation and package installation.
- *(Linux Wayland / Hyprland)* An XDG desktop portal (`xdg-desktop-portal-hyprland` or `xdg-desktop-portal-gtk`) for native Open / Save As / Folder dialogs.

---

## Building from source

```bash
cargo run --release
# or open a specific notebook directly
cargo run --release -- path/to/notebook.ipynb
```

## License

MIT
