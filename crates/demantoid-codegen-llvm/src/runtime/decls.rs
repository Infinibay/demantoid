use std::collections::HashSet;
use std::fmt::Write as _;

use demantoid_ast::*;

use crate::*;

impl LlvmCodegen {
    pub(crate) fn write_runtime_decls(&self, out: &mut String) -> HashSet<String> {
        let sz = self.opts.target.size_ty();
        let decls = format!(
            r#"declare void @dm_rt_string_from_static(ptr captures(none), ptr readonly, {sz}) #4
declare void @dm_rt_string_from_bytes(ptr captures(none), ptr readonly captures(none), {sz}) #12
declare void @dm_rt_string_new(ptr captures(none)) #3
declare void @dm_rt_string_with_capacity(ptr captures(none), i64) #12
declare void @dm_rt_alloc_set_profile(i8) #0
declare void @dm_rt_string_push_str(ptr captures(none), ptr readonly captures(none)) #0
declare void @dm_rt_string_push_bytes(ptr captures(none), ptr readonly captures(none), {sz}) #9
declare void @dm_rt_string_push_byte(ptr captures(none), i8) #12
declare void @dm_rt_string_push_char(ptr captures(none), i32) #12
declare void @dm_rt_string_push_i64(ptr captures(none), i64) #12
declare void @dm_rt_string_push_u64(ptr captures(none), i64) #12
declare void @dm_rt_string_push_i128(ptr captures(none), i64, i64) #12
declare void @dm_rt_string_push_u128(ptr captures(none), i64, i64) #12
declare void @dm_rt_string_push_f64(ptr captures(none), double) #12
declare void @dm_rt_string_push_bool(ptr captures(none), i32) #12
declare void @dm_rt_string_clear(ptr captures(none)) #12
declare void @dm_rt_string_reserve(ptr captures(none), i64) #12
declare void @dm_rt_string_truncate(ptr captures(none), i64) #12
declare void @dm_rt_string_as_str(ptr captures(none), ptr readonly) #4
declare void @dm_rt_string_clone(ptr captures(none), ptr readonly captures(none)) #12
declare void @dm_rt_string_drop(ptr captures(none)) #12
declare {sz} @dm_rt_str_len(ptr) #2
declare i1 @dm_rt_str_is_empty(ptr) #2
declare i1 @dm_rt_str_is_blank(ptr) #5
declare i1 @dm_rt_str_eq(ptr, ptr) #5
declare void @dm_rt_str_trim(ptr, ptr) #6
declare i1 @dm_rt_str_starts_with(ptr, ptr) #5
declare i1 @dm_rt_str_ends_with(ptr, ptr) #5
declare i1 @dm_rt_str_contains(ptr, ptr) #5
declare i64 @dm_rt_str_index_of_char(ptr, i32) #5
declare i64 @dm_rt_str_index_of_str(ptr, ptr) #5
declare void @dm_rt_str_strip_prefix(ptr, ptr, ptr) #6
declare void @dm_rt_str_strip_suffix(ptr, ptr, ptr) #6
declare void @dm_rt_str_slice(ptr, ptr, {sz}, {sz}) #4
declare void @dm_rt_str_take_chars(ptr, ptr, {sz}) #6
declare i8 @dm_rt_str_byte_at(ptr, {sz}) #10
declare void @dm_rt_str_to_string(ptr, ptr) #10
declare void @dm_rt_str_upcase(ptr, ptr) #10
declare void @dm_rt_str_downcase(ptr, ptr) #10
declare i64 @dm_rt_str_parse_i64(ptr) #5
declare void @dm_rt_str_concat(ptr, ptr, ptr) #10
declare void @dm_rt_array_new(ptr captures(none), {sz}) #3
declare void @dm_rt_array_with_capacity(ptr captures(none), {sz}, {sz}) #10
declare void @dm_rt_array_filled_zero(ptr captures(none), {sz}, {sz}) #12
declare void @dm_rt_array_extend_bytes(ptr captures(none), ptr readonly captures(none), {sz}) #12
declare void @dm_array_push(ptr captures(none), ptr readonly captures(none)) #12
declare void @dm_rt_array_grow_one(ptr captures(none)) #13
declare i1 @dm_array_pop(ptr captures(none), ptr captures(none)) #7
declare ptr @dm_array_get_ptr(ptr captures(none), {sz}) #10
declare {sz} @dm_array_len(ptr captures(none)) #2
declare void @dm_array_reverse(ptr captures(none)) #0
declare void @dm_array_free(ptr captures(none)) #9
declare ptr @dm_rt_array_data_ptr(ptr captures(none)) #2
declare void @dm_rt_array_resize_u8(ptr captures(none), {sz}) #0
declare void @dm_rt_bytes_to_array(ptr captures(none), ptr captures(none)) #10
declare ptr @dm_rt_box_alloc({sz}) #10
declare void @dm_rt_box_free(ptr) #9
declare void @dm_rt_pool_new(ptr, {sz}) #3
declare void @dm_rt_pool_insert(ptr, ptr, ptr) #0
declare i1 @dm_rt_pool_contains(ptr, ptr) #5
declare ptr @dm_rt_pool_get_ptr(ptr, ptr) #10
declare ptr @dm_rt_pool_try_get_ptr(ptr, ptr) #5
declare i1 @dm_rt_pool_remove(ptr, ptr) #7
declare i1 @dm_rt_pool_take(ptr, ptr, ptr) #7
declare ptr @dm_rt_pool_next_live(ptr, ptr, ptr) #7
declare i1 @dm_rt_pool_pair_ptrs(ptr, ptr, ptr, ptr, ptr) #7
declare {sz} @dm_pool_len(ptr) #2
declare void @dm_pool_free(ptr) #9
declare ptr @dm_shared_new(ptr, {sz}, {sz}, ptr) #10
declare ptr @dm_shared_retain(ptr) #10
declare void @dm_shared_release(ptr) #10
declare ptr @dm_shared_get_ptr(ptr) #2
declare i64 @dm_shared_strong_count(ptr) #10
declare zeroext i1 @dm_shared_ptr_eq(ptr, ptr) #5
declare ptr @dm_region_new({sz}) #10
declare ptr @dm_region_alloc(ptr, {sz}, {sz}) #10
declare void @dm_rt_region_alloc_string(ptr, ptr, ptr) #10
declare {sz} @dm_region_used(ptr) #2
declare void @dm_region_free(ptr) #9
declare void @dm_rt_puts_str(ptr) #8
declare void @dm_rt_print_str(ptr) #8
declare void @dm_rt_eputs_str(ptr) #8
declare void @dm_rt_eprint_str(ptr) #10
declare void @dm_puts_i64(i64) #8
declare void @dm_puts_u64(i64) #8
declare void @dm_puts_i128(i64, i64) #8
declare void @dm_puts_u128(i64, i64) #8
declare void @dm_puts_f64(double) #9
declare void @dm_puts_bool(i32) #8
declare i64 @dm_cpu_feature_mask() #5
declare zeroext i1 @dm_cpu_has_feature(ptr) #5
declare zeroext i1 @dm_cpu_mask_matches(i64) #5
declare void @dm_cpu_spin_hint() #0
declare i64 @dm_cpu_cycles() #0
declare i64 @dm_gpu_available() #0
declare i64 @dm_gpu_device_count() #0
declare i64 @dm_gpu_backend_kind() #0
declare i64 @dm_gpu_capability_mask() #0
declare zeroext i1 @dm_gpu_has_capability(ptr) #0
declare void @dm_gpu_device_name(ptr) #0
declare void @dm_gpu_backend_name(ptr) #0
declare i64 @dm_gpu_vram_bytes() #0
declare i64 @dm_gpu_subgroup_size() #0
declare ptr @dm_gpu_alloc(i64) #0
declare void @dm_gpu_free(ptr) #0
declare void @dm_gpu_copy_h2d(ptr, ptr, i64) #0
declare void @dm_gpu_copy_d2h(ptr, ptr, i64) #0
declare void @dm_gpu_copy_d2d(ptr, ptr, i64) #0
declare void @dm_gpu_memset_zero(ptr, i64) #0
declare void @dm_gpu_sync() #0
declare i64 @dm_gpu_launch_kernel(ptr, {sz}, ptr, {sz}, ptr, {sz}, ptr, {sz}, i32, i32, i32, i32, i32, i32, ptr, ptr, {sz}, ptr) #0
declare i8 @dm_f32_to_f8e4m3(float) #1
declare float @dm_f8e4m3_to_f32(i8) #1
declare i8 @dm_f32_to_f8e5m2(float) #1
declare float @dm_f8e5m2_to_f32(i8) #1
declare i8 @dm_f32_to_f4e2m1(float) #1
declare float @dm_f4e2m1_to_f32(i8) #1
declare i8 @dm_fp4x2_pack(i8, i8) #1
declare i8 @dm_fp4x2_lo(i8) #1
declare i8 @dm_fp4x2_hi(i8) #1
declare void @dm_mem_stream_copy(ptr, ptr, {sz}) #7
declare void @dm_rt_file_read(ptr, ptr) #0
declare i32 @dm_rt_file_write(ptr, ptr) #0
declare i32 @dm_rt_file_exists(ptr) #0
declare i32 @dm_rt_file_append(ptr, ptr) #0
declare i32 @dm_rt_file_remove(ptr) #0
declare i64 @dm_rt_file_size(ptr) #0
declare double @dm_f64_sqrt(double) #1
declare double @dm_f64_cbrt(double) #1
declare double @dm_f64_sin(double) #1
declare double @dm_f64_cos(double) #1
declare double @dm_f64_tan(double) #1
declare double @dm_f64_atan2(double, double) #1
declare double @dm_f64_exp(double) #1
declare double @dm_f64_ln(double) #1
declare double @dm_f64_log2(double) #1
declare double @dm_f64_log10(double) #1
declare double @dm_f64_pow(double, double) #1
declare double @dm_f64_floor(double) #1
declare double @dm_f64_ceil(double) #1
declare double @dm_f64_round(double) #1
declare double @dm_f64_abs(double) #1
declare double @dm_f64_fmod(double, double) #1
declare i1 @dm_f64_is_nan(double) #1
declare i1 @dm_f64_is_finite(double) #1
declare double @dm_rt_str_parse_f64(ptr) #9
declare void @dm_rt_f64_format(ptr, double, i32) #9
declare i64 @dm_u64_popcount(i64) #1
declare i64 @dm_u64_clz(i64) #1
declare i64 @dm_u64_ctz(i64) #1
declare i64 @dm_u64_bswap(i64) #1
declare i32 @dm_u32_bswap(i32) #1
declare i64 @dm_rt_time_now_ms() #8
declare i64 @dm_rt_time_monotonic_ns() #8
declare void @dm_rt_sleep_ns(i64) #0
declare void @dm_rt_init_args(i32, ptr) #0
declare i64 @dm_rt_args_count() #0
declare void @dm_rt_args_get(ptr, i64) #0
declare void @dm_rt_env_get(ptr, ptr) #0
declare i1 @dm_rt_env_has(ptr) #0
declare i1 @dm_rt_str_eq_ci(ptr, ptr) #5
declare i64 @dm_rt_str_rindex_of_char(ptr, i32) #5
declare i64 @dm_rt_str_rindex_of_str(ptr, ptr) #5
declare void @dm_array_clear(ptr captures(none)) #4
declare ptr @dm_string_as_cstr(ptr) #5
declare ptr @dm_rt_str_as_ptr(ptr) #2
declare void @dm_rt_ffi_from_cstr(ptr, ptr) #10
declare void @dm_rt_ffi_bytes_from_ptr(ptr, ptr, {sz}) #3
declare void @dm_rt_ffi_string_from_ptr(ptr, ptr, {sz}) #10
declare {sz} @dm_rt_ffi_cstr_len(ptr) #5
declare ptr @dm_rt_ffi_alloc({sz}) #10
declare void @dm_rt_ffi_free(ptr) #9
declare ptr @dm_task_spawn(ptr, ptr) #0
declare ptr @dm_io_spawn(ptr, ptr) #0
declare void @dm_task_join(ptr) #0
declare i64 @dm_par_num_threads() #0
declare void @dm_par_for(i64, i64, i64, ptr, ptr) #0
declare i64 @dm_par_reduce_i64(i64, i64, i64, i64, ptr, ptr, ptr) #0
declare double @dm_par_reduce_f64(i64, i64, i64, double, ptr, ptr, ptr) #0
declare i64 @dm_combine_add_i64(i64, i64) #1
declare i64 @dm_combine_mul_i64(i64, i64) #1
declare double @dm_combine_add_f64(double, double) #1
declare double @dm_combine_mul_f64(double, double) #1
declare void @llvm.memcpy.p0.p0.{sz}(ptr, ptr, {sz}, i1)
declare void @llvm.memset.p0.{sz}(ptr, i8, {sz}, i1)
declare i64 @llvm.ctpop.i64(i64)
declare i64 @llvm.ctlz.i64(i64, i1 immarg)
declare i64 @llvm.cttz.i64(i64, i1 immarg)
declare i64 @llvm.bswap.i64(i64)
declare i32 @llvm.bswap.i32(i32)
declare double @llvm.sqrt.f64(double)
declare double @llvm.fabs.f64(double)
declare i64 @llvm.fptosi.sat.i64.f64(double)
declare i64 @llvm.fptoui.sat.i64.f64(double)
declare i32 @llvm.fptosi.sat.i32.f64(double)
declare i32 @llvm.fptoui.sat.i32.f64(double)
declare i16 @llvm.fptosi.sat.i16.f64(double)
declare i16 @llvm.fptoui.sat.i16.f64(double)
declare i8 @llvm.fptosi.sat.i8.f64(double)
declare i8 @llvm.fptoui.sat.i8.f64(double)
declare i64 @llvm.fptosi.sat.i64.f32(float)
declare i64 @llvm.fptoui.sat.i64.f32(float)
declare i32 @llvm.fptosi.sat.i32.f32(float)
declare i32 @llvm.fptoui.sat.i32.f32(float)
declare i16 @llvm.fptosi.sat.i16.f32(float)
declare i16 @llvm.fptoui.sat.i16.f32(float)
declare i8 @llvm.fptosi.sat.i8.f32(float)
declare i8 @llvm.fptoui.sat.i8.f32(float)
declare double @llvm.floor.f64(double)
declare double @llvm.ceil.f64(double)
declare double @llvm.round.f64(double)
declare <4 x double> @llvm.fma.v4f64(<4 x double>, <4 x double>, <4 x double>)
declare <4 x float> @llvm.fma.v4f32(<4 x float>, <4 x float>, <4 x float>)
declare double @llvm.vector.reduce.fadd.v4f64(double, <4 x double>)
declare float @llvm.vector.reduce.fadd.v4f32(float, <4 x float>)
declare i32 @llvm.vector.reduce.add.v4i32(<4 x i32>)
declare <4 x double> @llvm.minnum.v4f64(<4 x double>, <4 x double>)
declare <4 x double> @llvm.maxnum.v4f64(<4 x double>, <4 x double>)
declare <16 x i8> @llvm.umin.v16i8(<16 x i8>, <16 x i8>)
declare <16 x i8> @llvm.umax.v16i8(<16 x i8>, <16 x i8>)
declare void @llvm.assume(i1)"#
        );
        let mut declared = HashSet::new();
        if !self.freestanding {
            writeln!(out, "declare i32 @memcmp(ptr, ptr, {sz}) #5").unwrap();
            declared.insert("memcmp".to_string());
        }
        if !(self.freestanding && self.panic_handler_sym.is_some()) {
            writeln!(out, "declare void @dm_rt_array_oob_abort({sz}, {sz}) #11").unwrap();
            writeln!(out, "declare void @dm_rt_oob_abort_at(i64, i64, ptr, i32) #11").unwrap();
            writeln!(out, "declare void @dm_rt_panic_at(ptr, ptr, i32) #11").unwrap();
            writeln!(out, "declare void @dm_contract_fail(ptr, ptr, ptr) #11").unwrap();
            writeln!(out, "declare void @dm_rt_contract_fail_at(ptr, ptr, ptr, i32) #11").unwrap();
            declared.insert("dm_rt_array_oob_abort".to_string());
            declared.insert("dm_rt_oob_abort_at".to_string());
            declared.insert("dm_rt_panic_at".to_string());
            declared.insert("dm_contract_fail".to_string());
            declared.insert("dm_rt_contract_fail_at".to_string());
        }
        for line in decls.lines() {
            if let Some(at_pos) = line.find('@') {
                let rest = &line[at_pos + 1..];
                if let Some(paren_pos) = rest.find('(') {
                    declared.insert(rest[..paren_pos].to_string());
                }
            }
        }
        out.push_str(&decls);
        writeln!(out).unwrap();
        declared
    }

    pub(crate) fn write_extern_decls(&mut self, out: &mut String, already_declared: &HashSet<String>) {
        let mut keys: Vec<_> = self.extern_fns.keys().cloned().collect();
        keys.sort();
        let mut emitted: HashSet<String> = HashSet::new();
        let allow_verified_ranges =
            !self.opts.runtime_contracts && self.opts.opt_level.llvm_numeric() >= 2;
        for key in keys {
            let emeta = self.extern_fns[&key].clone();
            if already_declared.contains(emeta.c_name.as_str())
                || !emitted.insert(emeta.c_name.clone())
            {
                continue;
            }
            let use_sret = self.extern_uses_sret(&emeta.ret);
            let mut param_tys: Vec<String> = Vec::new();
            if use_sret {
                param_tys.push(format!(
                    "ptr sret({})",
                    emeta.ret.llvm_name(self.opts.target)
                ));
            }
            for (mode, _, pty) in &emeta.params {
                if *mode == ParamMode::Mut || pty.is_aggregate() || matches!(pty, CgTy::RawPtr) {
                    param_tys.push("ptr".to_string());
                } else if matches!(pty, CgTy::I1) {
                    param_tys.push("i1 zeroext".to_string());
                } else {
                    param_tys.push(pty.llvm_name(self.opts.target));
                }
            }
            let ret_ll = if use_sret || matches!(emeta.ret, CgTy::Void) {
                "void".to_string()
            } else if matches!(emeta.ret, CgTy::Struct(_)) {
                emeta.ret.llvm_name(self.opts.target)
            } else if emeta.ret.is_aggregate() {
                "ptr".to_string()
            } else if matches!(emeta.ret, CgTy::I1) {
                "zeroext i1".to_string()
            } else {
                let base_ll = emeta.ret.llvm_name(self.opts.target);
                if allow_verified_ranges && emeta.ret.is_int() {
                    let my_range = self
                        .analysis
                        .extern_ensures
                        .get(&(emeta.lib_name.clone(), emeta.method_name.clone()))
                        .and_then(|f| f.ret_bound.as_ref())
                        .and_then(|b| b.to_llvm_range());
                    // Safeguard: only attach `range(...)` on `declare @c_name` if EVERY
                    // `extern_spec` aliasing this `c_name` agrees on the exact same range!
                    let all_agree = my_range.is_some()
                        && self
                            .extern_fns
                            .values()
                            .filter(|other| other.c_name == emeta.c_name)
                            .all(|other| {
                                let other_range = self
                                    .analysis
                                    .extern_ensures
                                    .get(&(other.lib_name.clone(), other.method_name.clone()))
                                    .and_then(|f| f.ret_bound.as_ref())
                                    .and_then(|b| b.to_llvm_range());
                                other_range == my_range
                            });
                    if all_agree {
                        if let Some((bits, lo, hi)) = my_range {
                            if bits == emeta.ret.int_bits() {
                                self.stats.range_attrs_emitted += 1;
                                format!("range(i{bits} {lo}, {hi}) {base_ll}")
                            } else {
                                base_ll
                            }
                        } else {
                            base_ll
                        }
                    } else {
                        base_ll
                    }
                } else {
                    base_ll
                }
            };
            let cc = self.llvm_cc_prefix(emeta.calling_conv);
            writeln!(
                out,
                "declare {cc}{ret_ll} @{}({})",
                emeta.c_name,
                param_tys.join(", ")
            )
            .unwrap();
        }
    }

}
