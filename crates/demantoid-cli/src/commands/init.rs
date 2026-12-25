use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::util::cli_error;

// ============================================================================
// `dm init <dir>` — Project Scaffolder
// ============================================================================

fn escape_dm_and_toml_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn cmd_init(args: &[String]) -> ExitCode {
    let mut dir_arg: Option<&str> = None;
    let mut force = false;
    for a in args {
        if a == "--force" {
            force = true;
            continue;
        }
        if a.starts_with('-') {
            eprintln!("error: unknown option `{a}`");
            return ExitCode::FAILURE;
        }
        if dir_arg.is_some() {
            eprintln!("error: `dm init` accepts only a single target directory");
            return ExitCode::FAILURE;
        }
        dir_arg = Some(a.as_str());
    }
    let Some(dir_arg) = dir_arg else {
        cli_error(
            "C0002",
            "`dm init` requires a target directory",
            Some("usage: `dm init <dir> [--force]`"),
        );
        return ExitCode::FAILURE;
    };
    let root = PathBuf::from(dir_arg);
    let pkg_name = root
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && *s != ".")
        .unwrap_or("demantoid_app");
    let pkg_escaped = escape_dm_and_toml_str(pkg_name);
    let mod_name = to_pascal_case(pkg_name);

    let dirs = [
        root.clone(),
        root.join("src"),
        root.join("tests"),
        root.join("specs"),
    ];
    for d in &dirs {
        if let Err(e) = fs::create_dir_all(d) {
            eprintln!("error: cannot create directory `{}`: {e}", d.display());
            return ExitCode::FAILURE;
        }
    }

    let toml_content = format!(
        "[package]\nname = \"{pkg_escaped}\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n[verify]\nverify_gate = true\nspecs_lock = \"specs/specs.lock\"\n"
    );
    let main_dm = format!(
        "# {mod_name} — Demantoid Application\nmodule {mod_name}\nimport std.math\n\nverified total def clamp_score(x: Int64) -> res: Int64\n  ensures res >= 0 && res <= 100\n\n  clamp_i64(x, 0, 100)\nend\n\ndef main -> Int64\n  score = clamp_score(120)\n  puts \"Hello from {pkg_escaped}! score=#{{score}}\"\n  0\nend\n"
    );
    let test_dm = format!(
        "# Specs for {mod_name}\nmodule {mod_name}Test\nimport std.math\nimport std.test\n\ndescribe \"{mod_name}\" do\n  it \"clamps and compares integers cleanly\" do\n    expect(abs_i64(-42)).to_eq(42)\n    expect(clamp_i64(150, 0, 100)).to_eq(100)\n    expect(min_i64(7, 3)).to_eq(3)\n    expect(max_i64(7, 3)).to_eq(7)\n  end\nend\n"
    );

    let files = [
        (root.join("demantoid.toml"), toml_content),
        (root.join("src/main.dm"), main_dm),
        (root.join("tests/main_test.dm"), test_dm),
        (root.join("specs/.keep"), String::new()),
    ];

    if !force {
        for (path, _) in &files {
            if path.exists() {
                cli_error(
                    "C0009",
                    &format!("`{}` already exists (pass `--force` to overwrite)", path.display()),
                    Some(&format!("re-run with `dm init {dir_arg} --force` to overwrite existing scaffold files")),
                );
                return ExitCode::FAILURE;
            }
        }
    }

    for (path, content) in &files {
        if let Err(e) = fs::write(path, content) {
            eprintln!("error: cannot write `{}`: {e}", path.display());
            return ExitCode::FAILURE;
        }
        println!("CREATED {}", path.display());
    }

    println!("Initialized Demantoid project `{pkg_name}` in {}", root.display());
    ExitCode::SUCCESS
}

fn to_pascal_case(s: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'M');
    }
    out
}
