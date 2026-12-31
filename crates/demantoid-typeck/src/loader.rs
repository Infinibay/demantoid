use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use demantoid_ast::*;
use demantoid_parser::parse_str;

use crate::{Checker, CheckedProgram};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ParsedAstCacheKey {
    canon_path: PathBuf,
    file_len: u64,
    mtime_secs: u64,
    mtime_nanos: u32,
    cfg_key: String,
}

static PARSED_AST_CACHE: OnceLock<Mutex<HashMap<ParsedAstCacheKey, Program>>> = OnceLock::new();

fn cfg_cache_key(cfg: &CfgContext) -> String {
    format!(
        "{:?}|{}|{}|{}|{:?}",
        cfg.os,
        cfg.arch,
        cfg.freestanding,
        cfg.test,
        (&cfg.bench, &cfg.bench_name, cfg.no_alloc)
    )
}

fn parse_file_cached(
    file_path: &Path,
    cfg: &CfgContext,
    attach_file_to_diags: bool,
) -> Result<Program, Vec<Diagnostic>> {
    let canon = file_path.canonicalize().unwrap_or_else(|_| file_path.to_path_buf());
    let cache_key = std::fs::metadata(&canon).ok().and_then(|meta| {
        let (secs, nanos) = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| (d.as_secs(), d.subsec_nanos()))?;
        Some(ParsedAstCacheKey {
            canon_path: canon,
            file_len: meta.len(),
            mtime_secs: secs,
            mtime_nanos: nanos,
            cfg_key: cfg_cache_key(cfg),
        })
    });

    if let Some(ref key) = cache_key {
        let cache = PARSED_AST_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(guard) = cache.lock() {
            if let Some(prog) = guard.get(key) {
                return Ok(prog.clone());
            }
        }
    }

    let src = std::fs::read_to_string(file_path).map_err(|e| {
        vec![Diagnostic::new(
            format!("failed to read `{}`: {e}", file_path.display()),
            Span::default(),
        )
        .with_code("T0013")
        .with_label("could not read source file")
        .with_help("verify that the file path exists and has read permissions")]
    })?;
    let mut parsed = parse_str(&src).map_err(|ds| {
        if attach_file_to_diags {
            ds.into_iter().map(|d| d.with_file(file_path)).collect()
        } else {
            ds
        }
    })?;
    filter_cfg(&mut parsed, cfg);

    if let Some(key) = cache_key {
        let cache = PARSED_AST_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut guard) = cache.lock() {
            // Keep memory bounded during long-running watch/LSP sessions
            if guard.len() >= 1024 {
                guard.clear();
            }
            guard.insert(key, parsed.clone());
        }
    }

    Ok(parsed)
}

pub fn load_and_check(
    source_path: &Path,
    std_root: Option<&Path>,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    load_and_check_with_cfg(source_path, std_root, &CfgContext::host())
}

pub fn load_and_check_with_cfg(
    source_path: &Path,
    std_root: Option<&Path>,
    cfg: &CfgContext,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let program = parse_file_cached(source_path, cfg, false)?;

    let mut imported_programs = Vec::new();
    let mut imported_paths = Vec::new();
    let mut imported_is_stdlib = Vec::new();
    let mut imported_local_aliases = Vec::new();
    let mut import_aliases = HashMap::new();
    let mut visited = HashSet::new();
    let mut canon_to_module = HashMap::new();
    let mut used_mod_names = HashSet::new();
    let base_dir = source_path.parent().unwrap_or_else(|| Path::new("."));
    // Seed `visited` with the root file so self-imports or cycles back to root do not
    // load and check the root program twice.
    if let Ok(root_canon) = source_path.canonicalize() {
        visited.insert(root_canon.clone());
        if let Some(ref m) = program.module {
            canon_to_module.insert(root_canon, m.clone());
            used_mod_names.insert(m.clone());
        }
    } else if let Some(ref m) = program.module {
        used_mod_names.insert(m.clone());
    }

    let root_local_aliases = collect_imports(
        &program,
        base_dir,
        std_root,
        cfg,
        true,
        &mut visited,
        &mut canon_to_module,
        &mut used_mod_names,
        &mut imported_programs,
        &mut imported_paths,
        &mut imported_is_stdlib,
        &mut imported_local_aliases,
        &mut import_aliases,
    )?;
    imported_local_aliases.push(root_local_aliases);

    check_with_imports_paths_and_cfg(
        program,
        imported_programs,
        imported_paths,
        imported_is_stdlib,
        Some(imported_local_aliases),
        import_aliases,
        cfg,
    )
}

fn collect_all_directives<'a>(program: &'a Program) -> Vec<&'a Directive> {
    fn walk_items<'a>(items: &'a [Item], out: &mut Vec<&'a Directive>) {
        for item in items {
            if let ItemKind::Module(m) = &item.kind {
                for d in &m.directives {
                    out.push(d);
                }
                walk_items(&m.items, out);
            }
        }
    }
    let mut out: Vec<&'a Directive> = program.directives.iter().collect();
    walk_items(&program.items, &mut out);
    out
}

#[allow(clippy::too_many_arguments)]
fn collect_imports(
    program: &Program,
    base_dir: &Path,
    std_root: Option<&Path>,
    cfg: &CfgContext,
    is_root: bool,
    visited: &mut HashSet<PathBuf>,
    canon_to_module: &mut HashMap<PathBuf, String>,
    used_mod_names: &mut HashSet<String>,
    out: &mut Vec<Program>,
    out_paths: &mut Vec<Option<PathBuf>>,
    out_is_stdlib: &mut Vec<bool>,
    out_local_aliases: &mut Vec<HashMap<String, String>>,
    aliases: &mut HashMap<String, String>,
) -> Result<HashMap<String, String>, Vec<Diagnostic>> {
    let mut local_aliases = HashMap::new();
    for dir in collect_all_directives(program) {
        if let Directive::Import {
            path, alias, span, ..
        } = dir
        {
            let file_path = resolve_import_path(path, base_dir, std_root).ok_or_else(|| {
                vec![Diagnostic::new(
                    format!("cannot resolve import `{}`", path.join(".")),
                    *span,
                )
                .with_code("T0013")
                .with_label("module not found")
                .with_help(format!(
                    "check the module path or ensure `{}.dm` exists relative to this file or inside `std/`",
                    path.join("/")
                ))]
            })?;
            let canon = file_path.canonicalize().unwrap_or(file_path.clone());
            let is_stdlib = path.first().map(|s| s.as_str()) == Some("std")
                || std_root
                    .and_then(|sr| sr.canonicalize().ok())
                    .is_some_and(|sr| canon.starts_with(&sr));
            let default_alias = path.last().cloned().unwrap_or_default();
            let eff_alias = alias.clone().unwrap_or_else(|| default_alias.clone());
            let joined_path = path.join(".");
            if visited.insert(canon.clone()) {
                let mut parsed = parse_file_cached(&file_path, cfg, true)?;
                let base_mod_name = parsed
                    .module
                    .clone()
                    .unwrap_or_else(|| default_alias.clone());
                let mod_name = if used_mod_names.insert(base_mod_name.clone()) {
                    base_mod_name
                } else {
                    let mut n = 2usize;
                    loop {
                        let cand = format!("{base_mod_name}__{n}");
                        if used_mod_names.insert(cand.clone()) {
                            break cand;
                        }
                        n += 1;
                    }
                };
                parsed.module = Some(mod_name.clone());
                canon_to_module.insert(canon, mod_name.clone());
                local_aliases.insert(eff_alias.clone(), mod_name.clone());
                local_aliases.insert(joined_path.clone(), mod_name.clone());
                if is_root {
                    aliases.insert(eff_alias, mod_name.clone());
                } else {
                    aliases.entry(eff_alias).or_insert_with(|| mod_name.clone());
                }
                aliases.entry(default_alias).or_insert(mod_name.clone());
                aliases.entry(joined_path).or_insert(mod_name);
                let sub_dir = file_path.parent().unwrap_or(base_dir);
                let child_local_aliases = collect_imports(
                    &parsed,
                    sub_dir,
                    std_root,
                    cfg,
                    false,
                    visited,
                    canon_to_module,
                    used_mod_names,
                    out,
                    out_paths,
                    out_is_stdlib,
                    out_local_aliases,
                    aliases,
                )?;
                out.push(parsed);
                out_paths.push(Some(file_path));
                out_is_stdlib.push(is_stdlib);
                out_local_aliases.push(child_local_aliases);
            } else if let Some(mod_name) = canon_to_module.get(&canon).cloned() {
                local_aliases.insert(eff_alias.clone(), mod_name.clone());
                local_aliases.insert(joined_path.clone(), mod_name.clone());
                if is_root {
                    aliases.insert(eff_alias, mod_name.clone());
                } else {
                    aliases.entry(eff_alias).or_insert_with(|| mod_name.clone());
                }
                aliases.entry(joined_path).or_insert(mod_name);
            } else if let Some(mod_name) = aliases.get(&default_alias).cloned() {
                local_aliases.insert(eff_alias.clone(), mod_name.clone());
                local_aliases.insert(joined_path.clone(), mod_name.clone());
                if is_root {
                    aliases.insert(eff_alias, mod_name.clone());
                } else {
                    aliases.entry(eff_alias).or_insert_with(|| mod_name.clone());
                }
                aliases.entry(joined_path).or_insert(mod_name);
            }
        }
    }
    Ok(local_aliases)
}

fn find_package_root(base_dir: &Path) -> Option<PathBuf> {
    let start = if base_dir.is_absolute() {
        base_dir.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(base_dir)
    };
    let canon = start.canonicalize().unwrap_or(start);
    for anc in canon.ancestors() {
        if anc.join("demantoid.toml").is_file() {
            return Some(anc.to_path_buf());
        }
    }
    None
}

fn resolve_dm_or_dmh(mut path: PathBuf) -> Option<PathBuf> {
    path.set_extension("dm");
    if path.exists() {
        return Some(path);
    }
    path.set_extension("dmh");
    if path.exists() {
        return Some(path);
    }
    None
}

pub fn resolve_import_path(
    segments: &[String],
    base_dir: &Path,
    std_root: Option<&Path>,
) -> Option<PathBuf> {
    if segments.first().map(|s| s.as_str()) == Some("std") && segments.len() >= 2 {
        let mut p = std_root?.to_path_buf();
        for seg in &segments[1..] {
            p.push(seg);
        }
        p.set_extension("dm");
        if p.exists() {
            return Some(p);
        }
    }
    let mut rel = base_dir.to_path_buf();
    for seg in segments {
        rel.push(seg);
    }
    if let Some(found) = resolve_dm_or_dmh(rel) {
        return Some(found);
    }
    if let Some(pkg_root) = find_package_root(base_dir) {
        let mut from_root = pkg_root.clone();
        for seg in segments {
            from_root.push(seg);
        }
        if let Some(found) = resolve_dm_or_dmh(from_root) {
            return Some(found);
        }
        let mut from_src = pkg_root.join("src");
        for seg in segments {
            from_src.push(seg);
        }
        if let Some(found) = resolve_dm_or_dmh(from_src) {
            return Some(found);
        }
        // Resolve package dependencies declared in `demantoid.toml` or pinned in `demantoid.lock`
        if let Some(dep_name) = segments.first() {
            if let Some(dep_root) = resolve_dep_root(&pkg_root, dep_name) {
                if let Some(found) = resolve_inside_dep(&dep_root, dep_name, &segments[1..]) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn resolve_inside_dep(dep_root: &Path, dep_name: &str, rest: &[String]) -> Option<PathBuf> {
    if rest.is_empty() {
        for cand in [
            dep_root.join("src").join("lib.dm"),
            dep_root.join("lib.dm"),
            dep_root.join("src").join(format!("{dep_name}.dm")),
            dep_root.join(format!("{dep_name}.dm")),
            dep_root.join("src").join("main.dm"),
        ] {
            if cand.is_file() {
                return Some(cand);
            }
        }
        return None;
    }
    for prefix in [dep_root.join("src"), dep_root.to_path_buf()] {
        let mut p = prefix;
        for seg in rest {
            p.push(seg);
        }
        if let Some(found) = resolve_dm_or_dmh(p) {
            return Some(found);
        }
    }
    None
}

fn resolve_dep_root(pkg_root: &Path, dep_name: &str) -> Option<PathBuf> {
    // 1. Check `demantoid.toml` for a local `path` dependency
    let manifest_path = pkg_root.join("demantoid.toml");
    if let Ok(content) = std::fs::read_to_string(&manifest_path) {
        let mut in_deps = false;
        for raw_line in content.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                in_deps = line[1..line.len() - 1].trim() == "dependencies";
                continue;
            }
            if !in_deps {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == dep_name {
                    let val = v.trim();
                    if let Some(p) = extract_toml_dep_path(val) {
                        let pb = PathBuf::from(p);
                        let resolved = if pb.is_absolute() {
                            pb
                        } else {
                            pkg_root.join(pb)
                        };
                        if resolved.is_dir() {
                            return Some(resolved);
                        }
                    }
                }
            }
        }
    }
    // 2. Check `demantoid.lock` + `.dm-cache/deps/<name>-<short_rev>` for a fetched Git dependency
    let lock_path = pkg_root.join("demantoid.lock");
    if let Ok(lock_src) = std::fs::read_to_string(&lock_path) {
        let mut cur_name: Option<String> = None;
        let mut cur_rev: Option<String> = None;
        for raw_line in lock_src.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line == "[[package]]" {
                if cur_name.as_deref() == Some(dep_name) {
                    if let Some(ref rev) = cur_rev {
                        let short = &rev[..rev.len().min(12)];
                        let dir = pkg_root.join(".dm-cache").join("deps").join(format!("{dep_name}-{short}"));
                        if dir.is_dir() {
                            return Some(dir);
                        }
                    }
                }
                cur_name = None;
                cur_rev = None;
            } else if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                let val = v.trim().trim_matches('"');
                if key == "name" {
                    cur_name = Some(val.to_string());
                } else if key == "rev" {
                    cur_rev = Some(val.to_string());
                }
            }
        }
        if cur_name.as_deref() == Some(dep_name) {
            if let Some(ref rev) = cur_rev {
                let short = &rev[..rev.len().min(12)];
                let dir = pkg_root.join(".dm-cache").join("deps").join(format!("{dep_name}-{short}"));
                if dir.is_dir() {
                    return Some(dir);
                }
            }
        }
    }
    // 3. Fallback: `.dm-cache/deps/<dep_name>`
    let direct = pkg_root.join(".dm-cache").join("deps").join(dep_name);
    if direct.is_dir() {
        return Some(direct);
    }
    None
}

fn extract_toml_dep_path(val: &str) -> Option<String> {
    let t = val.trim();
    if t.len() >= 2 && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))) {
        return Some(t[1..t.len() - 1].to_string());
    }
    if t.starts_with('{') && t.ends_with('}') {
        for pair in t[1..t.len() - 1].split(',') {
            if let Some((k, v)) = pair.split_once('=') {
                if k.trim() == "path" {
                    let vt = v.trim();
                    if vt.len() >= 2 && ((vt.starts_with('"') && vt.ends_with('"')) || (vt.starts_with('\'') && vt.ends_with('\''))) {
                        return Some(vt[1..vt.len() - 1].to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn check_str(src: &str) -> Result<CheckedProgram, Vec<Diagnostic>> {
    check_str_with_cfg(src, &CfgContext::host())
}

pub fn check_str_with_cfg(src: &str, cfg: &CfgContext) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let program = parse_str(src)?;
    check_with_imports_and_cfg(program, Vec::new(), HashMap::new(), cfg)
}

pub fn check_with_imports(
    program: Program,
    imported_programs: Vec<Program>,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    check_with_imports_and_cfg(program, imported_programs, HashMap::new(), &CfgContext::host())
}

pub fn check_with_imports_and_aliases(
    program: Program,
    imported_programs: Vec<Program>,
    import_aliases: HashMap<String, String>,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    check_with_imports_and_cfg(program, imported_programs, import_aliases, &CfgContext::host())
}

pub fn check_with_imports_and_cfg(
    program: Program,
    imported_programs: Vec<Program>,
    import_aliases: HashMap<String, String>,
    cfg: &CfgContext,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    let imported_paths = vec![None; imported_programs.len()];
    let imported_is_stdlib = vec![false; imported_programs.len()];
    check_with_imports_paths_and_cfg(
        program,
        imported_programs,
        imported_paths,
        imported_is_stdlib,
        None,
        import_aliases,
        cfg,
    )
}

fn check_with_imports_paths_and_cfg(
    mut program: Program,
    mut imported_programs: Vec<Program>,
    imported_paths: Vec<Option<PathBuf>>,
    imported_is_stdlib: Vec<bool>,
    per_program_imports: Option<Vec<HashMap<String, String>>>,
    import_aliases: HashMap<String, String>,
    cfg: &CfgContext,
) -> Result<CheckedProgram, Vec<Diagnostic>> {
    filter_cfg(&mut program, cfg);
    let mut derive_errs = expand_derives(&mut program);
    for imp in &mut imported_programs {
        filter_cfg(imp, cfg);
        derive_errs.extend(expand_derives(imp));
    }
    if !derive_errs.is_empty() {
        return Err(derive_errs);
    }
    crate::disambig::disambiguate_colliding_types(
        &mut program,
        &mut imported_programs,
        &imported_paths,
        per_program_imports.as_deref(),
        &import_aliases,
    )?;
    let checker = Checker::new(
        program,
        imported_programs,
        imported_paths,
        imported_is_stdlib,
        per_program_imports.unwrap_or_default(),
        import_aliases,
        cfg.clone(),
    );
    checker.run()
}
