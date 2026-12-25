//! Minimalist, 100% optional `demantoid.toml` project manifest discovery & parser.
//!
//! Supported sections:
//! ```toml
//! [package]
//! name = "my_app"
//! entry = "src/main.dm"
//!
//! [link]
//! libs = ["sqlite3"]
//! dirs = ["/usr/local/lib"]
//! c_sources = ["native/helper.c"]
//!
//! [verify]
//! verify_gate = true
//! specs_lock = "specs/specs.lock"
//!
//! [dependencies]
//! utils = { path = "../utils" }
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProjectManifest {
    pub(crate) root_dir: PathBuf,
    pub(crate) package_name: Option<String>,
    pub(crate) entry: Option<PathBuf>,
    pub(crate) link_libs: Vec<String>,
    pub(crate) link_dirs: Vec<String>,
    pub(crate) c_sources: Vec<PathBuf>,
    pub(crate) verify_gate: bool,
    pub(crate) specs_lock: Option<PathBuf>,
    pub(crate) path_deps: BTreeMap<String, PathBuf>,
}

impl ProjectManifest {
    /// Returns the resolved entry `.dm` file (explicit `entry` or default `src/main.dm`).
    pub(crate) fn resolved_entry(&self) -> PathBuf {
        match &self.entry {
            Some(rel) if rel.is_absolute() => rel.clone(),
            Some(rel) => self.root_dir.join(rel),
            None => self.root_dir.join("src").join("main.dm"),
        }
    }

    /// Returns the resolved `specs.lock` path if configured.
    pub(crate) fn resolved_specs_lock(&self) -> Option<PathBuf> {
        self.specs_lock.as_ref().map(|p| {
            if p.is_absolute() {
                p.clone()
            } else {
                self.root_dir.join(p)
            }
        })
    }

    /// Returns resolved `c_sources` paths relative to `root_dir`.
    pub(crate) fn resolved_c_sources(&self) -> Vec<PathBuf> {
        self.c_sources
            .iter()
            .map(|p| {
                if p.is_absolute() {
                    p.clone()
                } else {
                    self.root_dir.join(p)
                }
            })
            .collect()
    }
}

/// Walks upward from `start_dir` looking for `demantoid.toml`.
pub(crate) fn discover_manifest(start_dir: &Path) -> Option<ProjectManifest> {
    let mut cur = if start_dir.is_file() {
        start_dir.parent()?
    } else {
        start_dir
    };
    loop {
        let cand = cur.join("demantoid.toml");
        if cand.is_file() {
            let content = fs::read_to_string(&cand).ok()?;
            return Some(parse_manifest(&content, cur));
        }
        cur = cur.parent()?;
    }
}

pub(crate) fn parse_manifest(src: &str, root_dir: &Path) -> ProjectManifest {
    let mut m = ProjectManifest {
        root_dir: root_dir.to_path_buf(),
        ..Default::default()
    };
    let mut section = String::new();

    for raw_line in src.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();

        match section.as_str() {
            "package" => match key {
                "name" => {
                    if let Some(s) = parse_toml_string(val) {
                        m.package_name = Some(s);
                    }
                }
                "entry" | "main" => {
                    if let Some(s) = parse_toml_string(val) {
                        m.entry = Some(PathBuf::from(s));
                    }
                }
                _ => {}
            },
            "link" | "build" => match key {
                "libs" | "link_libs" => m.link_libs.extend(parse_toml_string_array(val)),
                "dirs" | "link_dirs" => m.link_dirs.extend(parse_toml_string_array(val)),
                "c_sources" => {
                    m.c_sources
                        .extend(parse_toml_string_array(val).into_iter().map(PathBuf::from));
                }
                _ => {}
            },
            "verify" => match key {
                "verify_gate" => {
                    if val == "true" {
                        m.verify_gate = true;
                    } else if val == "false" {
                        m.verify_gate = false;
                    }
                }
                "specs_lock" => {
                    if let Some(s) = parse_toml_string(val) {
                        m.specs_lock = Some(PathBuf::from(s));
                    }
                }
                _ => {}
            },
            "dependencies" => {
                if let Some(path_str) = parse_dep_path(val) {
                    let dep_path = PathBuf::from(&path_str);
                    let resolved = if dep_path.is_absolute() {
                        dep_path
                    } else {
                        root_dir.join(dep_path)
                    };
                    m.path_deps.insert(key.to_string(), resolved);
                }
            }
            _ => {}
        }
    }
    m
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == '#' {
            return &line[..idx];
        }
    }
    line
}

fn parse_toml_string(s: &str) -> Option<String> {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        Some(t[1..t.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\"))
    } else if t.len() >= 2 && t.starts_with('\'') && t.ends_with('\'') {
        Some(t[1..t.len() - 1].to_string())
    } else {
        None
    }
}

fn parse_toml_string_array(s: &str) -> Vec<String> {
    let t = s.trim();
    if !(t.starts_with('[') && t.ends_with(']')) {
        return Vec::new();
    }
    let inner = &t[1..t.len() - 1];
    let mut out = Vec::new();
    for item in inner.split(',') {
        if let Some(str_val) = parse_toml_string(item) {
            out.push(str_val);
        }
    }
    out
}

fn parse_dep_path(val: &str) -> Option<String> {
    if let Some(s) = parse_toml_string(val) {
        return Some(s);
    }
    let t = val.trim();
    if t.starts_with('{') && t.ends_with('}') {
        let inner = &t[1..t.len() - 1];
        for pair in inner.split(',') {
            if let Some((k, v)) = pair.split_once('=') {
                if k.trim() == "path" {
                    return parse_toml_string(v);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_demantoid_toml() {
        let src = r#"
[package]
name = "demo_app"
entry = "src/app.dm"

[link]
libs = ["sqlite3", "z"]
dirs = ["/opt/lib"]
c_sources = ["c/shim.c"]

[verify]
verify_gate = true
specs_lock = "specs/specs.lock"

[dependencies]
mylib = { path = "../mylib" }
"#;
        let m = parse_manifest(src, Path::new("/proj"));
        assert_eq!(m.package_name.as_deref(), Some("demo_app"));
        assert_eq!(m.resolved_entry(), PathBuf::from("/proj/src/app.dm"));
        assert_eq!(m.link_libs, vec!["sqlite3", "z"]);
        assert_eq!(m.link_dirs, vec!["/opt/lib"]);
        assert_eq!(m.resolved_c_sources(), vec![PathBuf::from("/proj/c/shim.c")]);
        assert!(m.verify_gate);
        assert_eq!(
            m.resolved_specs_lock(),
            Some(PathBuf::from("/proj/specs/specs.lock"))
        );
        assert_eq!(
            m.path_deps.get("mylib"),
            Some(&PathBuf::from("/proj/../mylib"))
        );
    }
}
