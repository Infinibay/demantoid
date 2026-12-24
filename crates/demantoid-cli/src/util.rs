use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

use demantoid_ast::Diagnostic;

static CLI_TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

pub(crate) struct CliTempFile(pub(crate) PathBuf);

impl Drop for CliTempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(crate) fn make_unique_temp_bin(prefix: &str) -> PathBuf {
    let seq = CLI_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let ext = if cfg!(windows) { ".exe" } else { "" };
    std::env::temp_dir().join(format!(
        "{prefix}_{}_{}_{}{ext}",
        std::process::id(),
        seq,
        ts
    ))
}

pub(crate) fn nonzero_exit_code(code: Option<i32>) -> ExitCode {
    let raw = code.unwrap_or(1);
    let byte = (raw & 0xFF) as u8;
    ExitCode::from(if byte == 0 { 1 } else { byte })
}

fn is_valid_project_subdir(name: &str, candidate: &Path) -> bool {
    if !candidate.is_dir() {
        return false;
    }
    if name == "std" {
        candidate.join("prelude.dm").is_file()
    } else {
        true
    }
}

pub(crate) fn find_project_subdir(name: &str) -> Option<PathBuf> {
    if name == "std" {
        if let Ok(env_root) = env::var("DM_STD_ROOT") {
            let p = PathBuf::from(env_root);
            if is_valid_project_subdir(name, &p) {
                return Some(p);
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        let mut cur = cwd.as_path();
        loop {
            let candidate = cur.join(name);
            if is_valid_project_subdir(name, &candidate) {
                return Some(candidate);
            }
            match cur.parent() {
                Some(p) => cur = p,
                None => break,
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        let mut cur = exe.parent();
        while let Some(dir) = cur {
            let candidate = dir.join(name);
            if is_valid_project_subdir(name, &candidate) {
                return Some(candidate);
            }
            cur = dir.parent();
        }
    }
    None
}

pub(crate) fn render_errors(path: &str, diags: &[Diagnostic]) {
    let default_src = fs::read_to_string(path).unwrap_or_default();
    for d in diags {
        let (eff_path_owned, eff_src_owned);
        let (eff_path, eff_src): (&str, &str) = if let Some(ref f) = d.file {
            eff_path_owned = f.to_string_lossy().into_owned();
            eff_src_owned = fs::read_to_string(f).unwrap_or_default();
            (&eff_path_owned, &eff_src_owned)
        } else {
            (path, &default_src)
        };
        if eff_src.is_empty() || (d.span.start == 0 && d.span.end == 0) {
            if let Some(ref f) = d.file {
                eprintln!("error in {}: {}", f.display(), d.message);
            } else {
                eprintln!("error: {}", d.message);
            }
        } else {
            eprintln!("{}", d.render(eff_path, eff_src));
        }
    }
}
