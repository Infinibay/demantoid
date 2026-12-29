//! Project manifest (`demantoid.toml`), lockfile (`demantoid.lock`), SemVer tag resolver,
//! and Git dependency fetcher (`.dm-cache/deps/`).
//!
//! Supported sections:
//! ```toml
//! [package]
//! name = "my_app"
//! version = "0.1.0"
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
//! http_kit = { git = "https://github.com/org/http_kit.git", tag = "v0.2.0" }
//! json_ext = { git = "https://github.com/org/json_ext.git", version = "^1.0.0" }
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GitDepSpec {
    pub(crate) url: String,
    pub(crate) branch: Option<String>,
    pub(crate) tag: Option<String>,
    pub(crate) rev: Option<String>,
    pub(crate) version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProjectManifest {
    pub(crate) root_dir: PathBuf,
    pub(crate) package_name: Option<String>,
    pub(crate) package_version: Option<String>,
    pub(crate) entry: Option<PathBuf>,
    pub(crate) link_libs: Vec<String>,
    pub(crate) link_dirs: Vec<String>,
    pub(crate) c_sources: Vec<PathBuf>,
    pub(crate) verify_gate: bool,
    pub(crate) specs_lock: Option<PathBuf>,
    pub(crate) enforce_pure_deps: bool,
    pub(crate) allowed_caps: BTreeMap<String, Vec<String>>,
    pub(crate) path_deps: BTreeMap<String, PathBuf>,
    pub(crate) git_deps: BTreeMap<String, GitDepSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LockedDep {
    pub(crate) name: String,
    pub(crate) git: String,
    pub(crate) rev: String,
    pub(crate) tag: Option<String>,
    pub(crate) version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Lockfile {
    pub(crate) packages: BTreeMap<String, LockedDep>,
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
                "version" => {
                    if let Some(s) = parse_toml_string(val) {
                        m.package_version = Some(s);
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
            "capabilities" => {
                if key == "enforce_pure_deps" {
                    if val == "true" {
                        m.enforce_pure_deps = true;
                    } else if val == "false" {
                        m.enforce_pure_deps = false;
                    }
                } else {
                    m.allowed_caps
                        .insert(key.to_string(), parse_toml_string_array(val));
                }
            }
            "dependencies" => {
                if let Some(git_spec) = parse_git_dep(val) {
                    m.git_deps.insert(key.to_string(), git_spec);
                } else if let Some(path_str) = parse_dep_path(val) {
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

// ==================== Lockfile (`demantoid.lock`) ====================

pub(crate) fn read_lockfile(root_dir: &Path) -> Lockfile {
    let lock_path = root_dir.join("demantoid.lock");
    let Ok(src) = fs::read_to_string(&lock_path) else {
        return Lockfile::default();
    };
    let mut lf = Lockfile::default();
    let mut cur_name: Option<String> = None;
    let mut cur_git: Option<String> = None;
    let mut cur_rev: Option<String> = None;
    let mut cur_tag: Option<String> = None;
    let mut cur_ver: Option<String> = None;

    let flush = |lf: &mut Lockfile,
                 n: &mut Option<String>,
                 g: &mut Option<String>,
                 r: &mut Option<String>,
                 t: &mut Option<String>,
                 v: &mut Option<String>| {
        if let (Some(name), Some(git), Some(rev)) = (n.take(), g.take(), r.take()) {
            lf.packages.insert(
                name.clone(),
                LockedDep {
                    name,
                    git,
                    rev,
                    tag: t.take(),
                    version: v.take(),
                },
            );
        } else {
            *n = None;
            *g = None;
            *r = None;
            *t = None;
            *v = None;
        }
    };

    for raw_line in src.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line == "[[package]]" {
            flush(
                &mut lf,
                &mut cur_name,
                &mut cur_git,
                &mut cur_rev,
                &mut cur_tag,
                &mut cur_ver,
            );
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            if let Some(s) = parse_toml_string(v) {
                match key {
                    "name" => cur_name = Some(s),
                    "git" => cur_git = Some(s),
                    "rev" => cur_rev = Some(s),
                    "tag" => cur_tag = Some(s),
                    "version" => cur_ver = Some(s),
                    _ => {}
                }
            }
        }
    }
    flush(
        &mut lf,
        &mut cur_name,
        &mut cur_git,
        &mut cur_rev,
        &mut cur_tag,
        &mut cur_ver,
    );
    lf
}

pub(crate) fn write_lockfile(root_dir: &Path, lf: &Lockfile) -> Result<(), String> {
    let mut out = String::from("# Auto-generated by `dm` — do not edit manually.\nversion = 1\n");
    for pkg in lf.packages.values() {
        out.push_str("\n[[package]]\n");
        out.push_str(&format!("name = \"{}\"\n", pkg.name));
        out.push_str(&format!("git = \"{}\"\n", pkg.git));
        out.push_str(&format!("rev = \"{}\"\n", pkg.rev));
        if let Some(ref tag) = pkg.tag {
            out.push_str(&format!("tag = \"{tag}\"\n"));
        }
        if let Some(ref ver) = pkg.version {
            out.push_str(&format!("version = \"{ver}\"\n"));
        }
    }
    let lock_path = root_dir.join("demantoid.lock");
    fs::write(&lock_path, out)
        .map_err(|e| format!("failed to write `{}`: {e}", lock_path.display()))
}

// ==================== SemVer Parsing & Git Resolution ====================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SemVer {
    pub(crate) major: u64,
    pub(crate) minor: u64,
    pub(crate) patch: u64,
}

pub(crate) fn parse_semver(raw: &str) -> Option<SemVer> {
    let s = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    // Strip optional pre-release/build metadata for core version comparison
    let core = s.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().and_then(|p| p.parse::<u64>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse::<u64>().ok()).unwrap_or(0);
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
    })
}

pub(crate) fn semver_matches(req: &str, ver: SemVer) -> bool {
    let r = req.trim();
    if r == "*" {
        return true;
    }
    if let Some(rest) = r.strip_prefix('^') {
        let Some(base) = parse_semver(rest) else {
            return false;
        };
        if ver < base {
            return false;
        }
        if base.major > 0 {
            ver.major == base.major
        } else if base.minor > 0 {
            ver.major == 0 && ver.minor == base.minor
        } else {
            ver.major == 0 && ver.minor == 0 && ver.patch == base.patch
        }
    } else if let Some(rest) = r.strip_prefix('~') {
        let Some(base) = parse_semver(rest) else {
            return false;
        };
        ver >= base && ver.major == base.major && ver.minor == base.minor
    } else if let Some(rest) = r.strip_prefix(">=") {
        parse_semver(rest).is_some_and(|base| ver >= base)
    } else if let Some(rest) = r.strip_prefix("<=") {
        parse_semver(rest).is_some_and(|base| ver <= base)
    } else if let Some(rest) = r.strip_prefix('>') {
        parse_semver(rest).is_some_and(|base| ver > base)
    } else if let Some(rest) = r.strip_prefix('<') {
        parse_semver(rest).is_some_and(|base| ver < base)
    } else if let Some(rest) = r.strip_prefix('=') {
        parse_semver(rest).is_some_and(|base| ver == base)
    } else {
        parse_semver(r).is_some_and(|base| ver == base)
    }
}

fn git_ls_remote(url: &str, args: &[&str]) -> Result<Vec<(String, String)>, String> {
    let out = Command::new("git")
        .arg("ls-remote")
        .args(args)
        .arg(url)
        .output()
        .map_err(|e| format!("failed to run `git ls-remote {url}`: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("`git ls-remote {url}` failed: {}", err.trim()));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut pairs = Vec::new();
    for line in stdout.lines() {
        let mut it = line.split_whitespace();
        if let (Some(sha), Some(refname)) = (it.next(), it.next()) {
            pairs.push((sha.to_string(), refname.to_string()));
        }
    }
    Ok(pairs)
}

fn resolve_git_ref(spec: &GitDepSpec) -> Result<(String, Option<String>, Option<String>), String> {
    if let Some(ref rev) = spec.rev {
        return Ok((rev.clone(), spec.tag.clone(), spec.version.clone()));
    }
    if let Some(ref tag) = spec.tag {
        let refs = git_ls_remote(&spec.url, &["--tags"])?;
        // Prefer peeled annotated tag `refs/tags/<tag>^{}` if present
        let peeled = format!("refs/tags/{tag}^{{}}");
        let direct = format!("refs/tags/{tag}");
        if let Some((sha, _)) = refs.iter().find(|(_, r)| r == &peeled) {
            return Ok((sha.clone(), Some(tag.clone()), spec.version.clone()));
        }
        if let Some((sha, _)) = refs.iter().find(|(_, r)| r == &direct) {
            return Ok((sha.clone(), Some(tag.clone()), spec.version.clone()));
        }
        return Err(format!("tag `{tag}` not found in `{}`", spec.url));
    }
    if let Some(ref ver_req) = spec.version {
        let refs = git_ls_remote(&spec.url, &["--tags"])?;
        let mut best: Option<(SemVer, String, String)> = None;
        for (sha, refname) in &refs {
            let Some(tag_raw) = refname.strip_prefix("refs/tags/") else {
                continue;
            };
            let is_peeled = tag_raw.ends_with("^{}");
            let tag_name = tag_raw.strip_suffix("^{}").unwrap_or(tag_raw);
            let Some(sv) = parse_semver(tag_name) else {
                continue;
            };
            if semver_matches(ver_req, sv) {
                let replace = match &best {
                    None => true,
                    Some((prev_sv, prev_tag, _)) => {
                        sv > *prev_sv || (sv == *prev_sv && prev_tag == tag_name && is_peeled)
                    }
                };
                if replace {
                    best = Some((sv, tag_name.to_string(), sha.clone()));
                }
            }
        }
        if let Some((sv, tag_name, sha)) = best {
            return Ok((
                sha,
                Some(tag_name),
                Some(format!("{}.{}.{}", sv.major, sv.minor, sv.patch)),
            ));
        }
        return Err(format!(
            "no git tag matching version `{ver_req}` found in `{}`",
            spec.url
        ));
    }
    if let Some(ref branch) = spec.branch {
        let refs = git_ls_remote(&spec.url, &["--heads"])?;
        let target = format!("refs/heads/{branch}");
        if let Some((sha, _)) = refs.iter().find(|(_, r)| r == &target) {
            return Ok((sha.clone(), None, None));
        }
        return Err(format!("branch `{branch}` not found in `{}`", spec.url));
    }
    let refs = git_ls_remote(&spec.url, &["HEAD"])?;
    if let Some((sha, _)) = refs.first() {
        return Ok((sha.clone(), None, None));
    }
    Err(format!("could not resolve HEAD for `{}`", spec.url))
}

fn fetch_git_checkout(deps_dir: &Path, name: &str, url: &str, rev: &str) -> Result<PathBuf, String> {
    let short = &rev[..rev.len().min(12)];
    let dest = deps_dir.join(format!("{name}-{short}"));
    if dest.is_dir() && dest.join(".git").exists() {
        return Ok(dest);
    }
    fs::create_dir_all(deps_dir)
        .map_err(|e| format!("failed to create `{}`: {e}", deps_dir.display()))?;
    if dest.exists() {
        let _ = fs::remove_dir_all(&dest);
    }
    let clone_out = Command::new("git")
        .args(["clone", "--quiet", url])
        .arg(&dest)
        .output()
        .map_err(|e| format!("failed to run `git clone {url}`: {e}"))?;
    if !clone_out.status.success() {
        let err = String::from_utf8_lossy(&clone_out.stderr);
        return Err(format!("`git clone {url}` failed: {}", err.trim()));
    }
    let co_out = Command::new("git")
        .args(["checkout", "--quiet", "--detach", rev])
        .current_dir(&dest)
        .output()
        .map_err(|e| format!("failed to run `git checkout {rev}`: {e}"))?;
    if !co_out.status.success() {
        let err = String::from_utf8_lossy(&co_out.stderr);
        return Err(format!("`git checkout {rev}` failed: {}", err.trim()));
    }
    Ok(dest)
}

/// Ensures all Git dependencies in `manifest` are fetched into `.dm-cache/deps/` and locked
/// in `demantoid.lock`. When `force_update` is false, already-locked & present checkouts are reused.
pub(crate) fn ensure_git_deps(
    manifest: &ProjectManifest,
    force_update: bool,
) -> Result<Lockfile, String> {
    if manifest.git_deps.is_empty() {
        return Ok(read_lockfile(&manifest.root_dir));
    }
    let mut lock = read_lockfile(&manifest.root_dir);
    let deps_dir = manifest.root_dir.join(".dm-cache").join("deps");
    let mut changed = false;

    for (name, spec) in &manifest.git_deps {
        if !force_update {
            if let Some(existing) = lock.packages.get(name) {
                if existing.git == spec.url {
                    let short = &existing.rev[..existing.rev.len().min(12)];
                    let checkout = deps_dir.join(format!("{name}-{short}"));
                    if checkout.is_dir() {
                        continue;
                    }
                    // Locked rev exists in demantoid.lock but cache dir missing -> fetch exact locked rev
                    fetch_git_checkout(&deps_dir, name, &existing.git, &existing.rev)?;
                    continue;
                }
            }
        }
        let (rev, tag, ver) = resolve_git_ref(spec)?;
        fetch_git_checkout(&deps_dir, name, &spec.url, &rev)?;
        lock.packages.insert(
            name.clone(),
            LockedDep {
                name: name.clone(),
                git: spec.url.clone(),
                rev,
                tag,
                version: ver,
            },
        );
        changed = true;
    }

    if changed || !manifest.root_dir.join("demantoid.lock").is_file() {
        write_lockfile(&manifest.root_dir, &lock)?;
    }
    Ok(lock)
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

fn parse_git_dep(val: &str) -> Option<GitDepSpec> {
    let t = val.trim();
    if !(t.starts_with('{') && t.ends_with('}')) {
        return None;
    }
    let mut spec = GitDepSpec::default();
    let mut has_git = false;
    for pair in t[1..t.len() - 1].split(',') {
        if let Some((k, v)) = pair.split_once('=') {
            let key = k.trim();
            if let Some(s) = parse_toml_string(v) {
                match key {
                    "git" => {
                        spec.url = s;
                        has_git = true;
                    }
                    "branch" => spec.branch = Some(s),
                    "tag" => spec.tag = Some(s),
                    "rev" => spec.rev = Some(s),
                    "version" => spec.version = Some(s),
                    _ => {}
                }
            }
        }
    }
    if has_git {
        Some(spec)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_and_git_demantoid_toml() {
        let src = r#"
[package]
name = "demo_app"
version = "0.3.0"
entry = "src/app.dm"

[link]
libs = ["sqlite3", "z"]
dirs = ["/opt/lib"]
c_sources = ["c/shim.c"]

[verify]
verify_gate = true
specs_lock = "specs/specs.lock"

[capabilities]
enforce_pure_deps = true
netkit = ["Net"]

[dependencies]
mylib = { path = "../mylib" }
netkit = { git = "https://example.com/netkit.git", version = "^1.2.0" }
"#;
        let root = Path::new("/tmp/proj");
        let m = parse_manifest(src, root);
        assert_eq!(m.package_name.as_deref(), Some("demo_app"));
        assert_eq!(m.package_version.as_deref(), Some("0.3.0"));
        assert_eq!(m.resolved_entry(), root.join("src/app.dm"));
        assert_eq!(m.link_libs, vec!["sqlite3", "z"]);
        assert_eq!(m.link_dirs, vec!["/opt/lib"]);
        assert_eq!(m.resolved_c_sources(), vec![root.join("c/shim.c")]);
        assert!(m.verify_gate);
        assert!(m.enforce_pure_deps);
        assert_eq!(m.allowed_caps.get("netkit"), Some(&vec!["Net".to_string()]));
        assert_eq!(m.resolved_specs_lock(), Some(root.join("specs/specs.lock")));
        assert_eq!(
            m.path_deps.get("mylib"),
            Some(&root.join("../mylib"))
        );
        let gd = m.git_deps.get("netkit").expect("git dep parsed");
        assert_eq!(gd.url, "https://example.com/netkit.git");
        assert_eq!(gd.version.as_deref(), Some("^1.2.0"));
    }

    #[test]
    fn semver_matching_rules() {
        let v123 = parse_semver("v1.2.3").unwrap();
        let v150 = parse_semver("1.5.0").unwrap();
        let v200 = parse_semver("2.0.0").unwrap();
        assert!(semver_matches("^1.2.0", v123));
        assert!(semver_matches("^1.2.0", v150));
        assert!(!semver_matches("^1.2.0", v200));
        assert!(semver_matches("~1.2.0", v123));
        assert!(!semver_matches("~1.2.0", v150));
        assert!(semver_matches(">=1.2.3", v123));
        assert!(semver_matches("*", v200));
    }
}
