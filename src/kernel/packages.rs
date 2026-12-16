use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use tokio::process::Command;

use super::envs::has_uv;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub packages: &'static [&'static str],
}

pub const ALL_TEMPLATES: &[EnvTemplate] = &[
    EnvTemplate {
        id: "basic",
        name: "Python Basic",
        description: "Minimal Python notebook environment",
        packages: &["ipykernel"],
    },
    EnvTemplate {
        id: "data-science",
        name: "Data Science",
        description: "numpy, pandas, matplotlib, scikit-learn",
        packages: &["ipykernel", "numpy", "pandas", "matplotlib", "scikit-learn"],
    },
    EnvTemplate {
        id: "deep-learning",
        name: "AI / Deep Learning",
        description: "torch, numpy, matplotlib",
        packages: &["ipykernel", "torch", "numpy", "matplotlib"],
    },
    EnvTemplate {
        id: "agents",
        name: "AI Agents",
        description: "openai, google-genai, pydantic, httpx, python-dotenv",
        packages: &[
            "ipykernel",
            "openai",
            "google-genai",
            "pydantic",
            "httpx",
            "python-dotenv",
        ],
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct InstalledPackage {
    pub name: String,
    pub version: String,
}

pub fn parse_package_specs(raw: &str) -> Vec<String> {
    raw.split(|c: char| c.is_whitespace() || c == ',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

pub fn parse_pip_list_json(raw_json: &str) -> Result<Vec<InstalledPackage>> {
    let mut pkgs: Vec<InstalledPackage> =
        serde_json::from_str(raw_json).context("Failed to parse package list JSON")?;
    pkgs.sort_by_key(|a| a.name.to_ascii_lowercase());
    Ok(pkgs)
}

pub async fn list_packages(python_path: &Path) -> Result<Vec<InstalledPackage>> {
    let py = python_path.to_string_lossy().to_string();
    let use_uv = has_uv().await;

    let output = if use_uv {
        Command::new("uv")
            .args(["pip", "list", "--python", &py, "--format", "json"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .context("Failed to run uv pip list")?
    } else {
        Command::new(&py)
            .args(["-m", "pip", "list", "--format=json"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .context("Failed to run pip list")?
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let snippet = stderr.lines().last().unwrap_or("unknown error").trim();
        bail!("Failed to list packages: {snippet}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_pip_list_json(&stdout)
}

pub async fn install_packages(python_path: &Path, packages: &[String]) -> Result<()> {
    if packages.is_empty() {
        return Ok(());
    }
    let py = python_path.to_string_lossy().to_string();
    let use_uv = has_uv().await;

    let output = if use_uv {
        let mut cmd = Command::new("uv");
        cmd.args(["pip", "install", "--python", &py])
            .args(packages)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        cmd.output().await.context("Failed to run uv pip install")?
    } else {
        let mut cmd = Command::new(&py);
        cmd.args(["-m", "pip", "install"])
            .args(packages)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        cmd.output().await.context("Failed to run pip install")?
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let snippet = stderr.lines().last().unwrap_or("unknown error").trim();
        bail!("Package install failed: {snippet}");
    }
    Ok(())
}

pub async fn uninstall_package(python_path: &Path, package: &str) -> Result<()> {
    let pkg = package.trim();
    if pkg.is_empty() {
        return Ok(());
    }
    if pkg.eq_ignore_ascii_case("ipykernel") {
        bail!("Cannot uninstall ipykernel (required by Mellus)");
    }

    let py = python_path.to_string_lossy().to_string();
    let use_uv = has_uv().await;

    let output = if use_uv {
        Command::new("uv")
            .args(["pip", "uninstall", "--python", &py, pkg])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .await
            .context("Failed to run uv pip uninstall")?
    } else {
        Command::new(&py)
            .args(["-m", "pip", "uninstall", "-y", pkg])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .await
            .context("Failed to run pip uninstall")?
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let snippet = stderr.lines().last().unwrap_or("unknown error").trim();
        bail!("Uninstall failed: {snippet}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_all_include_ipykernel() {
        assert!(!ALL_TEMPLATES.is_empty());
        for tpl in ALL_TEMPLATES {
            assert!(
                tpl.packages.contains(&"ipykernel"),
                "template '{}' must include ipykernel",
                tpl.name
            );
        }
    }

    #[test]
    fn parse_package_specs_handles_spaces_and_commas() {
        assert_eq!(
            parse_package_specs("seaborn, plotly  pandas>=2.0 "),
            vec!["seaborn", "plotly", "pandas>=2.0"]
        );
        assert!(parse_package_specs(" ,  ").is_empty());
    }

    #[test]
    fn parse_pip_list_json_sorts_packages() {
        let json = r#"[
            {"name": "numpy", "version": "2.1.0"},
            {"name": "ipykernel", "version": "6.29.5"},
            {"name": "Matplotlib", "version": "3.9.2"}
        ]"#;
        let pkgs = parse_pip_list_json(json).expect("valid json");
        let names: Vec<&str> = pkgs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["ipykernel", "Matplotlib", "numpy"]);
    }
}
