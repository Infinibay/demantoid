use std::collections::HashSet;
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::{
    split_conjunctions, FnOptInfo,
    OptLevel, TargetArch, TargetOs,
};

use crate::*;

impl LlvmCodegen {
    pub(crate) fn write_attribute_groups(&self, out: &mut String) {
        let mut attr0 = vec!["nounwind"];
        if self.freestanding && self.opts.target == TargetArch::X86_64 {
            attr0.push("noredzone");
        }
        if self.freestanding && self.opts.target_os == TargetOs::Windows {
            attr0.push("noimplicitfloat");
            attr0.push("\"probe-stack\"=\"__chkstk\"");
        }
        if self.opts.opt_level.is_minsize() {
            attr0.push("minsize");
            attr0.push("optsize");
        } else if self.opts.opt_level.is_size() {
            attr0.push("optsize");
        }
        if self.opts.opt_level.llvm_numeric() >= 2 {
            attr0.push("\"no-trapping-math\"=\"true\"");
        }
        writeln!(out, "attributes #0 = {{ {} }}", attr0.join(" ")).unwrap();
        writeln!(
            out,
            "attributes #1 = {{ nounwind nofree nosync willreturn memory(none) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #2 = {{ nounwind nofree nosync willreturn memory(argmem: read) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #3 = {{ nounwind nofree nosync willreturn memory(argmem: write) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #4 = {{ nounwind nofree nosync willreturn memory(argmem: readwrite) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #5 = {{ nounwind nofree nosync willreturn memory(read) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #6 = {{ nounwind nofree nosync willreturn memory(read, argmem: readwrite) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #7 = {{ nounwind nofree nosync willreturn memory(readwrite) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #8 = {{ nounwind nofree willreturn memory(readwrite) }}"
        )
        .unwrap();
        writeln!(out, "attributes #9 = {{ nounwind willreturn }}").unwrap();
        writeln!(out, "attributes #10 = {{ nounwind nofree }}").unwrap();
        let mut attr11 = vec!["cold", "noreturn", "nounwind"];
        if self.freestanding && self.opts.target == TargetArch::X86_64 {
            attr11.push("noredzone");
        }
        if self.freestanding && self.opts.target_os == TargetOs::Windows {
            attr11.push("noimplicitfloat");
            attr11.push("\"probe-stack\"=\"__chkstk\"");
        }
        writeln!(out, "attributes #11 = {{ {} }}", attr11.join(" ")).unwrap();
        writeln!(
            out,
            "attributes #12 = {{ nounwind memory(argmem: readwrite, inaccessiblemem: readwrite) }}"
        )
        .unwrap();
        writeln!(
            out,
            "attributes #13 = {{ cold noinline nounwind memory(argmem: readwrite, inaccessiblemem: readwrite) }}"
        )
        .unwrap();
        let mut attr14 = vec!["nounwind", "nobuiltin"];
        if self.freestanding && self.opts.target == TargetArch::X86_64 {
            attr14.push("noredzone");
        }
        if self.freestanding && self.opts.target_os == TargetOs::Windows {
            attr14.push("noimplicitfloat");
            attr14.push("\"probe-stack\"=\"__chkstk\"");
        }
        attr14.extend([
            "\"no-builtin-memcpy\"",
            "\"no-builtin-memset\"",
            "\"no-builtin-memmove\"",
            "\"no-builtin-memcmp\"",
            "\"no-builtin-strlen\"",
        ]);
        writeln!(out, "attributes #14 = {{ {} }}", attr14.join(" ")).unwrap();
        for (idx, body) in self.extra_attr_groups.iter().enumerate() {
            writeln!(out, "attributes #{} = {{ {body} }}", 20 + idx).unwrap();
        }
    }

    pub(crate) fn declare_intrinsic(&mut self, decl: &str) {
        self.extra_decls.insert(decl.to_string());
    }

    // ==================== DWARF Debug Info (`!DICompileUnit`, `!DISubprogram`, `!DILocation`) ====================

    fn escape_di_str(s: &str) -> String {
        s.replace('\\', "\\\\").replace('"', "\\\"")
    }

    pub(crate) fn span_line_col(&self, span: Span) -> (u32, u32) {
        let off = span.start;
        if self.source_line_starts.len() <= 1 {
            return (1, 1);
        }
        let line_idx = match self.source_line_starts.binary_search(&off) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line_start = self.source_line_starts[line_idx];
        let line = (line_idx + 1) as u32;
        let col = (off.saturating_sub(line_start) + 1) as u32;
        (line, col)
    }

    pub(crate) fn ensure_dwarf_cu(&mut self) -> (usize, usize, usize) {
        if let (Some(cu), Some(fi), Some(st)) = (self.di_cu_id, self.di_file_id, self.di_subr_ty_id)
        {
            return (cu, fi, st);
        }
        let (filename, directory) = if let Some(ref p) = self.opts.source_file {
            let fname = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("main.dm")
                .to_string();
            let dir = p
                .parent()
                .and_then(|d| {
                    if d.as_os_str().is_empty() {
                        std::env::current_dir().ok()
                    } else {
                        d.canonicalize().ok().or_else(|| Some(d.to_path_buf()))
                    }
                })
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_else(|| ".".to_string());
            (fname, dir)
        } else {
            let dir = std::env::current_dir()
                .map(|d| d.to_string_lossy().into_owned())
                .unwrap_or_else(|_| ".".to_string());
            ("main.dm".to_string(), dir)
        };

        let file_id = self.next_md_id;
        self.next_md_id += 1;
        let cu_id = self.next_md_id;
        self.next_md_id += 1;
        let empty_types_id = self.next_md_id;
        self.next_md_id += 1;
        let subr_ty_id = self.next_md_id;
        self.next_md_id += 1;

        let is_opt = self.opts.opt_level != OptLevel::O0;
        self.di_md_nodes.push(format!(
            "!{file_id} = !DIFile(filename: \"{}\", directory: \"{}\")",
            Self::escape_di_str(&filename),
            Self::escape_di_str(&directory)
        ));
        self.di_md_nodes.push(format!(
            "!{cu_id} = distinct !DICompileUnit(language: DW_LANG_C99, file: !{file_id}, producer: \"Demantoid Compiler (dm)\", isOptimized: {is_opt}, runtimeVersion: 0, emissionKind: FullDebug)"
        ));
        self.di_md_nodes.push(format!("!{empty_types_id} = !{{null}}"));
        self.di_md_nodes.push(format!(
            "!{subr_ty_id} = !DISubroutineType(types: !{empty_types_id})"
        ));

        self.di_file_id = Some(file_id);
        self.di_cu_id = Some(cu_id);
        self.di_subr_ty_id = Some(subr_ty_id);
        (cu_id, file_id, subr_ty_id)
    }

    pub(crate) fn create_di_subprogram(
        &mut self,
        dm_name: &str,
        llvm_name: &str,
        line: u32,
    ) -> usize {
        let (cu_id, file_id, subr_ty_id) = self.ensure_dwarf_cu();
        let sp_id = self.next_md_id;
        self.next_md_id += 1;
        let eff_line = line.max(1);
        self.di_md_nodes.push(format!(
            "!{sp_id} = distinct !DISubprogram(name: \"{}\", linkageName: \"{}\", scope: !{file_id}, file: !{file_id}, line: {eff_line}, type: !{subr_ty_id}, scopeLine: {eff_line}, spFlags: DISPFlagDefinition, unit: !{cu_id})",
            Self::escape_di_str(dm_name),
            Self::escape_di_str(llvm_name),
        ));
        sp_id
    }

    pub(crate) fn get_or_create_di_loc(&mut self, sp_id: usize, line: u32, col: u32) -> usize {
        let eff_line = line.max(1);
        let key = (sp_id, eff_line, col);
        if let Some(&id) = self.di_loc_cache.get(&key) {
            return id;
        }
        let id = self.next_md_id;
        self.next_md_id += 1;
        self.di_md_nodes.push(format!(
            "!{id} = !DILocation(line: {eff_line}, column: {col}, scope: !{sp_id})"
        ));
        self.di_loc_cache.insert(key, id);
        id
    }

    pub(crate) fn stamp_ir_slice_with_dbg(&mut self, start_idx: usize, loc_id: usize) {
        if start_idx >= self.body_ir.len() {
            return;
        }
        let slice = &self.body_ir[start_idx..];
        let mut out = String::with_capacity(slice.len() + 256);
        for line in slice.split_inclusive('\n') {
            let trimmed_nl = line.trim_end_matches('\n');
            let should_stamp = trimmed_nl.starts_with("  ")
                && !trimmed_nl.starts_with("    ")
                && !trimmed_nl.starts_with("  ;")
                && !trimmed_nl.starts_with("  ]")
                && !trimmed_nl.ends_with('[')
                && !trimmed_nl.contains("!dbg");
            if should_stamp {
                out.push_str(trimmed_nl);
                let _ = write!(out, ", !dbg !{loc_id}");
                if line.ends_with('\n') {
                    out.push('\n');
                }
            } else {
                out.push_str(line);
            }
        }
        self.body_ir.replace_range(start_idx.., &out);
    }

    pub(crate) fn nontemporal_md(&mut self) -> usize {
        if let Some(id) = self.nontemporal_md_id {
            return id;
        }
        let id = self.next_md_id;
        self.next_md_id += 1;
        self.loop_md_nodes.push(format!("!{id} = !{{i32 1}}"));
        self.nontemporal_md_id = Some(id);
        id
    }

    pub(crate) fn likely_branch_md(&mut self) -> usize {
        if let Some(id) = self.likely_branch_md_id {
            return id;
        }
        let id = self.next_md_id;
        self.next_md_id += 1;
        self.loop_md_nodes
            .push(format!("!{id} = !{{!\"branch_weights\", i32 2000, i32 1}}"));
        self.likely_branch_md_id = Some(id);
        id
    }

    pub(crate) fn ensure_tbaa_mds(&mut self) -> (usize, usize) {
        if let Some(ids) = self.tbaa_md_ids {
            return ids;
        }
        let root = self.next_md_id;
        let any = root + 1;
        let hdr_ty = root + 2;
        let hdr_tag = root + 3;
        let scalar_ty = root + 4;
        let scalar_tag = root + 5;
        self.next_md_id += 6;
        self.loop_md_nodes
            .push(format!("!{root} = !{{!\"Demantoid TBAA\"}}"));
        self.loop_md_nodes
            .push(format!("!{any} = !{{!\"dm_any\", !{root}, i64 0}}"));
        self.loop_md_nodes
            .push(format!("!{hdr_ty} = !{{!\"dm_array_hdr\", !{any}, i64 0}}"));
        self.loop_md_nodes
            .push(format!("!{hdr_tag} = !{{!{hdr_ty}, !{hdr_ty}, i64 0}}"));
        self.loop_md_nodes
            .push(format!("!{scalar_ty} = !{{!\"dm_scalar\", !{any}, i64 0}}"));
        self.loop_md_nodes.push(format!(
            "!{scalar_tag} = !{{!{scalar_ty}, !{scalar_ty}, i64 0}}"
        ));
        self.tbaa_md_ids = Some((hdr_tag, scalar_tag));
        (hdr_tag, scalar_tag)
    }

    pub(crate) fn tbaa_dm_array_hdr_md(&mut self) -> usize {
        self.ensure_tbaa_mds().0
    }

    pub(crate) fn tbaa_scalar_md(&mut self) -> usize {
        self.ensure_tbaa_mds().1
    }

    pub(crate) fn nonneg_size_range_md(&mut self) -> usize {
        if let Some(id) = self.nonneg_size_range_md_id {
            return id;
        }
        let id = self.next_md_id;
        self.next_md_id += 1;
        let (sz, min_signed) = if self.opts.target.ptr_bytes() == 4 {
            ("i32", "-2147483648")
        } else {
            ("i64", "-9223372036854775808")
        };
        // `[0, isize::MAX]` — sound for `DmArray.len` because allocations cannot exceed `isize::MAX` bytes
        // and `elem_size >= 1`.
        self.loop_md_nodes
            .push(format!("!{id} = !{{{sz} 0, {sz} {min_signed}}}"));
        self.nonneg_size_range_md_id = Some(id);
        id
    }

    /// Intern an LLVM `!range !{i<bits> lo, i<bits> hi}` metadata node for integer loads.
    pub(crate) fn int_range_md(&mut self, bits: u32, lo: i128, hi: i128) -> usize {
        if let Some(&id) = self.int_range_md_cache.get(&(bits, lo, hi)) {
            return id;
        }
        let id = self.next_md_id;
        self.next_md_id += 1;
        self.loop_md_nodes
            .push(format!("!{id} = !{{i{bits} {lo}, i{bits} {hi}}}"));
        self.int_range_md_cache.insert((bits, lo, hi), id);
        id
    }

    /// Emit an LLVM 23 assume with operand bundles (`"nonnull"`, `"align"`, `"dereferenceable"`)
    /// instead of ephemeral `icmp`/`ptrtoint` chains.
    pub(crate) fn emit_assume_ptr_bundles(&mut self, ptr: &str, align: usize, deref_bytes: Option<usize>) {
        if self.opts.opt_level == OptLevel::O0 {
            return;
        }
        let mut bundles: Vec<String> = Vec::with_capacity(3);
        if align > 1 {
            bundles.push(format!("\"align\"(ptr {ptr}, i64 {align})"));
        }
        bundles.push(format!("\"nonnull\"(ptr {ptr})"));
        if let Some(sz) = deref_bytes.filter(|&n| n > 0) {
            bundles.push(format!("\"dereferenceable\"(ptr {ptr}, i64 {sz})"));
        }
        writeln!(
            self.body_ir,
            "  call void @llvm.assume(i1 true) [{}]",
            bundles.join(", ")
        )
        .unwrap();
        self.stats.assumes_emitted += 1;
    }

    /// Returns an interned `!range` metadata ID for a verified struct field integer load
    /// when `allow_verified_opts` is active and the struct has a verified `invariant` or
    /// refined field type giving constant bounds.
    pub(crate) fn struct_field_range_md(
        &mut self,
        sname: &str,
        field: &str,
        fty: &CgTy,
        fctx: &FnEmitCtx,
    ) -> Option<usize> {
        if !fctx.allow_verified_opts || fctx.in_trusted_block || !fty.is_int() {
            return None;
        }
        let (bits, lo, hi) = self
            .analysis
            .struct_field_bounds
            .get(&(sname.to_string(), field.to_string()))
            .and_then(|b| b.to_llvm_range())?;
        if bits != fty.int_bits() {
            return None;
        }
        self.stats.range_attrs_emitted += 1;
        Some(self.int_range_md(bits, i128::from(lo), i128::from(hi)))
    }

    /// Attempt to pre-reserve an `Array` or `String` local that `demantoid-opt` proved is
    /// grown inside a loop (`ContainerAllocHint`), eliminating repeated intermediate `realloc`s.
    pub(crate) fn try_emit_pre_reserved_container(
        &mut self,
        name: &str,
        value: &Expr,
        expected_ty: Option<&CgTy>,
        fctx: &mut FnEmitCtx,
    ) -> Option<LocalSlot> {
        if self.opts.opt_level == OptLevel::O0 {
            return None;
        }
        let hint = *fctx.container_alloc_hints.get(name)?;
        match hint {
            demantoid_opt::ContainerAllocHint::ArrayPreReserve(cap) if cap > 0 => {
                let is_empty_lit = matches!(&value.kind, ExprKind::ArrayLit(es) if es.is_empty());
                let elem_ty = if let ExprKind::Call { callee, args, .. } = &value.kind {
                    if !args.is_empty() {
                        return None;
                    }
                    let ExprKind::FieldAccess { base, field, .. } = &callee.kind else {
                        return None;
                    };
                    if field != "new" {
                        return None;
                    }
                    match &base.kind {
                        ExprKind::Call {
                            callee: inner,
                            type_args,
                            ..
                        } if self
                            .resolve_type_expr_ident(inner, Some(fctx))
                            .as_deref()
                            == Some("Array") =>
                        {
                            type_args.first().and_then(|a| match a {
                                TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                                _ => None,
                            })
                        }
                        _ => match expected_ty {
                            Some(CgTy::DmArray(inner)) => Some((**inner).clone()),
                            _ => None,
                        },
                    }
                } else if is_empty_lit {
                    match expected_ty {
                        Some(CgTy::DmArray(inner)) => Some((**inner).clone()),
                        _ => None,
                    }
                } else {
                    return None;
                }?;

                let arr_ty = CgTy::DmArray(Box::new(elem_ty.clone()));
                let elem_sz = elem_ty
                    .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                    .max(1);
                let sz = self.opts.target.size_ty();
                let slot_val = self.alloc_agg(&arr_ty);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_array_with_capacity(ptr {}, {sz} {elem_sz}, {sz} {cap})",
                    slot_val.reg
                )
                .unwrap();
                self.emit_array_init_assumes(&slot_val.reg, Some(&cap.to_string()));
                let slot = LocalSlot {
                    ptr: slot_val.reg,
                    ty: arr_ty,
                };
                self.register_owned_local(name, &slot, fctx);
                Some(slot)
            }
            demantoid_opt::ContainerAllocHint::StringPreReserve(cap) if cap > 0 => {
                let is_empty_str = match &value.kind {
                    ExprKind::StringLit(s) => s.is_empty(),
                    ExprKind::Call { callee, args, .. } if args.is_empty() => {
                        matches!(
                            &callee.kind,
                            ExprKind::FieldAccess { base, field, .. }
                                if field == "new" && matches!(&base.kind, ExprKind::Ident(n) if n == "String")
                        )
                    }
                    _ => false,
                };
                if !is_empty_str {
                    return None;
                }
                if let Some(exp) = expected_ty {
                    if *exp != CgTy::DmString {
                        return None;
                    }
                }
                let slot_val = self.alloc_agg(&CgTy::DmString);
                writeln!(
                    self.body_ir,
                    "  call void @dm_rt_string_with_capacity(ptr {}, i64 {cap})",
                    slot_val.reg
                )
                .unwrap();
                let slot = LocalSlot {
                    ptr: slot_val.reg,
                    ty: CgTy::DmString,
                };
                self.register_owned_local(name, &slot, fctx);
                Some(slot)
            }
            _ => None,
        }
    }

    /// Attempt to promote a small non-escaping constant-capacity `Array[T]` local onto the
    /// stack (`alloca [K x elem_ll]`), initializing the `%DmArray` header inline and skipping
    /// `@dm_rt_array_with_capacity` and `@dm_array_free`.
    pub(crate) fn try_emit_stack_promoted_array(
        &mut self,
        name: &str,
        value: &Expr,
        expected_arr_ty: Option<&CgTy>,
        fctx: &mut FnEmitCtx,
    ) -> Option<LocalSlot> {
        if self.opts.opt_level == OptLevel::O0 {
            return None;
        }
        let &cap = fctx.stack_promoted_arrays.get(name)?;
        if cap == 0 {
            return None;
        }

        // Case A: `Array[T].with_capacity(K)`
        if let ExprKind::Call { callee, args, .. } = &value.kind {
            if args.len() == 1 {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if field == "with_capacity" {
                        let elem_ty = match &base.kind {
                            ExprKind::Call {
                                callee: inner,
                                type_args,
                                ..
                            } if self
                                .resolve_type_expr_ident(inner, Some(fctx))
                                .as_deref()
                                == Some("Array") =>
                            {
                                type_args
                                    .first()
                                    .and_then(|a| match a {
                                        TypeArg::Type(t) => Some(self.lower_type(t, &fctx.subst)),
                                        _ => None,
                                    })
                                    .unwrap_or(CgTy::I64)
                            }
                            ExprKind::Ident(n) if n == "Array" => match expected_arr_ty {
                                Some(CgTy::DmArray(t)) => (**t).clone(),
                                _ => CgTy::I64,
                            },
                            _ => return None,
                        };
                        if self.is_droppable(&elem_ty)
                            || !self.can_direct_gep_array_elem_checked(&elem_ty)
                        {
                            return None;
                        }
                        let esz = elem_ty
                            .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                            .max(1);
                        let total_bytes = cap.checked_mul(esz)?;
                        if total_bytes > 4096 {
                            return None;
                        }
                        let al = elem_ty
                            .llvm_align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                            .max(1);
                        let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                        let sz = self.opts.target.size_ty();
                        let hdr_tbaa = self.tbaa_dm_array_hdr_md();

                        let buf = self.fresh_tmp();
                        let arr = self.fresh_tmp();
                        writeln!(
                            self.entry_allocas,
                            "  {buf} = alloca [{cap} x {elem_ll}], align {al}"
                        )
                        .unwrap();
                        writeln!(self.entry_allocas, "  {arr} = alloca %DmArray").unwrap();

                        let len_gep = self.fresh_tmp();
                        let cap_gep = self.fresh_tmp();
                        let esz_gep = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  store ptr {buf}, ptr {arr}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {arr}, i32 0, i32 1"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  store {sz} 0, ptr {len_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {cap_gep} = getelementptr inbounds nuw %DmArray, ptr {arr}, i32 0, i32 2"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  store {sz} {cap}, ptr {cap_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {esz_gep} = getelementptr inbounds nuw %DmArray, ptr {arr}, i32 0, i32 3"
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  store {sz} {esz}, ptr {esz_gep}, !tbaa !{hdr_tbaa}"
                        )
                        .unwrap();
                        self.emit_array_init_assumes(&arr, Some(&cap.to_string()));
                        self.emit_assume_ptr_bundles(&buf, al, Some(total_bytes));
                        fctx.active_stack_promoted_arrays.insert(name.to_string());
                        return Some(LocalSlot {
                            ptr: arr,
                            ty: CgTy::DmArray(Box::new(elem_ty)),
                        });
                    }
                }
            }
        }

        // Case B: Array literal `[e0, e1, ..., e_{K-1}]`
        if let ExprKind::ArrayLit(elems) = &value.kind {
            if elems.len() == cap && !elems.iter().any(|e| matches!(e.kind, ExprKind::Spread(_))) {
                let mut eval_vals = Vec::with_capacity(elems.len());
                let exp_elem = match expected_arr_ty {
                    Some(CgTy::DmArray(t)) => Some((**t).clone()),
                    _ => None,
                };
                for e in elems {
                    let prev = fctx.expected_ty.take();
                    fctx.expected_ty = exp_elem.clone();
                    let v = self.emit_expr(e, fctx);
                    fctx.expected_ty = prev;
                    eval_vals.push(v);
                }
                let elem_ty = exp_elem
                    .or_else(|| eval_vals.first().map(|v| v.ty.clone()))
                    .unwrap_or(CgTy::I64);
                if self.is_droppable(&elem_ty) || !self.can_direct_gep_array_elem_checked(&elem_ty)
                {
                    return None;
                }
                let esz = elem_ty
                    .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                    .max(1);
                let total_bytes = cap.checked_mul(esz)?;
                if total_bytes > 4096 {
                    return None;
                }
                let al = elem_ty
                    .llvm_align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                    .max(1);
                let elem_ll = elem_ty.llvm_slot_name(self.opts.target);
                let sz = self.opts.target.size_ty();
                let hdr_tbaa = self.tbaa_dm_array_hdr_md();

                let buf = self.fresh_tmp();
                let arr = self.fresh_tmp();
                writeln!(
                    self.entry_allocas,
                    "  {buf} = alloca [{cap} x {elem_ll}], align {al}"
                )
                .unwrap();
                writeln!(self.entry_allocas, "  {arr} = alloca %DmArray").unwrap();

                for (i, v) in eval_vals.into_iter().enumerate() {
                    let cv = self.coerce_val(v, &elem_ty);
                    let egep = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {egep} = getelementptr inbounds nuw [{cap} x {elem_ll}], ptr {buf}, i64 0, i64 {i}"
                    )
                    .unwrap();
                    self.store_into_ptr(&egep, &cv);
                }

                let len_gep = self.fresh_tmp();
                let cap_gep = self.fresh_tmp();
                let esz_gep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  store ptr {buf}, ptr {arr}, !tbaa !{hdr_tbaa}"
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {arr}, i32 0, i32 1"
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  store {sz} {cap}, ptr {len_gep}, !tbaa !{hdr_tbaa}"
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  {cap_gep} = getelementptr inbounds nuw %DmArray, ptr {arr}, i32 0, i32 2"
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  store {sz} {cap}, ptr {cap_gep}, !tbaa !{hdr_tbaa}"
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  {esz_gep} = getelementptr inbounds nuw %DmArray, ptr {arr}, i32 0, i32 3"
                )
                .unwrap();
                writeln!(
                    self.body_ir,
                    "  store {sz} {esz}, ptr {esz_gep}, !tbaa !{hdr_tbaa}"
                )
                .unwrap();
                self.emit_assume_ptr_bundles(&buf, al, Some(total_bytes));
                fctx.active_stack_promoted_arrays.insert(name.to_string());
                return Some(LocalSlot {
                    ptr: arr,
                    ty: CgTy::DmArray(Box::new(elem_ty)),
                });
            }
        }
        None
    }

    /// Recognize simple `arr.len` field access expression and return `arr` ident name.
    pub(crate) fn match_arr_len_ident(expr: &Expr) -> Option<&str> {
        match &expr.kind {
            ExprKind::FieldAccess { base, field, .. } if field == "len" => match &base.kind {
                ExprKind::Ident(n) => Some(n.as_str()),
                _ => None,
            },
            ExprKind::Call { callee, args, .. } if args.is_empty() => {
                Self::match_arr_len_ident(callee)
            }
            _ => None,
        }
    }

    /// Extract verified `(arr_name, idx_name)` pairs proven `0 <= idx < arr.len` from
    /// `requires` contracts on a verified function (`allow_verified_opts`).
    pub(crate) fn extract_verified_in_bounds(
        &self,
        contracts: &[ContractClause],
        meta: &FnMeta,
        opt_info: Option<&FnOptInfo>,
    ) -> HashSet<(String, String)> {
        let mut nonneg_vars: HashSet<String> = HashSet::new();
        let mut upper_pairs: Vec<(String, String)> = Vec::new();
        let mutated = opt_info.map(|i| &i.mutated_params);
        let param_bounds = opt_info.map(|i| &i.param_bounds);

        for (mode, pname, pty) in &meta.params {
            if *mode == ParamMode::Mut || mutated.is_some_and(|m| m.contains(pname)) {
                continue;
            }
            if pty.is_unsigned() {
                nonneg_vars.insert(pname.clone());
            } else if let Some(b) = param_bounds.and_then(|m| m.get(pname)) {
                if b.min >= 0 {
                    nonneg_vars.insert(pname.clone());
                }
            }
        }

        for c in contracts {
            if !matches!(c.kind, ContractKind::Requires) {
                continue;
            }
            for part in split_conjunctions(&c.expr) {
                if let ExprKind::Binary { op, left, right } = &part.kind {
                    match op {
                        BinOp::Ge => {
                            if let ExprKind::Ident(v) = &left.kind {
                                if self.eval_const_i64(right).is_some_and(|k| k >= 0) {
                                    nonneg_vars.insert(v.clone());
                                }
                            }
                        }
                        BinOp::Gt => {
                            if let ExprKind::Ident(v) = &left.kind {
                                if self.eval_const_i64(right).is_some_and(|k| k >= -1) {
                                    nonneg_vars.insert(v.clone());
                                }
                            } else if let (Some(arr), ExprKind::Ident(idx)) =
                                (Self::match_arr_len_ident(left), &right.kind)
                            {
                                upper_pairs.push((arr.to_string(), idx.clone()));
                            }
                        }
                        BinOp::Le => {
                            if let ExprKind::Ident(v) = &right.kind {
                                if self.eval_const_i64(left).is_some_and(|k| k >= 0) {
                                    nonneg_vars.insert(v.clone());
                                }
                            }
                        }
                        BinOp::Lt => {
                            if let ExprKind::Ident(v) = &right.kind {
                                if self.eval_const_i64(left).is_some_and(|k| k >= -1) {
                                    nonneg_vars.insert(v.clone());
                                }
                            }
                            if let (ExprKind::Ident(idx), Some(arr)) =
                                (&left.kind, Self::match_arr_len_ident(right))
                            {
                                upper_pairs.push((arr.to_string(), idx.clone()));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        let mut out = HashSet::new();
        for (arr, idx) in upper_pairs {
            if !nonneg_vars.contains(&idx) {
                continue;
            }
            let idx_immutable = meta.params.iter().any(|(m, n, t)| {
                n == &idx
                    && *m != ParamMode::Mut
                    && t.is_int()
                    && !mutated.is_some_and(|mp| mp.contains(n))
            });
            let arr_borrowed = meta
                .params
                .iter()
                .any(|(m, n, t)| n == &arr && *m == ParamMode::Borrow && matches!(t, CgTy::DmArray(_)));
            if idx_immutable && arr_borrowed {
                out.insert((arr, idx));
            }
        }
        out
    }

    /// Check if a verified `requires` clause proves `arr.len > 0` or `arr.len >= K` (K >= 1)
    /// and emit assume operand bundles (`"align"`, `"nonnull"`, `"dereferenceable"`) on `arr`'s
    /// data pointer instead of an ephemeral `icmp` chain.
    pub(crate) fn try_emit_verified_ptr_bundle_assume(
        &mut self,
        part: &Expr,
        meta: &FnMeta,
        fctx: &FnEmitCtx,
    ) -> bool {
        let ExprKind::Binary { op, left, right } = &part.kind else {
            return false;
        };
        // 1. `p != nil` / `nil != p` on a RawPtr parameter -> `["nonnull"(ptr %p)]`
        if *op == BinOp::Ne {
            let raw_ptr_param = match (&left.kind, &right.kind) {
                (ExprKind::Ident(n), ExprKind::Nil) | (ExprKind::Nil, ExprKind::Ident(n)) => {
                    meta.params
                        .iter()
                        .find(|(_, pn, pt)| pn == n && matches!(pt, CgTy::RawPtr))
                        .map(|(_, pn, _)| pn.clone())
                }
                _ => None,
            };
            if let Some(pname) = raw_ptr_param {
                if let Some(slot) = fctx.locals.get(&pname) {
                    let pval = self.fresh_tmp();
                    writeln!(self.body_ir, "  {pval} = load ptr, ptr {}", slot.ptr).unwrap();
                    self.emit_assume_ptr_bundles(&pval, 1, None);
                    return true;
                }
            }
        }
        // 2. `arr.len > 0` or `arr.len >= K` (K >= 1) on a `DmArray[T]` parameter
        let arr_min_elems: Option<(&str, usize)> = match op {
            BinOp::Gt => {
                if let (Some(arr), Some(k)) =
                    (Self::match_arr_len_ident(left), self.eval_const_i64(right))
                {
                    if k >= 0 {
                        Some((arr, (k + 1) as usize))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            BinOp::Ge => {
                if let (Some(arr), Some(k)) =
                    (Self::match_arr_len_ident(left), self.eval_const_i64(right))
                {
                    if k >= 1 {
                        Some((arr, k as usize))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            BinOp::Lt => {
                if let (Some(k), Some(arr)) =
                    (self.eval_const_i64(left), Self::match_arr_len_ident(right))
                {
                    if k >= 0 {
                        Some((arr, (k + 1) as usize))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            BinOp::Le => {
                if let (Some(k), Some(arr)) =
                    (self.eval_const_i64(left), Self::match_arr_len_ident(right))
                {
                    if k >= 1 {
                        Some((arr, k as usize))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some((arr_name, min_elems)) = arr_min_elems {
            if let Some(slot) = fctx.locals.get(arr_name) {
                if let CgTy::DmArray(elem_ty) = &slot.ty {
                    let esz = elem_ty
                        .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                        .max(1);
                    let al = elem_ty
                        .llvm_align_of(self.opts.target_spec(), &self.structs, &self.payload_enums)
                        .max(1);
                    let hdr_tbaa = self.tbaa_dm_array_hdr_md();
                    let data_ptr = self.fresh_tmp();
                    writeln!(
                        self.body_ir,
                        "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                        slot.ptr
                    )
                    .unwrap();
                    let deref_bytes = min_elems.checked_mul(esz);
                    self.emit_assume_ptr_bundles(&data_ptr, al, deref_bytes);
                    // Also keep the scalar `len >= min_elems` assume for SCEV/BCE!
                    return false;
                }
            }
        }
        false
    }

    /// Allocate a fresh pair of disjoint LLVM alias-scope list metadata IDs
    /// `(list_a, list_b)` backed by a unique `distinct` domain, for runtime-verified
    /// non-overlapping array buffers in versioned fast loops.
    pub(crate) fn alloc_noalias_pair_mds(&mut self) -> (usize, usize) {
        let dom = self.next_md_id;
        let scope_a = dom + 1;
        let scope_b = dom + 2;
        let list_a = dom + 3;
        let list_b = dom + 4;
        self.next_md_id += 5;
        self.loop_md_nodes
            .push(format!("!{dom} = distinct !{{!{dom}}}"));
        self.loop_md_nodes
            .push(format!("!{scope_a} = distinct !{{!{scope_a}, !{dom}}}"));
        self.loop_md_nodes
            .push(format!("!{scope_b} = distinct !{{!{scope_b}, !{dom}}}"));
        self.loop_md_nodes
            .push(format!("!{list_a} = !{{!{scope_a}}}"));
        self.loop_md_nodes
            .push(format!("!{list_b} = !{{!{scope_b}}}"));
        (list_a, list_b)
    }

    /// Emit `@llvm.assume` postconditions immediately after `dm_rt_array_with_capacity`
    /// or `dm_rt_array_new` so LLVM knows `arr.len == 0` and (for `with_capacity`)
    /// `arr.cap >= req_cap` at `opt_level >= O2`.
    pub(crate) fn emit_array_init_assumes(&mut self, arr_ptr: &str, min_cap: Option<&str>) {
        if self.opts.opt_level.llvm_numeric() < 2 {
            return;
        }
        let sz = self.opts.target.size_ty();
        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
        let len_gep = self.fresh_tmp();
        let len_val = self.fresh_tmp();
        let len_zero = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {arr_ptr}, i32 0, i32 1"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}"
        )
        .unwrap();
        writeln!(self.body_ir, "  {len_zero} = icmp eq {sz} {len_val}, 0").unwrap();
        writeln!(self.body_ir, "  call void @llvm.assume(i1 {len_zero})").unwrap();

        if let Some(req_cap) = min_cap {
            let cap_gep = self.fresh_tmp();
            let cap_val = self.fresh_tmp();
            let cap_ok = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {cap_gep} = getelementptr inbounds nuw %DmArray, ptr {arr_ptr}, i32 0, i32 2"
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {cap_val} = load {sz}, ptr {cap_gep}, !tbaa !{hdr_tbaa}"
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {cap_ok} = icmp uge {sz} {cap_val}, {req_cap}"
            )
            .unwrap();
            writeln!(self.body_ir, "  call void @llvm.assume(i1 {cap_ok})").unwrap();
        }
    }

    /// Emit `@llvm.assume` postconditions immediately after `Array[T].filled(n, val)`
    /// so LLVM knows `arr.len == n` and `arr.cap >= n` at `opt_level >= O2`.
    pub(crate) fn emit_array_filled_assumes(&mut self, arr_ptr: &str, expected_len: &str) {
        if self.opts.opt_level.llvm_numeric() < 2 {
            return;
        }
        let sz = self.opts.target.size_ty();
        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
        let len_gep = self.fresh_tmp();
        let len_val = self.fresh_tmp();
        let len_ok = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {arr_ptr}, i32 0, i32 1"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {len_ok} = icmp eq {sz} {len_val}, {expected_len}"
        )
        .unwrap();
        writeln!(self.body_ir, "  call void @llvm.assume(i1 {len_ok})").unwrap();

        let cap_gep = self.fresh_tmp();
        let cap_val = self.fresh_tmp();
        let cap_ok = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {cap_gep} = getelementptr inbounds nuw %DmArray, ptr {arr_ptr}, i32 0, i32 2"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {cap_val} = load {sz}, ptr {cap_gep}, !tbaa !{hdr_tbaa}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {cap_ok} = icmp uge {sz} {cap_val}, {expected_len}"
        )
        .unwrap();
        writeln!(self.body_ir, "  call void @llvm.assume(i1 {cap_ok})").unwrap();
    }

    pub(crate) fn intern_target_feature_attr(&mut self, llvm_features: &str) -> String {
        let mut parts = vec!["nounwind".to_string()];
        if self.freestanding && self.opts.target == TargetArch::X86_64 {
            parts.push("noredzone".to_string());
        }
        if self.freestanding && self.opts.target_os == TargetOs::Windows {
            parts.push("noimplicitfloat".to_string());
            parts.push("\"probe-stack\"=\"__chkstk\"".to_string());
        }
        if self.opts.opt_level.is_minsize() {
            parts.push("minsize".to_string());
            parts.push("optsize".to_string());
        } else if self.opts.opt_level.is_size() {
            parts.push("optsize".to_string());
        }
        if self.opts.opt_level.llvm_numeric() >= 2 {
            parts.push("\"no-trapping-math\"=\"true\"".to_string());
        }
        if !llvm_features.is_empty() {
            // x86_64 SHA-NI instructions (`sha256rnds2`, `sha256msg1/2`) have no VEX encoding;
            // mixing them with 256-bit AVX/YMM instructions (e.g. under `-O3 -mcpu=native`)
            // triggers severe ~70-cycle AVX<->SSE transition stalls on every round.
            // Disable AVX inside `+sha`-only functions unless AVX was explicitly requested.
            let has_sha = llvm_features.split(',').any(|t| t == "+sha");
            let wants_avx = llvm_features
                .split(',')
                .any(|t| t == "+avx" || t == "+avx2" || t.starts_with("+avx512"));
            if self.opts.target == TargetArch::X86_64 && has_sha && !wants_avx {
                // Keep all vector instructions 128-bit (`%xmm`) inside SHA-NI functions so
                // 256-bit `%ymm` ops never dirty the upper YMM half before legacy non-VEX
                // `sha256rnds2` instructions (which causes ~12x slowdown under `-O3 -mcpu=native`).
                parts.push("\"prefer-vector-width\"=\"128\"".to_string());
                parts.push("\"min-legal-vector-width\"=\"128\"".to_string());
            }
            parts.push(format!("\"target-features\"=\"{llvm_features}\""));
        }
        let key = parts.join(" ");
        if let Some(&id) = self.extra_attr_map.get(&key) {
            return format!("#{id}");
        }
        let id = 20 + self.extra_attr_groups.len();
        self.extra_attr_groups.push(key.clone());
        self.extra_attr_map.insert(key, id);
        format!("#{id}")
    }

    pub(crate) fn has_active_cpu_feature(&self, fctx: &FnEmitCtx, feat: &str) -> bool {
        let f_low = feat.to_ascii_lowercase();
        if fctx
            .active_cpu_features
            .iter()
            .any(|af| af.eq_ignore_ascii_case(&f_low))
        {
            return true;
        }
        // Check static CLI `--features` or `--cpu` presets
        let tok = format!("+{f_low}");
        self.opts
            .features
            .iter()
            .any(|ft| ft.eq_ignore_ascii_case(&tok) || ft.eq_ignore_ascii_case(&f_low))
    }

}
