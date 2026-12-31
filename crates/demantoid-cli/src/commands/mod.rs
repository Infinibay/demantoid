pub(crate) mod audit;
pub(crate) mod bench;
pub(crate) mod build;
pub(crate) mod check;
pub(crate) mod deps;
pub(crate) mod doc;
pub(crate) mod fix;
pub(crate) mod fmt;
pub(crate) mod init;
pub(crate) mod inspect;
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

    #[test]
    fn audit_check_caps_and_verify_audit_specs_cli() {
        let dir = std::env::temp_dir().join(format!(
            "dm_caps_and_spec_audit_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);

        // 1. Capability enforcement: root with Unsafe fails `--allow-caps=Fs` and passes `--allow-caps=Unsafe,Ffi`
        let unsafe_file = dir.join("uses_trusted.dm");
        std::fs::write(
            &unsafe_file,
            "module UsesTrusted\npub trusted def f(p: RawPtr) -> Bool\n  Ffi.null?(p)\nend\n",
        )
        .unwrap();
        assert_eq!(
            cmd_audit(
                &to_strings(&["--allow-caps=Fs", unsafe_file.to_str().unwrap()]),
                None
            ),
            ExitCode::FAILURE
        );
        assert_eq!(
            cmd_audit(
                &to_strings(&["--allow-caps=Unsafe,Ffi", unsafe_file.to_str().unwrap()]),
                None
            ),
            ExitCode::SUCCESS
        );

        // 2. Contract integrity audit (`--audit-specs`): fails on vacuous `requires`, passes on sound spec
        let vac_file = dir.join("vacuous.dm");
        std::fs::write(
            &vac_file,
            "module Vac\nverified total def bad(x: Int64) -> r: Int64\n  requires x > 5 && x < 2\n  ensures r == 0\n  0\nend\n",
        )
        .unwrap();
        assert_eq!(
            cmd_verify(&to_strings(&["--audit-specs", vac_file.to_str().unwrap()]), None),
            ExitCode::FAILURE
        );

        let ok_file = dir.join("ok_spec.dm");
        std::fs::write(
            &ok_file,
            "module OkSpec\nverified total def inc(x: Int64) -> r: Int64\n  requires x >= 0 && x < 100\n  ensures r == x + 1\n  x + 1\nend\n",
        )
        .unwrap();
        assert_eq!(
            cmd_verify(&to_strings(&["--audit-specs", ok_file.to_str().unwrap()]), None),
            ExitCode::SUCCESS
        );

        // 3. DM-07: `dm verify --all-modules` catches invalid proofs in imported project modules,
        // while default `dm verify` preserves single-file behavior, and valid imported modules pass.
        let bad_helper = dir.join("bad_helper.dm");
        std::fs::write(
            &bad_helper,
            "module BadHelper\npub verified total def broken(x: Int64) -> r: Int64\n  requires x >= 0\n  ensures r > x\n  x\nend\n",
        )
        .unwrap();
        let root_importing_bad = dir.join("root_bad.dm");
        std::fs::write(
            &root_importing_bad,
            "module RootBad\nimport bad_helper\nverified total def ok_root(n: Int64) -> r: Int64\n  requires n >= 0 && n < 100\n  ensures r == n + 1\n  n + 1\nend\n",
        )
        .unwrap();
        // Default single-file mode only proves RootBad's obligations
        assert_eq!(
            cmd_verify(&to_strings(&[root_importing_bad.to_str().unwrap()]), None),
            ExitCode::SUCCESS
        );
        // `--all-modules` MUST prove BadHelper::broken and fail!
        assert_eq!(
            cmd_verify(
                &to_strings(&["--all-modules", root_importing_bad.to_str().unwrap()]),
                None
            ),
            ExitCode::FAILURE
        );

        let good_helper = dir.join("good_helper.dm");
        std::fs::write(
            &good_helper,
            "module GoodHelper\npub verified total def inc_ok(x: Int64) -> r: Int64\n  requires x >= 0 && x < 100\n  ensures r == x + 1\n  x + 1\nend\n",
        )
        .unwrap();
        let root_importing_good = dir.join("root_good.dm");
        std::fs::write(
            &root_importing_good,
            "module RootGood\nimport good_helper\nverified total def call_ok(n: Int64) -> r: Int64\n  requires n >= 0 && n < 50\n  ensures r == n + 1\n  good_helper.inc_ok(n)\nend\n",
        )
        .unwrap();
        assert_eq!(
            cmd_verify(
                &to_strings(&["--all-modules", root_importing_good.to_str().unwrap()]),
                None
            ),
            ExitCode::SUCCESS
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
