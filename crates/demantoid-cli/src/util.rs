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

pub(crate) fn cli_error(code: &str, msg: &str, help: Option<&str>) {
    eprintln!("error[{code}]: {msg}");
    if let Some(h) = help {
        eprintln!("  = help: {h}");
    }
}

pub(crate) fn suggest_subcommand(unknown: &str) -> Option<&'static str> {
    const SUBCOMMANDS: &[&str] = &[
        "parse", "check", "verify", "audit", "build", "run", "bench", "fmt", "init", "test", "lsp",
    ];
    let mut best: Option<(&'static str, usize)> = None;
    for &cand in SUBCOMMANDS {
        let d = edit_distance(unknown, cand);
        if d <= 2 && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((cand, d));
        }
    }
    best.map(|(s, _)| s)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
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
            let header = match d.code.as_deref() {
                Some(code) => format!("error[{code}]"),
                None => "error".to_string(),
            };
            if let Some(ref f) = d.file {
                eprintln!("{header} in {}: {}", f.display(), d.message);
            } else {
                eprintln!("{header}: {}", d.message);
            }
            for note in &d.notes {
                eprintln!("  = note: {note}");
            }
            for help in &d.helps {
                eprintln!("  = help: {help}");
            }
        } else {
            eprintln!("{}", d.render(eff_path, eff_src));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggest_subcommand_matches_close_typos() {
        assert_eq!(suggest_subcommand("biuld"), Some("build"));
        assert_eq!(suggest_subcommand("chek"), Some("check"));
        assert_eq!(suggest_subcommand("verfy"), Some("verify"));
        assert_eq!(suggest_subcommand("aduit"), Some("audit"));
        assert_eq!(suggest_subcommand("completely_unrelated"), None);
    }
}
