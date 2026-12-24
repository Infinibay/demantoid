use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use demantoid_typeck::check_str;

use crate::*;

pub(super) static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

pub(super) fn compile_and_run_v02(src: &str, opts: CodegenOptions) -> String {
    let checked = check_str(src).unwrap_or_else(|errs| {
        let rendered: Vec<_> = errs.iter().map(|e| e.render("test.dm", src)).collect();
        panic!("typecheck failed:\n{}", rendered.join("\n\n"));
    });
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    let bin_path = std::env::temp_dir().join(format!(
        "dm_v02_bin_{}_{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
        .unwrap_or_else(|e| panic!("native compile failed: {e:?}"));
    let run = Command::new(&bin_path).output().expect("execute binary");
    let _ = std::fs::remove_file(&bin_path);
    assert!(
        run.status.success(),
        "binary exited with {:?}\nstdout:\n{}\nstderr:\n{}",
        run.status.code(),
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8_lossy(&run.stdout).trim().to_string()
}


mod core_and_v02;
mod opt_and_sugar;
mod perf_waves;
mod regressions_a;
mod regressions_b;
