//! Dependency management subcommands: `dm add` and `dm update`.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::manifest::{discover_manifest, ensure_git_deps, parse_manifest};
use crate::util::cli_error;

/// `dm add <name> (--path <dir> | --git <url> [--tag <t> | --branch <b> | --rev <r> | --version <v>])`
pub(crate) fn cmd_add(args: &[String]) -> ExitCode {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        eprintln!("Usage:");
        eprintln!("  dm add <name> --path <dir>");
        eprintln!("  dm add <name> --git <url> [--tag <t> | --branch <b> | --rev <r> | --version <semver>]");
        return ExitCode::SUCCESS;
    }

    let mut dep_name: Option<String> = None;
    let mut path_val: Option<String> = None;
    let mut git_url: Option<String> = None;
    let mut tag_val: Option<String> = None;
    let mut branch_val: Option<String> = None;
    let mut rev_val: Option<String> = None;
    let mut ver_val: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--path" if i + 1 < args.len() => {
                path_val = Some(args[i + 1].clone());
                i += 2;
            }
            "--git" if i + 1 < args.len() => {
                git_url = Some(args[i + 1].clone());
                i += 2;
            }
            "--tag" if i + 1 < args.len() => {
                tag_val = Some(args[i + 1].clone());
                i += 2;
            }
            "--branch" if i + 1 < args.len() => {
                branch_val = Some(args[i + 1].clone());
                i += 2;
            }
            "--rev" if i + 1 < args.len() => {
                rev_val = Some(args[i + 1].clone());
                i += 2;
            }
            "--version" if i + 1 < args.len() => {
                ver_val = Some(args[i + 1].clone());
                i += 2;
            }
            other if !other.starts_with('-') && dep_name.is_none() => {
                dep_name = Some(other.to_string());
                i += 1;
            }
            other => {
                cli_error("C0001", &format!("unknown argument `{other}` in `dm add`"), None);
                return ExitCode::FAILURE;
            }
        }
    }

    let Some(name) = dep_name else {
        cli_error("C0001", "missing dependency name in `dm add`", Some("usage: dm add <name> --git <url> [--version ^0.1.0]"));
        return ExitCode::FAILURE;
    };

    if path_val.is_none() && git_url.is_none() {
        cli_error(
            "C0001",
            "`dm add` requires either `--path <dir>` or `--git <url>`",
            Some("example: dm add utils --git https://github.com/org/utils.git --version ^0.1.0"),
        );
        return ExitCode::FAILURE;
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let manifest_dir = discover_manifest(&cwd)
        .map(|m| m.root_dir)
        .unwrap_or(cwd);
    let manifest_path = manifest_dir.join("demantoid.toml");
    let mut toml_src = fs::read_to_string(&manifest_path).unwrap_or_else(|_| {
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nentry = \"src/main.dm\"\n".to_string()
    });

    let dep_entry = if let Some(ref p) = path_val {
        format!("{name} = {{ path = \"{p}\" }}")
    } else {
        let url = git_url.as_deref().unwrap_or("");
        let mut parts = vec![format!("git = \"{url}\"")];
        if let Some(ref v) = ver_val {
            parts.push(format!("version = \"{v}\""));
        }
        if let Some(ref t) = tag_val {
            parts.push(format!("tag = \"{t}\""));
        }
        if let Some(ref b) = branch_val {
            parts.push(format!("branch = \"{b}\""));
        }
        if let Some(ref r) = rev_val {
            parts.push(format!("rev = \"{r}\""));
        }
        format!("{name} = {{ {} }}", parts.join(", "))
    };

    // Insert or replace in `[dependencies]` section
    toml_src = upsert_dependency_line(&toml_src, &name, &dep_entry);
    if let Err(e) = fs::write(&manifest_path, &toml_src) {
        cli_error("C0002", &format!("failed to write `{}`: {e}", manifest_path.display()), None);
        return ExitCode::FAILURE;
    }

    let updated = parse_manifest(&toml_src, &manifest_dir);
    if !updated.git_deps.is_empty() {
        match ensure_git_deps(&updated, false) {
            Ok(lf) => {
                if let Some(locked) = lf.packages.get(&name) {
                    let short = &locked.rev[..locked.rev.len().min(12)];
                    println!("ADDED {name} ({} @ {short}) -> demantoid.lock", locked.git);
                } else {
                    println!("ADDED {name} -> {}", manifest_path.display());
                }
            }
            Err(e) => {
                cli_error("C0002", &format!("failed to fetch dependency `{name}`: {e}"), None);
                return ExitCode::FAILURE;
            }
        }
    } else {
        println!("ADDED {name} -> {}", manifest_path.display());
    }
    ExitCode::SUCCESS
}

/// `dm update` — re-resolves all Git/versioned dependencies in `demantoid.toml` and updates `demantoid.lock`.
pub(crate) fn cmd_update(args: &[String]) -> ExitCode {
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        eprintln!("Usage: dm update");
        return ExitCode::SUCCESS;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(manifest) = discover_manifest(&cwd) else {
        cli_error("C0001", "no `demantoid.toml` found in current or parent directories", Some("run `dm init <dir>` first"));
        return ExitCode::FAILURE;
    };
    match ensure_git_deps(&manifest, true) {
        Ok(lf) => {
            println!("UPDATED {} package(s) in demantoid.lock", lf.packages.len());
            for pkg in lf.packages.values() {
                let short = &pkg.rev[..pkg.rev.len().min(12)];
                let extra = pkg
                    .version
                    .as_deref()
                    .or(pkg.tag.as_deref())
                    .map(|v| format!(" ({v})"))
                    .unwrap_or_default();
                println!("  - {}{} @ {short} ({})", pkg.name, extra, pkg.git);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            cli_error("C0002", &format!("`dm update` failed: {e}"), None);
            ExitCode::FAILURE
        }
    }
}

fn upsert_dependency_line(src: &str, name: &str, entry: &str) -> String {
    let mut lines: Vec<String> = src.lines().map(String::from).collect();
    let mut in_deps = false;
    let mut deps_header_idx: Option<usize> = None;
    let mut deps_end_idx: Option<usize> = None;
    let mut existing_idx: Option<usize> = None;

    for (idx, raw) in lines.iter().enumerate() {
        let t = raw.trim();
        if t.starts_with('[') && t.ends_with(']') {
            if in_deps {
                deps_end_idx = Some(idx);
                in_deps = false;
            }
            if t == "[dependencies]" {
                in_deps = true;
                deps_header_idx = Some(idx);
            }
        } else if in_deps {
            if let Some((k, _)) = t.split_once('=') {
                if k.trim() == name {
                    existing_idx = Some(idx);
                }
            }
        }
    }

    if let Some(idx) = existing_idx {
        lines[idx] = entry.to_string();
    } else if let Some(end_idx) = deps_end_idx {
        lines.insert(end_idx, entry.to_string());
    } else if deps_header_idx.is_some() {
        lines.push(entry.to_string());
    } else {
        if !lines.is_empty() && !lines.last().is_some_and(|l| l.is_empty()) {
            lines.push(String::new());
        }
        lines.push("[dependencies]".to_string());
        lines.push(entry.to_string());
    }

    let mut out = lines.join("\n");
    out.push('\n');
    out
}
