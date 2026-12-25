use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use demantoid_ast::*;
use demantoid_parser::parse_str;

use crate::{Checker, CheckedProgram};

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
    let src = std::fs::read_to_string(source_path).map_err(|e| {
        vec![Diagnostic::new(
            format!("failed to read `{}`: {e}", source_path.display()),
            Span::default(),
        )
        .with_code("T0013")
        .with_label("could not read source file")
        .with_help("verify that the file path exists and has read permissions")]
    })?;
    let mut program = parse_str(&src)?;
    filter_cfg(&mut program, cfg);

    let mut imported_programs = Vec::new();
    let mut imported_paths = Vec::new();
    let mut import_aliases = HashMap::new();
    let mut visited = HashSet::new();
    let mut canon_to_module = HashMap::new();
    let base_dir = source_path.parent().unwrap_or_else(|| Path::new("."));
    // Seed `visited` with the root file so self-imports or cycles back to root do not
    // load and check the root program twice.
    if let Ok(root_canon) = source_path.canonicalize() {
        visited.insert(root_canon.clone());
        if let Some(ref m) = program.module {
            canon_to_module.insert(root_canon, m.clone());
        }
    }

    collect_imports(
        &program,
        base_dir,
        std_root,
        cfg,
        true,
        &mut visited,
        &mut canon_to_module,
        &mut imported_programs,
        &mut imported_paths,
        &mut import_aliases,
    )?;

    check_with_imports_paths_and_cfg(
        program,
        imported_programs,
        imported_paths,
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
    out: &mut Vec<Program>,
    out_paths: &mut Vec<Option<PathBuf>>,
    aliases: &mut HashMap<String, String>,
) -> Result<(), Vec<Diagnostic>> {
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
            let default_alias = path.last().cloned().unwrap_or_default();
            let eff_alias = alias.clone().unwrap_or_else(|| default_alias.clone());
            if visited.insert(canon.clone()) {
                let src = std::fs::read_to_string(&file_path).map_err(|e| {
                    vec![Diagnostic::new(
                        format!("failed to read import `{}`: {e}", file_path.display()),
                        *span,
                    )
                    .with_code("T0013")
                    .with_label("could not read imported file")
                    .with_help("verify that the imported `.dm` file is readable")]
                })?;
                let mut parsed = parse_str(&src).map_err(|ds| {
                    ds.into_iter()
                        .map(|d| d.with_file(&file_path))
                        .collect::<Vec<_>>()
                })?;
                filter_cfg(&mut parsed, cfg);
                let mod_name = parsed
                    .module
                    .clone()
                    .unwrap_or_else(|| default_alias.clone());
                canon_to_module.insert(canon, mod_name.clone());
                if is_root {
                    aliases.insert(eff_alias, mod_name.clone());
                } else {
                    aliases.entry(eff_alias).or_insert_with(|| mod_name.clone());
                }
                aliases.entry(default_alias).or_insert(mod_name.clone());
                aliases.entry(path.join(".")).or_insert(mod_name);
                let sub_dir = file_path.parent().unwrap_or(base_dir);
                collect_imports(
                    &parsed,
                    sub_dir,
                    std_root,
                    cfg,
                    false,
                    visited,
                    canon_to_module,
                    out,
                    out_paths,
                    aliases,
                )?;
                out.push(parsed);
                out_paths.push(Some(file_path));
            } else if let Some(mod_name) = canon_to_module.get(&canon).cloned() {
                if is_root {
                    aliases.insert(eff_alias, mod_name.clone());
                } else {
                    aliases.entry(eff_alias).or_insert_with(|| mod_name.clone());
                }
                aliases.entry(path.join(".")).or_insert(mod_name);
            } else if let Some(mod_name) = aliases.get(&default_alias).cloned() {
                if is_root {
                    aliases.insert(eff_alias, mod_name.clone());
                } else {
                    aliases.entry(eff_alias).or_insert_with(|| mod_name.clone());
                }
                aliases.entry(path.join(".")).or_insert(mod_name);
            }
        }
    }
    Ok(())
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
    rel.set_extension("dm");
    if rel.exists() {
        return Some(rel);
    }
    if let Some(pkg_root) = find_package_root(base_dir) {
        let mut from_root = pkg_root.clone();
        for seg in segments {
            from_root.push(seg);
        }
        from_root.set_extension("dm");
        if from_root.exists() {
            return Some(from_root);
        }
        let mut from_src = pkg_root.join("src");
        for seg in segments {
            from_src.push(seg);
        }
        from_src.set_extension("dm");
        if from_src.exists() {
            return Some(from_src);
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
    check_with_imports_paths_and_cfg(
        program,
        imported_programs,
        imported_paths,
        import_aliases,
        cfg,
    )
}

fn check_with_imports_paths_and_cfg(
    mut program: Program,
    mut imported_programs: Vec<Program>,
    imported_paths: Vec<Option<PathBuf>>,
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
    let checker = Checker::new(
        program,
        imported_programs,
        imported_paths,
        import_aliases,
        cfg.clone(),
    );
    checker.run()
}
