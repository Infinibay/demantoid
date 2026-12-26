pub(crate) mod audit;
pub(crate) mod bench;
pub(crate) mod build;
pub(crate) mod check;
pub(crate) mod deps;
pub(crate) mod doc;
pub(crate) mod fix;
pub(crate) mod fmt;
pub(crate) mod init;
pub(crate) mod parse;
pub(crate) mod repl;
pub(crate) mod run;
pub(crate) mod test;
pub(crate) mod verify;

use std::path::PathBuf;
use std::process::ExitCode;

pub(crate) fn cmd_lsp(std_root: Option<PathBuf>) -> ExitCode {
    match demantoid_lsp::run_stdio_server(std_root) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("error: LSP server failed: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use super::audit::cmd_audit;
    use super::init::cmd_init;
    use super::verify::cmd_verify;

    fn to_strings(slice: &[&str]) -> Vec<String> {
        slice.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reject_unknown_flags_in_audit_verify_init() {
        assert_eq!(cmd_audit(&to_strings(&["--unknown", "foo.dm"]), None), ExitCode::FAILURE);
        assert_eq!(cmd_verify(&to_strings(&["foo.dm", "--lock-specs"]), None), ExitCode::FAILURE);
        assert_eq!(cmd_init(&to_strings(&["--unknown-flag"])), ExitCode::FAILURE);
        assert_eq!(cmd_init(&to_strings(&["dir1", "dir2"])), ExitCode::FAILURE);
    }

    #[test]
    fn audit_strict_ffi_fails_on_pub_raw_ptr_and_passes_on_trusted_def() {
        let dir = std::env::temp_dir().join(format!(
            "dm_audit_strict_ffi_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let bad = dir.join("bad_raw.dm");
        std::fs::write(
            &bad,
            "module BadRaw\npub def expose(p: RawPtr) -> Bool\n  Ffi.null?(p)\nend\n",
        )
        .unwrap();
        assert_eq!(
            cmd_audit(&to_strings(&["--strict-ffi", bad.to_str().unwrap()]), None),
            ExitCode::FAILURE
        );

        let good = dir.join("good_raw.dm");
        std::fs::write(
            &good,
            "module GoodRaw\npub trusted def expose(p: RawPtr) -> Bool\n  Ffi.null?(p)\nend\n",
        )
        .unwrap();
        assert_eq!(
            cmd_audit(&to_strings(&["--strict-ffi", good.to_str().unwrap()]), None),
            ExitCode::SUCCESS
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
