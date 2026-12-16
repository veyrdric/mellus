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
    pub index_url: Option<&'static str>,
}

pub const ALL_TEMPLATES: &[EnvTemplate] = &[
    EnvTemplate {
        id: "basic",
        name: "Python Basic",
        description: "Minimal Python notebook environment",
        packages: &["ipykernel"],
        index_url: None,
    },
    EnvTemplate {
        id: "data-science",
        name: "Data Science",
        description: "numpy, pandas, matplotlib, scikit-learn",
        packages: &["ipykernel", "numpy", "pandas", "matplotlib", "scikit-learn"],
        index_url: None,
    },
    EnvTemplate {
        id: "pytorch-cpu",
        name: "PyTorch (CPU)",
        description: "torch (CPU, lightweight), numpy, matplotlib",
        packages: &["ipykernel", "torch", "numpy", "matplotlib"],
        index_url: Some("https://download.pytorch.org/whl/cpu"),
    },
    EnvTemplate {
        id: "pytorch-cuda",
        name: "PyTorch (CUDA)",
        description: "torch (NVIDIA GPU), numpy, matplotlib",
        packages: &["ipykernel", "torch", "numpy", "matplotlib"],
        index_url: None,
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
        index_url: None,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogPackage {
    pub name: &'static str,
    pub summary: &'static str,
}

pub const POPULAR_PACKAGES: &[CatalogPackage] = &[
    CatalogPackage {
        name: "numpy",
        summary: "Numerical arrays & linear algebra",
    },
    CatalogPackage {
        name: "pandas",
        summary: "DataFrames & tabular data analysis",
    },
    CatalogPackage {
        name: "polars",
        summary: "Fast multi-threaded DataFrames",
    },
    CatalogPackage {
        name: "matplotlib",
        summary: "2D plotting & inline charts",
    },
    CatalogPackage {
        name: "seaborn",
        summary: "Statistical data visualization",
    },
    CatalogPackage {
        name: "plotly",
        summary: "Interactive charts & dashboards",
    },
    CatalogPackage {
        name: "scikit-learn",
        summary: "Classical machine learning",
    },
    CatalogPackage {
        name: "scipy",
        summary: "Scientific computing & statistics",
    },
    CatalogPackage {
        name: "statsmodels",
        summary: "Statistical models & econometrics",
    },
    CatalogPackage {
        name: "sympy",
        summary: "Symbolic mathematics",
    },
    CatalogPackage {
        name: "xgboost",
        summary: "Gradient boosted trees",
    },
    CatalogPackage {
        name: "lightgbm",
        summary: "Fast gradient boosting",
    },
    CatalogPackage {
        name: "torch",
        summary: "PyTorch deep learning",
    },
    CatalogPackage {
        name: "torchvision",
        summary: "Vision datasets & models for PyTorch",
    },
    CatalogPackage {
        name: "transformers",
        summary: "Hugging Face foundation models",
    },
    CatalogPackage {
        name: "datasets",
        summary: "Hugging Face datasets loader",
    },
    CatalogPackage {
        name: "accelerate",
        summary: "Distributed PyTorch training",
    },
    CatalogPackage {
        name: "openai",
        summary: "OpenAI API & Agents SDK",
    },
    CatalogPackage {
        name: "google-genai",
        summary: "Google Gemini API SDK",
    },
    CatalogPackage {
        name: "anthropic",
        summary: "Anthropic Claude API SDK",
    },
    CatalogPackage {
        name: "langchain",
        summary: "LLM chains & tool orchestration",
    },
    CatalogPackage {
        name: "langgraph",
        summary: "Stateful multi-step AI agents",
    },
    CatalogPackage {
        name: "pydantic",
        summary: "Typed data validation & schemas",
    },
    CatalogPackage {
        name: "httpx",
        summary: "Modern sync/async HTTP client",
    },
    CatalogPackage {
        name: "requests",
        summary: "Simple HTTP requests",
    },
    CatalogPackage {
        name: "python-dotenv",
        summary: "Load .env secrets & config",
    },
    CatalogPackage {
        name: "fastapi",
        summary: "Fast typed web APIs",
    },
    CatalogPackage {
        name: "duckdb",
        summary: "In-process analytical SQL engine",
    },
    CatalogPackage {
        name: "sqlalchemy",
        summary: "SQL toolkit & ORM",
    },
    CatalogPackage {
        name: "pillow",
        summary: "Image loading & processing",
    },
    CatalogPackage {
        name: "opencv-python",
        summary: "Computer vision (OpenCV)",
    },
    CatalogPackage {
        name: "tqdm",
        summary: "Progress bars for loops & training",
    },
    CatalogPackage {
        name: "rich",
        summary: "Rich terminal & text formatting",
    },
    CatalogPackage {
        name: "beautifulsoup4",
        summary: "HTML/XML scraping & parsing",
    },
    CatalogPackage {
        name: "openpyxl",
        summary: "Read & write Excel .xlsx files",
    },
    CatalogPackage {
        name: "pytest",
        summary: "Python testing framework",
    },
];

pub fn suggest_packages(raw_query: &str, limit: usize) -> Vec<&'static CatalogPackage> {
    let q = raw_query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }

    let mut scored: Vec<(usize, &'static CatalogPackage)> = POPULAR_PACKAGES
        .iter()
        .filter_map(|pkg| {
            let name = pkg.name;
            if name == q {
                Some((0, pkg))
            } else if name.starts_with(&q) {
                Some((1, pkg))
            } else if name.contains(&q) {
                Some((2, pkg))
            } else {
                let dist = levenshtein(&q, name);
                let max_dist = if q.len() <= 4 { 1 } else { 2 };
                (dist <= max_dist).then_some((2 + dist, pkg))
            }
        })
        .collect();

    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(b.1.name)));
    scored.into_iter().take(limit).map(|(_, pkg)| pkg).collect()
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];

    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct InstalledPackage {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub top_level: bool,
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

    let mut all = run_pip_list(&py, use_uv, false).await?;
    let top_names: std::collections::HashSet<String> = run_pip_list(&py, use_uv, true)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.name.to_ascii_lowercase())
        .collect();

    for pkg in &mut all {
        let lower = pkg.name.to_ascii_lowercase();
        let is_catalog = POPULAR_PACKAGES.iter().any(|c| c.name == lower);
        let is_internal_noise = lower == "pip" || lower.starts_with("nvidia-");
        pkg.top_level = lower == "ipykernel"
            || is_catalog
            || (top_names.contains(&lower) && !is_internal_noise);
    }
    Ok(all)
}

async fn run_pip_list(
    py: &str,
    use_uv: bool,
    not_required_only: bool,
) -> Result<Vec<InstalledPackage>> {
    let output = if use_uv {
        let mut cmd = Command::new("uv");
        cmd.args(["pip", "list", "--python", py, "--format", "json"]);
        if not_required_only {
            cmd.arg("--not-required");
        }
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .context("Failed to run uv pip list")?
    } else {
        let mut cmd = Command::new(py);
        cmd.args(["-m", "pip", "list", "--format=json"]);
        if not_required_only {
            cmd.arg("--not-required");
        }
        cmd.stdout(Stdio::piped())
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
    install_packages_with_index(python_path, packages, None).await
}

pub async fn install_packages_with_index(
    python_path: &Path,
    packages: &[String],
    extra_index_url: Option<&str>,
) -> Result<()> {
    if packages.is_empty() {
        return Ok(());
    }
    let py = python_path.to_string_lossy().to_string();
    let use_uv = has_uv().await;

    let output = if use_uv {
        let mut cmd = Command::new("uv");
        cmd.args(["pip", "install", "--python", &py]);
        if let Some(url) = extra_index_url {
            cmd.args([
                "--extra-index-url",
                url,
                "--index-strategy",
                "unsafe-best-match",
            ]);
        }
        cmd.args(packages)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        cmd.output().await.context("Failed to run uv pip install")?
    } else {
        let mut cmd = Command::new(&py);
        cmd.args(["-m", "pip", "install"]);
        if let Some(url) = extra_index_url {
            cmd.args(["--extra-index-url", url]);
        }
        cmd.args(packages)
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
    fn suggest_packages_handles_prefix_and_typos() {
        let prefix = suggest_packages("seab", 5);
        assert_eq!(prefix.first().map(|p| p.name), Some("seaborn"));

        let typo = suggest_packages("pands", 5);
        assert_eq!(typo.first().map(|p| p.name), Some("pandas"));

        assert!(suggest_packages("   ", 5).is_empty());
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
