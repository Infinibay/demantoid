mod args;
mod cache;
mod commands;
mod manifest;
mod util;

use std::env;
use std::process::ExitCode;

use demantoid_codegen_llvm::resolve_rust_runtime_lib;

use commands::audit::cmd_audit;
use commands::bench::cmd_bench;
use commands::build::cmd_build;
use commands::check::cmd_check;
use commands::cmd_lsp;
use commands::deps::{cmd_add, cmd_update};
use commands::doc::cmd_doc;
use commands::fix::cmd_fix;
use commands::fmt::cmd_fmt;
use commands::init::cmd_init;
use commands::inspect::cmd_inspect;
use commands::parse::cmd_parse;
use commands::repl::cmd_repl;
use commands::run::cmd_run;
use commands::test::cmd_test;
use commands::verify::cmd_verify;
use util::find_project_subdir;

fn main() -> ExitCode {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let mut args: Vec<String> = Vec::with_capacity(raw_args.len());
    let mut i = 0;
    let mut passthrough = false;
    while i < raw_args.len() {
        let a = &raw_args[i];
        if a == "--" {
            passthrough = true;
            args.push(a.clone());
            i += 1;
            continue;
        }
        if !passthrough {
            if let Some(val) = a.strip_prefix("--color=") {
                match parse_color_choice(val) {
                    Some(c) => util::set_color_choice(c),
                    None => {
                        util::cli_error(
                            "C0001",
                            &format!("invalid `--color` value `{val}`"),
                            Some("use `--color=auto`, `--color=always`, or `--color=never`"),
                        );
                        return ExitCode::FAILURE;
                    }
                }
                i += 1;
                continue;
            }
            if a == "--color" {
                if i + 1 >= raw_args.len() {
                    util::cli_error(
                        "C0001",
                        "option `--color` requires a value",
                        Some("use `--color auto`, `--color always`, or `--color never`"),
                    );
                    return ExitCode::FAILURE;
                }
                match parse_color_choice(&raw_args[i + 1]) {
                    Some(c) => util::set_color_choice(c),
                    None => {
                        util::cli_error(
                            "C0001",
                            &format!("invalid `--color` value `{}`", raw_args[i + 1]),
                            Some("use `--color auto`, `--color always`, or `--color never`"),
                        );
                        return ExitCode::FAILURE;
                    }
                }
                i += 2;
                continue;
            }
        }
        args.push(a.clone());
        i += 1;
    }
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        print_usage();
        return ExitCode::SUCCESS;
    }
    if matches!(args[0].as_str(), "-V" | "--version") {
        println!("dm {} (Demantoid compiler)", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let std_root = find_project_subdir("std");
    let resolve_rt = || resolve_rust_runtime_lib(std_root.as_deref().and_then(|p| p.parent()));

    match args[0].as_str() {
        "parse" => cmd_parse(&args[1..]),
        "check" => cmd_check(&args[1..], std_root.as_deref()),
        "verify" => cmd_verify(&args[1..], std_root.as_deref()),
        "audit" => cmd_audit(&args[1..], std_root.as_deref()),
        "inspect" => cmd_inspect(&args[1..]),
        "build" => {
            let rt_path = resolve_rt();
            cmd_build(&args[1..], std_root.as_deref(), rt_path.as_deref())
        }
        "run" => {
            let rt_path = resolve_rt();
            cmd_run(&args[1..], std_root.as_deref(), rt_path.as_deref())
        }
        "bench" => {
            let rt_path = resolve_rt();
            cmd_bench(&args[1..], std_root.as_deref(), rt_path.as_deref())
        }
        "fmt" => cmd_fmt(&args[1..]),
        "fix" => cmd_fix(&args[1..], std_root.as_deref()),
        "doc" => cmd_doc(&args[1..]),
        "repl" => {
            let rt_path = resolve_rt();
            cmd_repl(std_root.as_deref(), rt_path.as_deref())
        }
        "init" => cmd_init(&args[1..]),
        "add" => cmd_add(&args[1..]),
        "update" => cmd_update(&args[1..]),
        "test" => {
            let rt_path = resolve_rt();
            cmd_test(&args[1..], std_root.as_deref(), rt_path.as_deref())
        }
        "cache" => cache::cmd_cache(&args[1..]),
        "lsp" => cmd_lsp(std_root),
        other => {
            let help = match util::suggest_subcommand(other) {
                Some(suggestion) => format!(
                    "did you mean `dm {suggestion}`? Run `dm --help` to see all subcommands"
                ),
                None => "run `dm --help` to see all available subcommands".to_string(),
            };
            util::cli_error("C0001", &format!("unknown subcommand `{other}`"), Some(&help));
            ExitCode::FAILURE
        }
    }
}

fn print_usage() {
    println!(
        "Demantoid compiler (dm) v{} — Ruby ergonomics · MVS zero-GC · LLVM · Native Formal Verifier",
        env!("CARGO_PKG_VERSION")
    );
    println!();
    println!("Usage:");
    println!("  dm parse  <file.dm>...                      Lex & parse and report AST summary");
    println!("  dm check  <file.dm>... [--target <triple|arch|os>] [--os <linux|macos|windows|freebsd|wasi>] [--test] [--bench[=<name>]]");
    println!("                                              Typecheck + MVS/View/Trait/no_alloc + #[cfg] checks");
    println!("  dm verify <file.dm> [--target <triple|arch|os>] [--os <os>] [--test] [--bench[=<name>]] [--emit-cert <dir>]");
    println!("                      [--suggest] [--audit-specs] [--all-modules] [--lock-specs <f>] [--check-lock <f>]");
    println!("                                              Prove verified/total contracts via native Demantoid verifier");
    println!("  dm build  <file.dm> [-o <out>] [--target <triple|arch|os>] [--os <linux|macos|windows|freebsd|wasi>] [--test] [--bench[=<name>]]");
    println!("                      [-O0|-O1|-O2|-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--verified] [--retain-guards]");
    println!("                      [--cpu <cpu>] [--features <+f1,+f2,...>] [--lto none|thin|full]");
    println!("                      [--fast-math] [--auto-parallel | --no-auto-parallel]");
    println!("                      [--par-threshold <n>] [--runtime-contracts | --no-runtime-contracts] [--opt-report]");
    println!("                      [--emit-llvm <f.ll>] [--emit-llvm-unopt <f.ll>]");
    println!("                      [--emit-bc <f.bc>] [--emit-asm <f.s>]");
    println!("                      [--pgo-gen | --pgo-use <profile>] [--emit-relocs] [--rt-lto]");
    println!("                      [-l <lib>] [-L <dir>] [--c-src <file.c>]");
    println!("                                              Compile to native binary/object via LLVM 23 (default -O2)");
    println!("  dm run    <file.dm> [--test] [--bench[=<name>]] [-O0|-O1|-O2|-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--verified]");
    println!("                      [--cpu <cpu>] [--features <+f1,+f2,...>] [--lto none|thin|full]");
    println!("                      [--fast-math] [--auto-parallel | --no-auto-parallel]");
    println!("                      [--par-threshold <n>] [--runtime-contracts | --no-runtime-contracts] [--opt-report]");
    println!("                      [--emit-llvm <f.ll>] [--emit-llvm-unopt <f.ll>]");
    println!("                      [--emit-bc <f.bc>] [--emit-asm <f.s>]");
    println!("                      [-l <lib>] [-L <dir>] [--c-src <file.c>] [-- <args>...]");
    println!("                                              Compile & execute natively (default -O1)");
    println!("  dm bench  <file.dm> [--name <bench> | --filter <bench>] [--levels <O0,O1,O2,O3,Ofast>] [--runs <k>] [--cpu <cpu>]");
    println!("                      [--verified] [--runtime-contracts | --no-runtime-contracts] [--opt-report]");
    println!("                      [-l <lib>] [-L <dir>] [--c-src <file.c>] [-- <args>...]");
    println!("                                              Parallel multi-tier compile & sequential runtime benchmark with #[cfg(bench)]");
    println!("  dm audit  <file.dm> [--target <triple|arch|os>] [--os <os>] [--test] [--bench[=<name>]] [--strict-ffi] [--check-caps] [--allow-caps <list>] [--json]");
    println!("                                              Audit TCB (trusted / extern_spec / capabilities / hash)");
    println!("  dm fmt    <file.dm>... [--check]            Format `.dm` files (canonical 2-space style)");
    println!("  dm fix    <file.dm>... [--dry-run]          Apply deterministic FixIt suggestions automatically");
    println!("  dm doc    <file.dm|dir> [--out <dir>]       Generate Markdown docs from `#` comments & contracts");
    println!("  dm repl                                     Start interactive Demantoid REPL");
    println!("  dm init   <dir>                             Scaffold a new Demantoid project");
    println!("  dm test   [path] [--watch|--online|-w] [--filter <substr>] [-O0..-O3|-Os|-Oz|-Ofast]");
    println!("                                              Discover & run `*_test.dm` / `*_spec.dm` suites natively (or watch continuously on save)");
    println!("  dm cache  <status|verify [--repair]|gc [--max-mb N]|clean> [--dir <path>]");
    println!("                                              Inspect, verify, prune, or clean the versioned incremental build cache");
    println!("  dm lsp                                      Start the stdio JSON-RPC 2.0 Language Server");
    println!("  dm --version | -V                           Print compiler version");
    println!("  Global options: --color=auto|always|never");
}

fn parse_color_choice(val: &str) -> Option<util::ColorChoice> {
    match val {
        "auto" => Some(util::ColorChoice::Auto),
        "always" => Some(util::ColorChoice::Always),
        "never" => Some(util::ColorChoice::Never),
        _ => None,
    }
}
