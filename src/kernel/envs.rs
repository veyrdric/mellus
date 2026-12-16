use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use jupyter_zmq_client::list_kernelspecs;
use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvKind {
    LocalVenv,
    GlobalVenv,
    Conda,
    KernelSpec,
    System,
}

impl EnvKind {
    pub fn label(&self) -> &'static str {
        match self {
            EnvKind::LocalVenv => "local",
            EnvKind::GlobalVenv => "global",
            EnvKind::Conda => "conda",
            EnvKind::KernelSpec => "kernelspec",
            EnvKind::System => "system",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonEnv {
    pub id: String,
    pub name: String,
    pub python_path: Option<PathBuf>,
    pub venv_dir: Option<PathBuf>,
    pub kernelspec_name: Option<String>,
    pub kind: EnvKind,
    pub has_ipykernel: bool,
}

impl PythonEnv {
    pub fn is_deletable(&self) -> bool {
        matches!(self.kind, EnvKind::GlobalVenv | EnvKind::LocalVenv) && self.venv_dir.is_some()
    }
}

fn mellus_data_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("mellus");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("mellus");
    }
    PathBuf::from(".mellus")
}

pub fn mellus_envs_root_dir() -> PathBuf {
    mellus_data_dir().join("envs")
}

fn legacy_mellus_venv_dir() -> PathBuf {
    mellus_data_dir().join("venv")
}

pub fn sanitize_env_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else if c.is_whitespace() || c == '.' {
                '-'
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '-' || c == '_');
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn venv_python_path(venv_dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        venv_dir.join("Scripts").join("python.exe")
    }
    #[cfg(not(windows))]
    {
        venv_dir.join("bin").join("python")
    }
}

pub async fn has_uv() -> bool {
    Command::new("uv")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .is_ok_and(|s| s.success())
}

pub async fn discover_envs(base_dir: &Path, extra_dirs: &[PathBuf]) -> Vec<PythonEnv> {
    let mut envs = Vec::new();
    let mut seen_pythons: HashSet<PathBuf> = HashSet::new();

    // 1. Local virtualenvs in notebook/workspace directory (.venv, venv, .venv-*)
    let project_label = base_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty());

    let mut local_candidates: Vec<(String, PathBuf)> = Vec::new();
    for dir_name in [".venv", "venv", ".mellus-venv"] {
        let p = base_dir.join(dir_name);
        if p.is_dir() {
            let label = match project_label {
                Some(proj) => format!("{proj} ({dir_name})"),
                None => dir_name.to_string(),
            };
            local_candidates.push((label, p));
        }
    }
    if let Ok(entries) = std::fs::read_dir(base_dir) {
        let mut custom_locals: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_str()?.to_string();
                let suffix = name.strip_prefix(".venv-")?;
                entry
                    .path()
                    .is_dir()
                    .then(|| (suffix.to_string(), entry.path()))
            })
            .collect();
        custom_locals.sort_by(|a, b| a.0.cmp(&b.0));
        local_candidates.extend(custom_locals);
    }
    for extra in extra_dirs {
        if extra.is_dir() {
            let label = extra
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("env")
                .to_string();
            local_candidates.push((label, extra.clone()));
        }
    }

    for (label, venv_dir) in local_candidates {
        if let Some(env) = probe_venv(
            &venv_dir,
            label,
            EnvKind::LocalVenv,
            true,
            &mut seen_pythons,
        )
        .await
        {
            envs.push(env);
        }
    }

    // 2. Named Global Mellus virtualenvs (~/.local/share/mellus/envs/<name>)
    let global_root = mellus_envs_root_dir();
    if let Ok(entries) = std::fs::read_dir(&global_root) {
        let mut global_dirs: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if !path.is_dir() {
                    return None;
                }
                let name = entry.file_name().to_str()?.to_string();
                Some((name, path))
            })
            .collect();
        global_dirs.sort_by(|a, b| a.0.cmp(&b.0));

        for (name, dir) in global_dirs {
            if let Some(env) =
                probe_venv(&dir, name, EnvKind::GlobalVenv, true, &mut seen_pythons).await
            {
                envs.push(env);
            }
        }
    }

    // Also include legacy single ~/.local/share/mellus/venv if present
    let legacy_dir = legacy_mellus_venv_dir();
    if let Some(env) = probe_venv(
        &legacy_dir,
        "default".to_string(),
        EnvKind::GlobalVenv,
        true,
        &mut seen_pythons,
    )
    .await
    {
        envs.push(env);
    }

    // 3. Conda environments
    for conda_dir in conda_env_dirs() {
        let name = conda_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("conda")
            .to_string();
        if let Some(env) = probe_venv(
            &conda_dir,
            format!("conda: {name}"),
            EnvKind::Conda,
            false,
            &mut seen_pythons,
        )
        .await
        {
            envs.push(env);
        }
    }

    // 4. Registered Jupyter kernelspecs (Python and non-Python like Rust/Julia)
    for spec in list_kernelspecs().await {
        let argv0 = spec.kernelspec.argv.first().map(PathBuf::from);
        if let Some(ref exe) = argv0
            && let Ok(canon) = std::fs::canonicalize(exe)
            && seen_pythons.contains(&canon)
        {
            continue;
        }
        if let Some(ref exe) = argv0
            && let Ok(canon) = std::fs::canonicalize(exe)
        {
            seen_pythons.insert(canon);
        }
        envs.push(PythonEnv {
            id: format!("kernelspec:{}", spec.kernel_name),
            name: spec.kernelspec.display_name.clone(),
            python_path: None,
            venv_dir: None,
            kernelspec_name: Some(spec.kernel_name.clone()),
            kind: EnvKind::KernelSpec,
            has_ipykernel: true,
        });
    }

    // 5. System Python fallback (only if ipykernel is already installed;
    //    never encourage pip-installing into an externally-managed system Python).
    for bin in ["python3", "python"] {
        if let Some(path) = find_in_path(bin) {
            let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen_pythons.contains(&canon) {
                continue;
            }
            seen_pythons.insert(canon);
            if check_ipykernel(&path).await {
                envs.push(PythonEnv {
                    id: path.to_string_lossy().to_string(),
                    name: format!("System ({bin})"),
                    python_path: Some(path),
                    venv_dir: None,
                    kernelspec_name: None,
                    kind: EnvKind::System,
                    has_ipykernel: true,
                });
            }
        }
    }

    envs
}

pub fn pick_best_env(envs: &[PythonEnv]) -> Option<PythonEnv> {
    envs.iter().find(|e| e.has_ipykernel).cloned()
}

pub fn resolve_new_venv_target(raw_name: &str, parent_dir: &Path) -> (PathBuf, String, EnvKind) {
    let is_mellus_root = parent_dir == mellus_envs_root_dir();
    let trimmed = raw_name.trim();

    if is_mellus_root {
        let clean = sanitize_env_name(trimmed);
        return (parent_dir.join(&clean), clean, EnvKind::GlobalVenv);
    }

    if trimmed.is_empty() || trimmed == ".venv" || trimmed == "venv" {
        let folder_label = parent_dir
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty());
        let label = match folder_label {
            Some(f) => format!("{f} (.venv)"),
            None => ".venv".to_string(),
        };
        (parent_dir.join(".venv"), label, EnvKind::LocalVenv)
    } else {
        let clean = sanitize_env_name(trimmed);
        (parent_dir.join(&clean), clean, EnvKind::LocalVenv)
    }
}

pub async fn create_named_venv(
    raw_name: &str,
    parent_dir: &Path,
    template_packages: &[String],
    extra_index_url: Option<&str>,
) -> Result<PythonEnv> {
    let (target_dir, display_name, kind) = resolve_new_venv_target(raw_name, parent_dir);

    let python = venv_python_path(&target_dir);
    if python.exists() {
        bail!(
            "Environment '{}' already exists at {}",
            display_name,
            target_dir.display()
        );
    }

    if let Some(parent) = target_dir.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }

    let use_uv = has_uv().await;
    if use_uv {
        run_checked("uv", &["venv", &target_dir.to_string_lossy()])
            .await
            .context("uv venv failed")?;
    } else {
        run_checked("python3", &["-m", "venv", &target_dir.to_string_lossy()])
            .await
            .context("python3 -m venv failed")?;
    }

    let mut to_install: Vec<String> = Vec::new();
    if !template_packages
        .iter()
        .any(|p| p.eq_ignore_ascii_case("ipykernel"))
    {
        to_install.push("ipykernel".to_string());
    }
    to_install.extend(template_packages.iter().cloned());

    super::packages::install_packages_with_index(&python, &to_install, extra_index_url).await?;

    Ok(PythonEnv {
        id: python.to_string_lossy().to_string(),
        name: display_name,
        python_path: Some(python),
        venv_dir: Some(target_dir),
        kernelspec_name: None,
        kind,
        has_ipykernel: true,
    })
}

pub async fn delete_venv(env: &PythonEnv) -> Result<()> {
    if !env.is_deletable() {
        bail!("Environment '{}' cannot be deleted by Mellus", env.name);
    }
    let Some(ref dir) = env.venv_dir else {
        bail!("Environment '{}' has no managed directory", env.name);
    };
    tokio::fs::remove_dir_all(dir)
        .await
        .with_context(|| format!("Failed to remove {}", dir.display()))
}

pub async fn install_ipykernel(env: &PythonEnv) -> Result<()> {
    let Some(ref python) = env.python_path else {
        bail!("Selected environment does not have a Python executable path");
    };
    let use_uv = has_uv().await;
    install_ipykernel_for_python(python, use_uv).await
}

async fn install_ipykernel_for_python(python: &Path, use_uv: bool) -> Result<()> {
    let py_str = python.to_string_lossy().to_string();
    if use_uv {
        run_checked("uv", &["pip", "install", "--python", &py_str, "ipykernel"])
            .await
            .context("uv pip install ipykernel failed")
    } else {
        run_checked(&py_str, &["-m", "pip", "install", "ipykernel"])
            .await
            .context("pip install ipykernel failed")
    }
}

async fn run_checked(program: &str, args: &[&str]) -> Result<()> {
    let output = Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .await
        .with_context(|| format!("Failed to execute '{program}'"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let snippet = stderr.lines().last().unwrap_or("unknown error").trim();
        bail!("{program} exited with {}: {snippet}", output.status);
    }
    Ok(())
}

async fn probe_venv(
    venv_dir: &Path,
    name: String,
    kind: EnvKind,
    managed: bool,
    seen_dirs: &mut HashSet<PathBuf>,
) -> Option<PythonEnv> {
    let python = venv_python_path(venv_dir);
    if !python.is_file() {
        return None;
    }
    // Deduplicate by venv directory, NOT by canonicalizing `bin/python`
    // (multiple venvs symlink to the same base Python binary).
    let canon_dir = std::fs::canonicalize(venv_dir).unwrap_or_else(|_| venv_dir.to_path_buf());
    if !seen_dirs.insert(canon_dir) {
        return None;
    }
    let has_ipy = check_ipykernel_fast_or_probe(venv_dir, &python).await;
    Some(PythonEnv {
        id: python.to_string_lossy().to_string(),
        name,
        python_path: Some(python),
        venv_dir: managed.then(|| venv_dir.to_path_buf()),
        kernelspec_name: None,
        kind,
        has_ipykernel: has_ipy,
    })
}

async fn check_ipykernel_fast_or_probe(venv_dir: &Path, python: &Path) -> bool {
    let lib_dir = venv_dir.join("lib");
    if let Ok(entries) = std::fs::read_dir(&lib_dir) {
        for entry in entries.flatten() {
            if entry
                .path()
                .join("site-packages")
                .join("ipykernel")
                .is_dir()
            {
                return true;
            }
        }
    }
    if venv_dir
        .join("Lib")
        .join("site-packages")
        .join("ipykernel")
        .is_dir()
    {
        return true;
    }
    check_ipykernel(python).await
}

async fn check_ipykernel(python: &Path) -> bool {
    Command::new(python)
        .args([
            "-c",
            "import importlib.util, sys; sys.exit(0 if importlib.util.find_spec('ipykernel') else 1)",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .is_ok_and(|s| s.success())
}

fn conda_env_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(prefix) = std::env::var("CONDA_PREFIX")
        && !prefix.is_empty()
    {
        dirs.push(PathBuf::from(prefix));
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.is_empty()
    {
        let home = PathBuf::from(home);
        for root in [
            home.join("miniconda3/envs"),
            home.join("anaconda3/envs"),
            home.join("miniforge3/envs"),
            home.join(".conda/envs"),
        ] {
            if let Ok(entries) = std::fs::read_dir(root) {
                for entry in entries.flatten() {
                    if entry.path().is_dir() {
                        dirs.push(entry.path());
                    }
                }
            }
        }
    }
    dirs
}

fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_env_name_cleans_spaces_and_unsafe_chars() {
        assert_eq!(sanitize_env_name("Data Science 101"), "data-science-101");
        assert_eq!(sanitize_env_name("  ../agentes/ia  "), "agentes_ia");
        assert_eq!(sanitize_env_name("   "), "default");
    }

    #[test]
    fn pick_best_env_prefers_first_ready_env() {
        let envs = vec![
            PythonEnv {
                id: "a".into(),
                name: "No ipykernel".into(),
                python_path: Some(PathBuf::from("/usr/bin/python3")),
                venv_dir: None,
                kernelspec_name: None,
                kind: EnvKind::System,
                has_ipykernel: false,
            },
            PythonEnv {
                id: "b".into(),
                name: "data-science".into(),
                python_path: Some(PathBuf::from(
                    "/home/u/.local/share/mellus/envs/ds/bin/python",
                )),
                venv_dir: Some(PathBuf::from("/home/u/.local/share/mellus/envs/ds")),
                kernelspec_name: None,
                kind: EnvKind::GlobalVenv,
                has_ipykernel: true,
            },
        ];

        let best = pick_best_env(&envs).expect("should find ready env");
        assert_eq!(best.id, "b");
        assert!(best.is_deletable());
        assert!(!envs[0].is_deletable());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn probe_venv_keeps_multiple_venvs_symlinking_same_python() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join(format!("mellus-symlink-{}", uuid::Uuid::new_v4()));
        let base_py = root.join("base-python");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&base_py, "#!/bin/sh\n").unwrap();

        let venv_a = root.join("env-a");
        let venv_b = root.join("env-b");
        for v in [&venv_a, &venv_b] {
            let py = venv_python_path(v);
            std::fs::create_dir_all(py.parent().unwrap()).unwrap();
            symlink(&base_py, &py).unwrap();
            let ipy = v.join("lib/python3.12/site-packages/ipykernel");
            std::fs::create_dir_all(&ipy).unwrap();
        }

        let mut seen = HashSet::new();
        let a = probe_venv(
            &venv_a,
            "env-a".into(),
            EnvKind::GlobalVenv,
            true,
            &mut seen,
        )
        .await;
        let b = probe_venv(
            &venv_b,
            "env-b".into(),
            EnvKind::GlobalVenv,
            true,
            &mut seen,
        )
        .await;

        assert!(a.is_some());
        assert!(b.is_some());
        assert_ne!(a.unwrap().id, b.unwrap().id);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn probe_venv_detects_local_venv_with_ipykernel_dir() {
        let root = std::env::temp_dir().join(format!("mellus-env-test-{}", uuid::Uuid::new_v4()));
        let venv_dir = root.join(".venv");
        let py = venv_python_path(&venv_dir);
        std::fs::create_dir_all(py.parent().unwrap()).unwrap();
        std::fs::write(&py, "#!/bin/sh\n").unwrap();
        let ipy_dir = venv_dir
            .join("lib")
            .join("python3.12")
            .join("site-packages")
            .join("ipykernel");
        std::fs::create_dir_all(&ipy_dir).unwrap();

        let mut seen = HashSet::new();
        let env = probe_venv(
            &venv_dir,
            "my-project (.venv)".into(),
            EnvKind::LocalVenv,
            true,
            &mut seen,
        )
        .await
        .expect("should detect local venv");

        assert_eq!(env.kind, EnvKind::LocalVenv);
        assert_eq!(env.kind.label(), "local");
        assert!(env.has_ipykernel);
        assert!(env.is_deletable());

        let _ = std::fs::remove_dir_all(&root);
    }
}
