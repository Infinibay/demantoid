use demantoid_ast::*;
use demantoid_typeck::Ty;

use super::super::ast_helpers::{
    expr_mentions_ident, expr_mentions_self, expr_root_ident,
    is_safe_non_capturing_container_mut_method,
};
use super::super::classify::{
    is_builtin_readonly_aggregate_ty, is_impure_builtin_name, is_impure_module_or_type,
    is_pure_math_method, is_readonly_aggregate_method, is_scalar_ty,
};
use super::super::types::{AliasEntity, CaptureEntity, Purity};
use super::FnWalker;

impl<'a> FnWalker<'a> {
    pub(super) fn analyze_call(&mut self, callee: &Expr, args: &[Arg]) {
        match &callee.kind {
            ExprKind::Ident(name) => {
                if name == "task_scope" {
                    self.has_task_scope = true;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    self.mark_all_captured();
                }
                if matches!(name.as_str(), "assert" | "panic" | "abort") {
                    self.has_trapping = true;
                }
                if is_impure_builtin_name(name) || self.index.extern_methods.contains(name) {
                    self.mark_args_borrow_mutated(args);
                    self.mark_args_captured(args);
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }
                if let Some(owner) = &self.f.owner {
                    let mkey = format!("{owner}::{name}");
                    if self.index.known_fns.contains(&mkey) {
                        let is_static_ctor = matches!(
                            name.as_str(),
                            "new" | "with_capacity" | "default" | "empty" | "from" | "filled" | "wrap"
                        );
                        if !is_static_ctor {
                            self.uses_self = true;
                        }
                        self.callees.insert(mkey.clone());
                        let implicit_recv = (!is_static_ctor).then_some("self");
                        self.check_call_mut_aliasing_with_root(&mkey, implicit_recv, args);
                        self.record_known_call_borrow_args(&mkey, args);
                        self.record_known_call_capture_deps_with_root(&mkey, implicit_recv, args);
                        return;
                    }
                }
                if self.index.known_free_fns.contains(name) {
                    self.callees.insert(name.clone());
                    self.check_call_mut_aliasing(name, None, args);
                    self.record_known_call_borrow_args(name, args);
                    self.record_known_call_capture_deps(name, None, args);
                    return;
                }
                if is_pure_math_method(name) {
                    return;
                }
                if self.index.checked.structs.contains_key(name) {
                    let sty = Ty::Struct {
                        name: name.clone(),
                        is_view: false,
                    };
                    if super::super::classify::is_droppable_ty(&sty, self.index) {
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                        self.purity = Purity::Impure;
                    }
                    return;
                }
                // Unknown call -> conservatively Impure & may mutate/capture any passed param.
                self.mark_args_borrow_mutated(args);
                self.mark_args_captured(args);
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                self.has_sync_or_io_call = true;
            }
            ExprKind::FieldAccess { base, field, .. } => {
                self.walk_expr(base);

                // C1 / M14: `Mem.addr_of(x)` takes a raw pointer to `x` (may mutate/capture `x` & breaks TCO!).
                if matches!(&base.kind, ExprKind::Ident(b) if b == "Mem") && field == "addr_of" {
                    self.has_addr_of_or_raw_ptr = true;
                    self.mark_args_borrow_mutated(args);
                    self.mark_args_captured(args);
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }

                // Raw pointer extraction methods capture the base address.
                if matches!(
                    field.as_str(),
                    "as_ptr" | "as_mut_ptr" | "as_cstr" | "as_raw_ptr" | "to_raw_ptr"
                ) {
                    self.has_addr_of_or_raw_ptr = true;
                    self.mark_expr_captured(base);
                    self.mark_args_captured(args);
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }

                // Check for mutating method call on borrow param (e.g. `arr.push!(x)`).
                if field.ends_with('!') {
                    if let Some(root) = expr_root_ident(base) {
                        if self.param_names.contains(root) {
                            self.all_mutated_params.insert(root.to_string());
                        }
                        if self.borrow_params.contains(root) {
                            self.mutated_params.insert(root.to_string());
                        }
                    }
                    self.mark_args_borrow_mutated(args);
                    self.purity = Purity::Impure;
                    // If calling a known struct method `S::m!`, let fixed-point propagate nofree/nosync/capture!
                    let bty = self.infer_expr_ty(base);
                    if let Ty::Struct { name, .. } = &bty {
                        let mkey = format!("{name}::{field}");
                        if self.index.known_fns.contains(&mkey) {
                            self.callees.insert(mkey.clone());
                            self.check_call_mut_aliasing(&mkey, Some(base), args);
                            self.record_known_call_capture_deps(&mkey, Some(base), args);
                            return;
                        }
                    }
                    if !is_safe_non_capturing_container_mut_method(&bty, field) {
                        self.mark_expr_captured(base);
                        self.mark_args_captured(args);
                        if let Some(candidates) = self.index.methods_by_name.get(field) {
                            for c in candidates {
                                self.callees.insert(c.clone());
                                self.check_call_mut_aliasing(c, Some(base), args);
                            }
                        }
                    }
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }

                // Static module/type call (e.g. `Math.sqrt(x)`, `File.open(...)`, `Point.new(...)`).
                if let ExprKind::Ident(bname) = &base.kind {
                    if bname == "Math" && is_pure_math_method(field) {
                        return;
                    }
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.mark_args_borrow_mutated(args);
                        self.mark_args_captured(args);
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                        return;
                    }
                    if matches!(field.as_str(), "new" | "with_capacity") {
                        // Value struct constructor vs heap container constructor.
                        if matches!(
                            bname.as_str(),
                            "Array" | "String" | "Pool" | "Region" | "Bytes"
                        ) {
                            self.purity = Purity::Impure;
                            self.has_free_or_unknown_call = true;
                            return;
                        }
                        if field == "new" {
                            if let Some(st) = self.index.checked.structs.get(bname) {
                                let has_drop = self
                                    .index
                                    .known_fns
                                    .contains(&format!("{bname}::drop!"));
                                if !has_drop && st.fields.iter().all(|(_, ty, _)| is_scalar_ty(ty)) {
                                    // Pure value struct construction (all scalar fields, no Drop) -> at most ReadOnly.
                                    self.purity = self.purity.meet(Purity::ReadOnly);
                                } else {
                                    self.purity = Purity::Impure;
                                    self.has_free_or_unknown_call = true;
                                    if has_drop {
                                        self.has_sync_or_io_call = true;
                                    }
                                }
                                return;
                            }
                        }
                    }
                    let mkey = format!("{bname}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        self.static_method_calls.insert(mkey.clone());
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, None, args);
                        self.record_known_call_borrow_args(&mkey, args);
                        self.record_known_call_capture_deps(&mkey, None, args);
                        return;
                    }
                    // C7: Module-qualified free function call `mod.fn(...)`!
                    if self.index.known_free_fns.contains(field)
                        && !self.local_types.contains_key(bname)
                    {
                        self.callees.insert(field.clone());
                        self.check_call_mut_aliasing(field, None, args);
                        self.record_known_call_borrow_args(field, args);
                        self.record_known_call_capture_deps(field, None, args);
                        return;
                    }
                }

                let bty = self.infer_expr_ty(base);
                if is_impure_builtin_name(field) {
                    self.mark_args_borrow_mutated(args);
                    self.mark_expr_captured(base);
                    self.mark_args_captured(args);
                    self.purity = Purity::Impure;
                    self.has_free_or_unknown_call = true;
                    self.has_sync_or_io_call = true;
                    return;
                }
                if matches!(field.as_str(), "unwrap" | "unwrap_err") {
                    self.has_trapping = true;
                    self.purity = Purity::Impure;
                    return;
                }
                if matches!(field.as_str(), "times" | "each" | "map" | "filter" | "fold") {
                    self.has_loops = true;
                }
                if let Ty::Struct { name, .. } = &bty {
                    let mkey = format!("{name}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, Some(base), args);
                        self.record_known_call_borrow_args(&mkey, args);
                        self.record_known_call_capture_deps(&mkey, Some(base), args);
                        return;
                    }
                }
                if is_scalar_ty(&bty) && is_pure_math_method(field) {
                    return;
                }
                if is_builtin_readonly_aggregate_ty(&bty) && is_readonly_aggregate_method(field) {
                    self.purity = self.purity.meet(Purity::ReadOnly);
                    return;
                }
                if let Some(candidates) = self.index.methods_by_name.get(field) {
                    for c in candidates {
                        self.callees.insert(c.clone());
                        self.check_call_mut_aliasing(c, Some(base), args);
                    }
                    self.mark_args_borrow_mutated(args);
                    self.mark_expr_captured(base);
                    self.mark_args_captured(args);
                    return;
                }
                self.mark_args_borrow_mutated(args);
                self.mark_expr_captured(base);
                self.mark_args_captured(args);
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                self.has_sync_or_io_call = true;
            }
            ExprKind::Path { base, member } => {
                self.walk_expr(base);
                if let ExprKind::Ident(bname) = &base.kind {
                    if self.index.extern_libs.contains(bname) || is_impure_module_or_type(bname) {
                        self.mark_args_borrow_mutated(args);
                        self.mark_args_captured(args);
                        self.purity = Purity::Impure;
                        self.has_free_or_unknown_call = true;
                        self.has_sync_or_io_call = true;
                        return;
                    }
                    let mkey = format!("{bname}::{member}");
                    if self.index.known_fns.contains(&mkey) {
                        self.static_method_calls.insert(mkey.clone());
                        self.callees.insert(mkey.clone());
                        self.check_call_mut_aliasing(&mkey, None, args);
                        self.record_known_call_borrow_args(&mkey, args);
                        self.record_known_call_capture_deps(&mkey, None, args);
                        return;
                    }
                    if self.index.known_free_fns.contains(member) {
                        self.callees.insert(member.clone());
                        self.check_call_mut_aliasing(member, None, args);
                        self.record_known_call_borrow_args(member, args);
                        self.record_known_call_capture_deps(member, None, args);
                        return;
                    }
                    if self.index.checked.enums.contains_key(bname) {
                        // Enum variant constructor copies payload by value (MVS).
                        return;
                    }
                }
                self.mark_args_borrow_mutated(args);
                self.mark_args_captured(args);
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                self.has_sync_or_io_call = true;
            }
            _ => {
                self.walk_expr(callee);
                self.mark_args_borrow_mutated(args);
                self.mark_args_captured(args);
                self.purity = Purity::Impure;
                self.has_free_or_unknown_call = true;
                self.has_sync_or_io_call = true;
            }
        }
    }

    pub(super) fn mark_all_captured(&mut self) {
        self.self_captured = true;
        for p in &self.param_names {
            self.captured_params.insert(p.clone());
        }
    }

    pub(super) fn mark_expr_captured(&mut self, expr: &Expr) {
        if let Some(root) = expr_root_ident(expr) {
            if root == "self" {
                self.self_captured = true;
            } else if self.param_names.contains(root) {
                self.captured_params.insert(root.to_string());
            }
        } else {
            let pnames: Vec<String> = self.param_names.iter().cloned().collect();
            for p in &pnames {
                if expr_mentions_ident(expr, p) {
                    self.captured_params.insert(p.clone());
                }
            }
            if self.f.owner.is_some() && expr_mentions_self(expr) {
                self.self_captured = true;
            }
        }
    }

    fn mark_args_captured(&mut self, args: &[Arg]) {
        for a in args {
            self.mark_expr_captured(&a.value);
        }
    }

    pub(super) fn record_known_call_capture_deps(
        &mut self,
        callee_key: &str,
        receiver: Option<&Expr>,
        args: &[Arg],
    ) {
        let recv_root = receiver.and_then(expr_root_ident);
        self.record_known_call_capture_deps_with_root(callee_key, recv_root, args);
    }

    fn record_known_call_capture_deps_with_root(
        &mut self,
        callee_key: &str,
        recv_root: Option<&str>,
        args: &[Arg],
    ) {
        if let Some(rr) = recv_root {
            if rr == "self" && self.f.owner.is_some() {
                self.capture_deps.push((
                    CaptureEntity::SelfPtr,
                    callee_key.to_string(),
                    CaptureEntity::SelfPtr,
                ));
            } else if self.param_names.contains(rr) {
                self.capture_deps.push((
                    CaptureEntity::Param(rr.to_string()),
                    callee_key.to_string(),
                    CaptureEntity::SelfPtr,
                ));
            }
        }
        let Some(callee_params) = self.index.fn_param_modes.get(callee_key) else {
            self.mark_args_captured(args);
            return;
        };
        for (arg_idx, a) in args.iter().enumerate() {
            let Some(root) = expr_root_ident(&a.value) else {
                continue;
            };
            let caller_ent = if root == "self" && self.f.owner.is_some() {
                CaptureEntity::SelfPtr
            } else if self.param_names.contains(root) {
                CaptureEntity::Param(root.to_string())
            } else {
                continue;
            };
            let target = if let Some(lbl) = &a.name {
                callee_params.iter().find(|(_, pn)| pn == lbl)
            } else {
                callee_params.get(arg_idx)
            };
            match target {
                Some((_, callee_p)) => {
                    self.capture_deps.push((
                        caller_ent,
                        callee_key.to_string(),
                        CaptureEntity::Param(callee_p.clone()),
                    ));
                }
                None => match caller_ent {
                    CaptureEntity::SelfPtr => self.self_captured = true,
                    CaptureEntity::Param(p) => {
                        self.captured_params.insert(p);
                    }
                },
            }
        }
    }

    fn mark_args_borrow_mutated(&mut self, args: &[Arg]) {
        for a in args {
            if let Some(root) = expr_root_ident(&a.value) {
                if self.borrow_params.contains(root) {
                    self.mutated_params.insert(root.to_string());
                }
            }
        }
    }

    fn record_known_call_borrow_args(&mut self, callee_key: &str, args: &[Arg]) {
        let Some(callee_params) = self.index.fn_param_modes.get(callee_key) else {
            self.mark_args_borrow_mutated(args);
            return;
        };
        for (arg_idx, a) in args.iter().enumerate() {
            let Some(root) = expr_root_ident(&a.value) else {
                continue;
            };
            if !self.borrow_params.contains(root) {
                continue;
            }
            let target = if let Some(lbl) = &a.name {
                callee_params.iter().find(|(_, pn)| pn == lbl)
            } else {
                callee_params.get(arg_idx)
            };
            match target {
                Some((ParamMode::Borrow, callee_p)) => {
                    self.borrow_readonly_deps.push((
                        root.to_string(),
                        callee_key.to_string(),
                        callee_p.clone(),
                    ));
                }
                _ => {
                    self.mutated_params.insert(root.to_string());
                }
            }
        }
    }

    fn check_call_mut_aliasing(&mut self, callee_key: &str, receiver: Option<&Expr>, args: &[Arg]) {
        let recv_root = receiver.and_then(expr_root_ident);
        self.check_call_mut_aliasing_with_root(callee_key, recv_root, args);
    }

    fn check_call_mut_aliasing_with_root(
        &mut self,
        callee_key: &str,
        recv_root: Option<&str>,
        args: &[Arg],
    ) {
        // 1. Check `%self` aliasing against every argument (for all method calls, even without `mut` params).
        if let Some(rr) = recv_root {
            let mut self_aliases = false;
            for a in args {
                match expr_root_ident(&a.value) {
                    Some(oroot) if oroot == rr => {
                        self_aliases = true;
                        break;
                    }
                    None if expr_mentions_ident(&a.value, rr) => {
                        self_aliases = true;
                        break;
                    }
                    _ => {}
                }
            }
            if self_aliases {
                self.aliased_entities
                    .push(AliasEntity::SelfPtr(callee_key.to_string()));
            }
            // Transitive propagation into callee's `%self`.
            if rr == "self" && self.f.owner.is_some() {
                self.alias_edges.push((
                    AliasEntity::SelfPtr(self.f.key.clone()),
                    AliasEntity::SelfPtr(callee_key.to_string()),
                ));
            } else if let Some(&caller_p_idx) = self.mut_param_idx_by_name.get(rr) {
                self.alias_edges.push((
                    AliasEntity::MutParam(self.f.key.clone(), caller_p_idx),
                    AliasEntity::SelfPtr(callee_key.to_string()),
                ));
            }
        }

        // 2. Check `mut` parameter aliasing.
        let Some(mut_params) = self.index.fn_mut_param_indices.get(callee_key) else {
            return;
        };
        // Resolve positional + named arguments into formal parameter order.
        let pnames = self.index.fn_param_names.get(callee_key);
        let formal_len = pnames.map_or(args.len(), |v| v.len().max(args.len()));
        let mut ordered: Vec<Option<&Arg>> = vec![None; formal_len];
        let mut pos_idx = 0usize;
        for a in args {
            if let Some(ref aname) = a.name {
                if let Some(idx) = pnames.and_then(|v| v.iter().position(|n| n == aname)) {
                    ordered[idx] = Some(a);
                    continue;
                }
            }
            while pos_idx < ordered.len() && ordered[pos_idx].is_some() {
                pos_idx += 1;
            }
            if pos_idx < ordered.len() {
                ordered[pos_idx] = Some(a);
                pos_idx += 1;
            }
        }

        for &(p_idx, _) in mut_params {
            let Some(arg) = ordered.get(p_idx).copied().flatten() else {
                continue;
            };
            let Some(arg_root) = expr_root_ident(&arg.value) else {
                // Unknown root expression passed to mut param -> conservatively mark aliased.
                self.aliased_entities
                    .push(AliasEntity::MutParam(callee_key.to_string(), p_idx));
                continue;
            };
            if self.borrow_params.contains(arg_root) {
                self.mutated_params.insert(arg_root.to_string());
            }
            // If this mut argument forwards one of the caller's own `mut` params or `self`,
            // propagate aliasing from caller -> callee!
            if arg_root == "self" && self.f.owner.is_some() {
                self.alias_edges.push((
                    AliasEntity::SelfPtr(self.f.key.clone()),
                    AliasEntity::MutParam(callee_key.to_string(), p_idx),
                ));
            } else if let Some(&caller_p_idx) = self.mut_param_idx_by_name.get(arg_root) {
                self.alias_edges.push((
                    AliasEntity::MutParam(self.f.key.clone(), caller_p_idx),
                    AliasEntity::MutParam(callee_key.to_string(), p_idx),
                ));
            }
            let mut aliases = false;
            if let Some(rr) = recv_root {
                if rr == arg_root {
                    aliases = true;
                }
            }
            for (other_idx, other_arg_opt) in ordered.iter().enumerate() {
                if other_idx == p_idx {
                    continue;
                }
                let Some(other_arg) = other_arg_opt else {
                    continue;
                };
                match expr_root_ident(&other_arg.value) {
                    Some(oroot) if oroot == arg_root => {
                        aliases = true;
                        break;
                    }
                    None if expr_mentions_ident(&other_arg.value, arg_root) => {
                        aliases = true;
                        break;
                    }
                    _ => {}
                }
            }
            if aliases {
                self.aliased_entities
                    .push(AliasEntity::MutParam(callee_key.to_string(), p_idx));
            }
        }
    }
}
