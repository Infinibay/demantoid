use std::collections::HashMap;

use demantoid_ast::*;

use crate::{Checker, FnCtx, FnSig, Origin, Ty, VarInfo};

impl Checker {
    pub(crate) fn check_field_access(
        &mut self,
        base: &Expr,
        field: &str,
        safe_nav: bool,
        span: Span,
        env: &mut HashMap<String, VarInfo>,
        ctx: &FnCtx,
    ) -> (Ty, Origin, Option<FnSig>) {
        if let Some(res) = self.try_check_factory_field_access(base, field, span) {
            return res;
        }
        if let ExprKind::Ident(bname) = &base.kind {
            if !env.contains_key(bname) {
                if bname == "StringBuf" {
                    self.errors.push(
                        Diagnostic::new(
                            "StringBuf has been removed; use mutable String (`mut s = String.new` or `String.with_capacity(...)`)",
                            span,
                        )
                        .with_code("T0010")
                        .with_label("`StringBuf` no longer exists")
                        .with_help("use `mut s = String.new` or `String.with_capacity(n)`"),
                    );
                    return (Ty::String, Origin::LocalOwned, None);
                }
                if self.no_alloc {
                    let is_heap_ctor = matches!(
                        bname.as_str(),
                        "Array" | "String" | "Map" | "Hash" | "Pool" | "Shared"
                    ) || (bname == "Box" && !self.structs.contains_key("Box"));
                    if is_heap_ctor && matches!(field, "new" | "with_capacity" | "filled")
                    {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "`{bname}.{field}` allocates on the heap, which is forbidden in a `no_alloc` module"
                                ),
                                span,
                            )
                            .with_code("N0001")
                            .with_label("heap allocation forbidden in `no_alloc`")
                            .with_help("use stack/fixed-capacity types (`FixedArray[T, N]`, `StrView`, `Bytes`, `std.core.*`) or remove `no_alloc`"),
                        );
                    } else if (bname == "Math" && field == "fmt_f64")
                        || (bname == "Env" && matches!(field, "arg" | "get"))
                        || (bname == "Ffi"
                            && matches!(field, "from_cstr" | "string_from_ptr" | "alloc"))
                        || (bname == "Gpu" && matches!(field, "device_name" | "backend_name"))
                        || (bname == "File"
                            && matches!(
                                field,
                                "read" | "write" | "exists?" | "append" | "remove" | "size"
                            ))
                    {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "`{bname}.{field}` may allocate on the heap, which is forbidden in a `no_alloc` module"
                                ),
                                span,
                            )
                            .with_code("N0001")
                            .with_label("heap-allocating OS/IO helper forbidden in `no_alloc`")
                            .with_help("use `no_alloc`-compatible primitives in `std.core.*` or move I/O outside the `no_alloc` module"),
                        );
                    }
                }
                let static_builtin_ty: Option<(Ty, Option<FnSig>)> = match (bname.as_str(), field) {
                    (
                        "Math",
                        "sqrt" | "cbrt" | "sin" | "cos" | "tan" | "atan2" | "exp" | "ln"
                        | "log2" | "log10" | "pow" | "floor" | "ceil" | "round" | "abs"
                        | "fmod",
                    ) => Some((Ty::Float64, None)),
                    ("Math", "nan?" | "is_nan?" | "finite?" | "is_finite?") => {
                        Some((Ty::Bool, None))
                    }
                    ("Math", "fmt_f64") => Some((Ty::String, None)),
                    ("Bits", "popcount" | "clz" | "ctz" | "bswap64" | "rotl64" | "rotr64" | "bit_reverse64" | "pext64" | "pdep64") => {
                        Some((Ty::UInt64, None))
                    }
                    ("Bits", "bswap32" | "rotl32" | "rotr32" | "bit_reverse32" | "pext32" | "pdep32") => {
                        Some((Ty::UInt32, None))
                    }
                    ("Bits", "clmul64") => Some((Ty::UInt128, None)),
                    ("Cpu", "has_feature?" | "mask_matches?") => Some((Ty::Bool, None)),
                    ("Cpu", "feature_mask" | "cycles") => Some((Ty::UInt64, None)),
                    ("Cpu", "spin_hint") => Some((Ty::Unit, None)),
                    (
                        "gpu",
                        "id" | "global_id" | "global_id_x" | "global_id_y" | "global_id_z"
                        | "block_id" | "block_id_x" | "block_id_y" | "block_id_z"
                        | "thread_id" | "thread_id_x" | "thread_id_y" | "thread_id_z"
                        | "block_dim" | "block_dim_x" | "block_dim_y" | "block_dim_z"
                        | "grid_dim" | "grid_dim_x" | "grid_dim_y" | "grid_dim_z"
                        | "subgroup_size" | "lane_id",
                    ) => Some((Ty::Int64, None)),
                    ("gpu", "barrier!") => Some((Ty::Unit, None)),
                    ("gpu", "subgroup_reduce_sum" | "subgroup_reduce_max" | "subgroup_shuffle_xor") => {
                        Some((Ty::Float32, None))
                    }
                    ("gpu", "atomic_add_f32!") => Some((Ty::Float32, None)),
                    ("gpu", "atomic_add_u32!") => Some((Ty::UInt32, None)),
                    ("Gpu", "available?" | "has_capability?") => Some((Ty::Bool, None)),
                    ("Gpu", "device_count" | "subgroup_size" | "backend_kind") => {
                        Some((Ty::Int64, None))
                    }
                    ("Gpu", "capability_mask" | "vram_bytes") => Some((Ty::UInt64, None)),
                    ("Gpu", "device_name" | "backend_name") => Some((Ty::String, None)),
                    ("Gpu", "alloc_bytes" | "graph_begin") => Some((Ty::RawPtr, None)),
                    (
                        "Gpu",
                        "free!" | "sync!" | "copy_h2d!" | "copy_d2h!" | "copy_d2d!"
                        | "memset_zero!" | "launch" | "launch_grid" | "graph_end"
                        | "graph_replay!" | "graph_destroy!",
                    ) => Some((Ty::Unit, None)),
                    ("Gpu", "fp8_e4m3_from_f32") => Some((Ty::Float8E4M3, None)),
                    ("Gpu", "fp8_e4m3_to_f32" | "fp8_e5m2_to_f32" | "fp4_to_f32") => {
                        Some((Ty::Float32, None))
                    }
                    ("Gpu", "fp8_e5m2_from_f32") => Some((Ty::Float8E5M2, None)),
                    ("Gpu", "fp4_from_f32") => Some((Ty::Float4E2M1, None)),
                    ("Gpu", "fp4x2_pack") | ("Float4x2" | "FP4x2", "pack") => {
                        Some((Ty::Float4x2, None))
                    }
                    ("Float32" | "F32", "from_bits") => Some((Ty::Float32, None)),
                    ("Float64" | "F64" | "Float", "from_bits") => Some((Ty::Float64, None)),
                    ("Float16" | "F16", "from_bits") => Some((Ty::Float16, None)),
                    ("BFloat16" | "BF16", "from_bits") => Some((Ty::BFloat16, None)),
                    ("Gpu", "fp4x2_lo" | "fp4x2_hi") => Some((Ty::Float4E2M1, None)),
                    ("CryptoHw", "crc32c_u8" | "crc32c_u32" | "crc32c_u64") => {
                        Some((Ty::UInt32, None))
                    }
                    ("CryptoHw", "clmul64") => Some((Ty::UInt128, None)),
                    ("CryptoHw", "aes_enc_round" | "aes_enc_last" | "aes_dec_round" | "aes_dec_last") => {
                        Some((Ty::SimdVec(Box::new(Ty::UInt8), 16), None))
                    }
                    ("CryptoHw", "sha256_rnds2" | "sha256_msg1" | "sha256_msg2") => {
                        Some((Ty::SimdVec(Box::new(Ty::UInt32), 4), None))
                    }
                    (
                        "u8x16",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt8), 16), None)),
                    (
                        "u8x32",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt8), 32), None)),
                    (
                        "i8x16",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Int8), 16), None)),
                    (
                        "i32x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Int32), 4), None)),
                    (
                        "i32x8",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Int32), 8), None)),
                    (
                        "u32x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt32), 4), None)),
                    (
                        "u64x2",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt64), 2), None)),
                    (
                        "u64x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::UInt64), 4), None)),
                    (
                        "f16x8",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float16), 8), None)),
                    (
                        "bf16x8",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::BFloat16), 8), None)),
                    (
                        "f32x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float32), 4), None)),
                    (
                        "f32x8",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float32), 8), None)),
                    (
                        "f64x2",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float64), 2), None)),
                    (
                        "f64x4",
                        "zero" | "splat" | "load" | "load_aligned" | "from_array",
                    ) => Some((Ty::SimdVec(Box::new(Ty::Float64), 4), None)),
                    (
                        "Simd",
                        "add_f64x4" | "sub_f64x4" | "mul_f64x4" | "fma_f64x4" | "min_f64x4"
                        | "max_f64x4",
                    ) => Some((Ty::FixedArray(Box::new(Ty::Float64), Some(4)), None)),
                    ("Simd", "dot_f64x4" | "hsum_f64x4") => Some((Ty::Float64, None)),
                    ("Simd", "add_f32x4" | "sub_f32x4" | "mul_f32x4" | "fma_f32x4") => {
                        Some((Ty::FixedArray(Box::new(Ty::Float32), Some(4)), None))
                    }
                    ("Simd", "dot_f32x4" | "hsum_f32x4") => Some((Ty::Float32, None)),
                    ("Simd", "add_i32x4" | "sub_i32x4" | "mul_i32x4") => {
                        Some((Ty::FixedArray(Box::new(Ty::Int32), Some(4)), None))
                    }
                    ("Simd", "hsum_i32x4") => Some((Ty::Int32, None)),
                    ("Simd", "add_u8x16" | "xor_u8x16" | "min_u8x16" | "max_u8x16") => {
                        Some((Ty::FixedArray(Box::new(Ty::UInt8), Some(16)), None))
                    }
                    ("Clock", "now_ms" | "monotonic_ns") => Some((Ty::Int64, None)),
                    ("Clock", "sleep_ms" | "sleep_ns") => Some((Ty::Unit, None)),
                    ("Env", "args_count") => Some((Ty::Int64, None)),
                    ("Env", "arg" | "get") => Some((Ty::String, None)),
                    ("Env", "has?") => Some((Ty::Bool, None)),
                    ("File", "read") => Some((Ty::String, None)),
                    ("File", "write" | "exists?" | "append" | "remove") => Some((Ty::Bool, None)),
                    ("File", "size") => Some((Ty::Int64, None)),
                    ("Ffi", "null" | "alloc" | "ptr_add" | "fn_addr") => Some((Ty::RawPtr, None)),
                    ("Ffi", "null?") => Some((Ty::Bool, None)),
                    ("Ffi", "from_cstr" | "string_from_ptr") => Some((Ty::String, None)),
                    ("Ffi", "bytes_from_ptr") => Some((Ty::Bytes, None)),
                    ("Ffi", "cstr_len") => Some((Ty::UInt64, None)),
                    ("Ffi", "free") => Some((Ty::Unit, None)),
                    ("Target", "os" | "arch" | "family") => Some((Ty::Str, None)),
                    ("Target", "is_unix?" | "is_windows?" | "is_wasm?") => Some((Ty::Bool, None)),
                    ("Mem", "volatile_read_u8") => Some((Ty::UInt8, None)),
                    ("Mem", "volatile_read_u16") => Some((Ty::UInt16, None)),
                    ("Mem", "volatile_read_u32") => Some((Ty::UInt32, None)),
                    ("Mem", "volatile_read_u64") => Some((Ty::UInt64, None)),
                    ("Mem", "linker_symbol") => Some((Ty::UInt64, None)),
                    ("Mem", "read_f64") => Some((Ty::Float64, None)),
                    (
                        "Mem",
                        "volatile_write_u8"
                        | "volatile_write_u16"
                        | "volatile_write_u32"
                        | "volatile_write_u64"
                        | "write_f64"
                        | "volatile_zero"
                        | "compiler_fence"
                        | "memory_fence"
                        | "prefetch_read"
                        | "prefetch_write"
                        | "stream_store_u64"
                        | "stream_store_u128"
                        | "stream_copy!",
                    ) => Some((Ty::Unit, None)),
                    ("Mem", "size_of" | "align_of" | "offset_of") => Some((Ty::UInt64, None)),
                    ("Mem", "addr_of") => Some((Ty::RawPtr, None)),
                    (
                        "Atomic",
                        "load_u128"
                        | "load_u128_acquire"
                        | "load_u128_relaxed"
                        | "exchange_u128",
                    ) => Some((Ty::UInt128, None)),
                    ("Atomic", "cas_u128") => Some((Ty::Bool, None)),
                    (
                        "Atomic",
                        "store_u128" | "store_u128_release" | "store_u128_relaxed",
                    ) => Some((Ty::Unit, None)),
                    (
                        "Atomic",
                        "load_i64"
                        | "load_i64_acquire"
                        | "load_i64_relaxed"
                        | "fetch_add_i64"
                        | "fetch_sub_i64"
                        | "exchange_i64",
                    ) => Some((Ty::Int64, None)),
                    (
                        "Atomic",
                        "load_u64"
                        | "load_u64_acquire"
                        | "load_u64_relaxed"
                        | "fetch_add_u64"
                        | "fetch_sub_u64"
                        | "exchange_u64",
                    ) => Some((Ty::UInt64, None)),
                    (
                        "Atomic",
                        "load_i32"
                        | "load_i32_acquire"
                        | "load_i32_relaxed"
                        | "fetch_add_i32"
                        | "fetch_sub_i32"
                        | "exchange_i32",
                    ) => Some((Ty::Int32, None)),
                    ("Atomic", "cas_i64" | "cas_u64" | "cas_i32") => Some((Ty::Bool, None)),
                    (
                        "Atomic",
                        "store_i64"
                        | "store_i64_release"
                        | "store_i64_relaxed"
                        | "store_u64"
                        | "store_u64_release"
                        | "store_u64_relaxed"
                        | "store_i32"
                        | "store_i32_release"
                        | "store_i32_relaxed"
                        | "fence_acquire"
                        | "fence_release"
                        | "fence_seq_cst",
                    ) => Some((Ty::Unit, None)),
                    _ => {
                        let resolved_mod = self.import_aliases.get(bname).cloned().or_else(|| {
                            let k = (bname.clone(), field.to_string());
                            if self.module_pub_fns.contains_key(&k)
                                || self.module_pub_consts.contains_key(&k)
                            {
                                Some(bname.clone())
                            } else {
                                None
                            }
                        });
                        if let Some(m) = resolved_mod {
                            let found = self
                                .module_pub_fns
                                .get(&(m.clone(), field.to_string()))
                                .map(|sig| (sig.effective_ret(), Some(sig.clone())))
                                .or_else(|| {
                                    self.module_pub_consts
                                        .get(&(m.clone(), field.to_string()))
                                        .map(|ty| (ty.clone(), None))
                                })
                                .or_else(|| {
                                    if self.enums.contains_key(field) {
                                        Some((Ty::Enum(field.to_string()), None))
                                    } else if let Some(st) = self.structs.get(field) {
                                        Some((
                                            Ty::Struct {
                                                name: st.name.clone(),
                                                is_view: st.is_view,
                                            },
                                            None,
                                        ))
                                    } else if self.traits.contains_key(field) {
                                        Some((Ty::Trait(field.to_string()), None))
                                    } else if let Some(alias) = self.type_aliases.get(field) {
                                        Some((alias.clone(), None))
                                    } else if self.extern_libs.contains(field)
                                        || self.factories.contains_key(field)
                                    {
                                        Some((Ty::Unknown, None))
                                    } else {
                                        None
                                    }
                                });
                            if found.is_none()
                                && self.import_aliases.contains_key(bname)
                                && self.loaded_modules.contains(&m)
                                && !self.structs.contains_key(bname)
                                && !self.enums.contains_key(bname)
                                && !self.extern_libs.contains(bname)
                            {
                                let dotted_prefix = format!("{bname}.{field}");
                                let is_submod_prefix = self.import_aliases.keys().any(|k| {
                                    k == &dotted_prefix
                                        || k.starts_with(&format!("{dotted_prefix}."))
                                });
                                if !is_submod_prefix {
                                    let mut diag = Diagnostic::new(
                                        format!(
                                            "no public function, constant, or type `{field}` in module `{bname}`"
                                        ),
                                        span,
                                    )
                                    .with_code("T0003")
                                    .with_label(format!("`{field}` not found in module `{bname}`"));
                                    let cands: Vec<&str> = self
                                        .module_pub_fns
                                        .keys()
                                        .filter(|(mm, _)| mm == &m)
                                        .map(|(_, n)| n.as_str())
                                        .chain(
                                            self.module_pub_consts
                                                .keys()
                                                .filter(|(mm, _)| mm == &m)
                                                .map(|(_, n)| n.as_str()),
                                        )
                                        .collect();
                                    if let Some(cand) = Self::closest_match(field, cands) {
                                        diag = diag
                                            .with_help(format!("did you mean `{bname}.{cand}`?"));
                                    }
                                    self.errors.push(diag);
                                    return (Ty::Unknown, Origin::StaticLit, None);
                                }
                            }
                            found
                        } else {
                            self.methods
                                .get(&(bname.clone(), field.to_string()))
                                .map(|sig| (sig.effective_ret(), Some(sig.clone())))
                                .or_else(|| {
                                    self.resolve_constructor_type(base, field).map(|t| (t, None))
                                })
                        }
                    }
                };
                if let Some((ty, sig)) = static_builtin_ty {
                    let origin = if ty.is_copy() || ty.is_view() {
                        Origin::StaticLit
                    } else {
                        Origin::LocalOwned
                    };
                    return (ty, origin, sig);
                }
            }
        } else {
            if let Some(dotted) = Self::extract_dotted_ident(base) {
                let root = dotted.split('.').next().unwrap_or("");
                if !env.contains_key(root) {
                    if let Some(m) = self.import_aliases.get(&dotted).cloned() {
                        if let Some(sig) = self.module_pub_fns.get(&(m.clone(), field.to_string())) {
                            let ty = sig.effective_ret();
                            let origin = if ty.is_copy() || ty.is_view() {
                                Origin::StaticLit
                            } else {
                                Origin::LocalOwned
                            };
                            return (ty, origin, Some(sig.clone()));
                        }
                        if let Some(ty) = self.module_pub_consts.get(&(m.clone(), field.to_string())) {
                            let origin = if ty.is_copy() || ty.is_view() {
                                Origin::StaticLit
                            } else {
                                Origin::LocalOwned
                            };
                            return (ty.clone(), origin, None);
                        }
                        if self.enums.contains_key(field) {
                            return (Ty::Enum(field.to_string()), Origin::StaticLit, None);
                        }
                        if let Some(st) = self.structs.get(field) {
                            let ty = Ty::Struct {
                                name: st.name.clone(),
                                is_view: st.is_view,
                            };
                            return (ty, Origin::StaticLit, None);
                        }
                        if self.traits.contains_key(field) {
                            return (Ty::Trait(field.to_string()), Origin::StaticLit, None);
                        }
                        if let Some(alias) = self.type_aliases.get(field) {
                            return (alias.clone(), Origin::StaticLit, None);
                        }
                        if self.loaded_modules.contains(&m)
                            && !self.extern_libs.contains(field)
                            && !self.factories.contains_key(field)
                        {
                            let dotted_prefix = format!("{dotted}.{field}");
                            let is_submod_prefix = self.import_aliases.keys().any(|k| {
                                k == &dotted_prefix || k.starts_with(&format!("{dotted_prefix}."))
                            });
                            if !is_submod_prefix {
                                let mut diag = Diagnostic::new(
                                    format!(
                                        "no public function, constant, or type `{field}` in module `{dotted}`"
                                    ),
                                    span,
                                )
                                .with_code("T0003")
                                .with_label(format!("`{field}` not found in module `{dotted}`"));
                                let cands: Vec<&str> = self
                                    .module_pub_fns
                                    .keys()
                                    .filter(|(mm, _)| mm == &m)
                                    .map(|(_, n)| n.as_str())
                                    .chain(
                                        self.module_pub_consts
                                            .keys()
                                            .filter(|(mm, _)| mm == &m)
                                            .map(|(_, n)| n.as_str()),
                                    )
                                    .collect();
                                if let Some(cand) = Self::closest_match(field, cands) {
                                    diag =
                                        diag.with_help(format!("did you mean `{dotted}.{cand}`?"));
                                }
                                self.errors.push(diag);
                                return (Ty::Unknown, Origin::StaticLit, None);
                            }
                        }
                    }
                }
            }
            if self.no_alloc {
                if let Some(root) = Self::extract_root_ident(base) {
                    let is_heap_ctor = matches!(
                        root,
                        "Array" | "String" | "Map" | "Hash" | "Pool" | "Shared"
                    ) || (root == "Box" && !self.structs.contains_key("Box"));
                    if is_heap_ctor && matches!(field, "new" | "with_capacity" | "filled")
                    {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "`{root}.{field}` allocates on the heap, which is forbidden in a `no_alloc` module"
                                ),
                                span,
                            )
                            .with_code("N0001")
                            .with_label("heap allocation forbidden in `no_alloc`")
                            .with_help("use `FixedArray[T, N]`, `StrView`, `Bytes`, or `std.core.*` instead"),
                        );
                    }
                }
            }
            if let ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } = &base.kind
            {
                if !type_args.is_empty() && args.is_empty() && block.is_none() {
                    if let Some(bname) = Self::extract_type_expr_ident(callee) {
                        if let Some(generics) = self.struct_generics.get(bname).cloned() {
                            let mut subst = HashMap::new();
                            let type_param_names: Vec<String> = generics
                                .iter()
                                .filter_map(|g| match g {
                                    GenericParam::Type { name, .. } => Some(name.clone()),
                                    GenericParam::Const { .. } => None,
                                })
                                .collect();
                            let explicit_tys: Vec<Ty> = type_args
                                .iter()
                                .filter_map(|a| match a {
                                    TypeArg::Type(t) => Some(self.resolve_type(t)),
                                    TypeArg::ConstExpr(_) => None,
                                })
                                .collect();
                            for (tp_name, ety) in type_param_names.iter().zip(explicit_tys.iter()) {
                                subst.insert(tp_name.clone(), ety.clone());
                            }
                            self.check_generic_bounds(&generics, &subst, bname, span);
                        }
                        let static_ty = self
                            .methods
                            .get(&(bname.to_string(), field.to_string()))
                            .map(|sig| (sig.effective_ret(), Some(sig.clone())))
                            .or_else(|| {
                                self.resolve_constructor_type(base, field).map(|t| (t, None))
                            });
                        if let Some((ty, sig)) = static_ty {
                            let origin = if ty.is_copy() || ty.is_view() {
                                Origin::StaticLit
                            } else {
                                Origin::LocalOwned
                            };
                            return (ty, origin, sig);
                        }
                    }
                }
            }
            if matches!(base.kind, ExprKind::FieldAccess { .. } | ExprKind::Path { .. })
                && !Self::extract_root_ident(base).is_some_and(|r| env.contains_key(r))
            {
                if let Some(bname) = Self::extract_type_expr_ident(base) {
                    if self.structs.contains_key(bname) {
                        let static_ty = self
                            .methods
                            .get(&(bname.to_string(), field.to_string()))
                            .map(|sig| (sig.effective_ret(), Some(sig.clone())))
                            .or_else(|| {
                                self.resolve_constructor_type(base, field).map(|t| (t, None))
                            });
                        if let Some((ty, sig)) = static_ty {
                            let origin = if ty.is_copy() || ty.is_view() {
                                Origin::StaticLit
                            } else {
                                Origin::LocalOwned
                            };
                            return (ty, origin, sig);
                        }
                    }
                }
            }
        }

        let (bty, borigin) = self.check_expr(base, env, ctx);
        if let Some(res) = self.try_check_mock_or_expect_field_access(&bty, field, span) {
            return res;
        }
        if self.no_alloc {
            let allocates = match bty.base_ty() {
                Ty::Str => {
                    matches!(field, "to_string" | "clone" | "upcase" | "downcase" | "to_array")
                }
                Ty::String => matches!(
                    field,
                    "to_string"
                        | "clone"
                        | "upcase"
                        | "downcase"
                        | "to_array"
                        | "push!"
                        | "push_str!"
                        | "push_byte!"
                        | "push_char!"
                        | "clear!"
                        | "reserve!"
                        | "truncate!"
                ),
                Ty::Bytes => matches!(field, "to_array" | "to_string" | "clone"),
                Ty::Array(_) => matches!(
                    field,
                    "to_string"
                        | "clone"
                        | "push!"
                        | "append!"
                        | "insert!"
                        | "concat"
                        | "resize!"
                        | "extend_bytes!"
                        | "map"
                        | "flat_map"
                        | "select"
                        | "reject"
                        | "take"
                        | "drop"
                        | "to_a"
                ),
                Ty::Pool(_) => matches!(field, "insert!" | "new" | "clone"),
                Ty::Shared(_) | Ty::Box(_) => matches!(field, "new" | "clone"),
                Ty::Map(_, _) => matches!(field, "set!" | "keys" | "values" | "entries" | "clone"),
                _ => false,
            };
            if allocates {
                self.errors.push(
                    Diagnostic::new(
                        format!("method `.{field}` may allocate on the heap, which is forbidden in a `no_alloc` module"),
                        span,
                    )
                    .with_code("N0001")
                    .with_label(format!("`.{field}` allocates on the heap"))
                    .with_help("use non-allocating views (`StrView`, `Bytes`), `FixedArray[T, N]`, or pre-allocated buffers"),
                );
            }
        }
        let is_static_recv = self.is_static_type_receiver(base, env);
        let mut resolved_sig: Option<FnSig> = None;
        let mut inner_ty = match bty.base_ty() {
            Ty::Struct { name, .. } => {
                let (ty, sig) =
                    self.resolve_struct_member(name, field, is_static_recv, base, span, env);
                resolved_sig = sig;
                ty
            }
            Ty::Enum(name) => {
                let (ty, sig) = self.resolve_enum_member(name, field, base, span, env);
                resolved_sig = sig;
                ty
            }
            Ty::Map(k, v) => {
                // Heterogeneous lookup: Map[String, V] accepts `StrView` (`Ty::Str`) as well as `String`!
                let lookup_k = if matches!(k.base_ty(), Ty::String) {
                    Ty::Str
                } else {
                    (**k).clone()
                };
                match field {
                    "get" | "remove!" | "delete!" => {
                        let ret = Ty::Option(v.clone());
                        resolved_sig = Some(Self::builtin_sig(
                            field,
                            vec![("key", lookup_k)],
                            ret.clone(),
                        ));
                        ret
                    }
                    "get_or" => {
                        let ret = (**v).clone();
                        resolved_sig = Some(Self::builtin_sig(
                            field,
                            vec![("key", lookup_k), ("fallback", ret.clone())],
                            ret.clone(),
                        ));
                        ret
                    }
                    "has?" | "contains?" => {
                        resolved_sig = Some(Self::builtin_sig(
                            field,
                            vec![("key", lookup_k)],
                            Ty::Bool,
                        ));
                        Ty::Bool
                    }
                    "empty?" | "is_empty?" => Ty::Bool,
                    "len" | "size" => Ty::Int64,
                    "set!" | "clear!" => Ty::Unit,
                    "keys" => Ty::Array(k.clone()),
                    "values" => Ty::Array(v.clone()),
                    "entries" => Ty::Array(Box::new(Ty::Tuple(vec![(**k).clone(), (**v).clone()]))),
                    _ => self
                        .methods
                        .get(&("Map".to_string(), field.to_string()))
                        .map(|s| {
                            resolved_sig = Some(s.clone());
                            s.effective_ret()
                        })
                        .unwrap_or(Ty::Unknown),
                }
            }
            Ty::Option(inner) if safe_nav => {
                let deref_inner = match inner.base_ty() {
                    Ty::Box(b) | Ty::Shared(b) => b.base_ty(),
                    other => other,
                };
                match deref_inner {
                    Ty::Struct { name, .. } => {
                        let (ty, sig) =
                            self.resolve_struct_member(name, field, false, base, span, env);
                        resolved_sig = sig;
                        ty
                    }
                    Ty::Enum(name) => {
                        let (ty, sig) = self.resolve_enum_member(name, field, base, span, env);
                        resolved_sig = sig;
                        ty
                    }
                    Ty::PoolCursor(elem) => match field {
                        "handle" => Ty::Handle(elem.clone()),
                        "go" => Ty::Option(Box::new(Ty::PoolCursor(elem.clone()))),
                        _ => match elem.base_ty() {
                            Ty::Struct { name, .. } => {
                                let (ty, sig) =
                                    self.resolve_struct_member(name, field, false, base, span, env);
                                resolved_sig = sig;
                                match ty.base_ty() {
                                    Ty::Handle(t) if t.base_ty() == elem.base_ty() => {
                                        Ty::Option(Box::new(Ty::PoolCursor(elem.clone())))
                                    }
                                    Ty::Option(inner_h)
                                        if matches!(inner_h.base_ty(), Ty::Handle(t) if t.base_ty() == elem.base_ty()) =>
                                    {
                                        Ty::Option(Box::new(Ty::PoolCursor(elem.clone())))
                                    }
                                    _ => ty,
                                }
                            }
                            Ty::Enum(name) => {
                                let (ty, sig) =
                                    self.resolve_enum_member(name, field, base, span, env);
                                resolved_sig = sig;
                                ty
                            }
                            _ => Ty::Unknown,
                        },
                    },
                    Ty::String | Ty::Str => match field {
                        "size" | "len" | "byte_len" | "bytesize" => Ty::Int64,
                        "empty?" | "blank?" => Ty::Bool,
                        "trim" | "as_str" | "slice" | "slice_bytes" => Ty::Str,
                        _ => Ty::Unknown,
                    },
                    _ => Ty::Unknown,
                }
            }
            Ty::Option(inner) => match field {
                "some?" | "is_some?" | "none?" | "is_none?" => Ty::Bool,
                "unwrap_or" => inner.as_ref().clone(),
                "unwrap" => {
                    self.errors.push(
                        Diagnostic::new(
                            "`.unwrap` does not exist in Demantoid (Demantoid is a panic-free language)".to_string(),
                            span,
                        )
                        .with_code("T0020")
                        .with_label("`.unwrap` is not part of the language because it can panic at runtime")
                        .with_help(
                            "handle `Option` explicitly without panicking: `opt ?? default`, `opt.unwrap_or(default)`, `opt or return ...`, `try opt`, or `match opt when Some(v) ... when None ... end`",
                        ),
                    );
                    inner.as_ref().clone()
                }
                "clone" => {
                    let bty_s = bty.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!("type `{bty_s}` does not implement `.clone`"),
                            span,
                        )
                        .with_code("T0007")
                        .with_label(format!("`{bty_s}` has no built-in `.clone` method"))
                        .with_help("match the `Option` and clone the inner value explicitly (e.g. `match opt when Some(v) then Some(v.clone) when None then None end`)"),
                    );
                    Ty::Option(inner.clone())
                }
                _ => Ty::Unknown,
            },
            Ty::Result(ok, err) => match field {
                "ok?" | "is_ok?" | "err?" | "is_err?" => Ty::Bool,
                "unwrap_or" => ok.as_ref().clone(),
                "unwrap" | "unwrap_err" => {
                    self.errors.push(
                        Diagnostic::new(
                            format!("`.{field}` does not exist in Demantoid (Demantoid is a panic-free language)"),
                            span,
                        )
                        .with_code("T0020")
                        .with_label(format!("`.{field}` is not part of the language because it can panic at runtime"))
                        .with_help(
                            "handle `Result` explicitly without panicking: `try res`, `res.unwrap_or(default)`, `res or return ...`, or `match res when Ok(v) ... when Err(e) ... end`",
                        ),
                    );
                    if field == "unwrap" {
                        ok.as_ref().clone()
                    } else {
                        err.as_ref().clone()
                    }
                }
                "clone" => {
                    let bty_s = bty.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!("type `{bty_s}` does not implement `.clone`"),
                            span,
                        )
                        .with_code("T0007")
                        .with_label(format!("`{bty_s}` has no built-in `.clone` method"))
                        .with_help("match the `Result` and clone its `Ok`/`Err` payload explicitly"),
                    );
                    Ty::Result(ok.clone(), err.clone())
                }
                _ => Ty::Unknown,
            },
            Ty::Task(inner) => match field {
                "wait" | "await" | "join" => {
                    if let Some(lock_span) = ctx.in_locked_block {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "cannot call `.{field}` on a task while holding a `Locked[T]` OS mutex (risk of deadlock)"
                                ),
                                span,
                            )
                            .with_code("M0041")
                            .with_label(format!("blocking/suspending `.{field}` inside `Locked[T].lock!`"))
                            .with_secondary_label(lock_span, "mutex lock is held from here")
                            .with_help(format!(
                                "copy or extract the data you need, exit the `lock!` block, and then call `.{field}`"
                            )),
                        );
                    }
                    inner.as_ref().clone()
                }
                _ => Ty::Unknown,
            },
            Ty::Float64
            | Ty::Float32
            | Ty::Float16
            | Ty::BFloat16
            | Ty::Float8E4M3
            | Ty::Float8E5M2
            | Ty::Float4E2M1 => match field {
                "abs" | "floor" | "ceil" | "round" | "sqrt" | "rsqrt" | "cbrt" | "exp" | "ln"
                | "log2" | "sin" | "cos" | "tanh" | "erf" | "min" | "max" | "fma" | "powf" => {
                    if matches!(bty.base_ty(), Ty::Float32) {
                        Ty::Float32
                    } else {
                        Ty::Float64
                    }
                }
                "to_f64" => Ty::Float64,
                "to_f32" => Ty::Float32,
                "to_f16" => Ty::Float16,
                "to_bf16" => Ty::BFloat16,
                "to_f8e4m3" | "to_f8" => Ty::Float8E4M3,
                "to_f8e5m2" => Ty::Float8E5M2,
                "to_f4" | "to_f4e2m1" => Ty::Float4E2M1,
                "to_i8" => Ty::Int8,
                "to_i16" => Ty::Int16,
                "to_i32" => Ty::Int32,
                "to_i64" | "to_int" => Ty::Int64,
                "to_i128" => Ty::Int128,
                "to_u8" => Ty::UInt8,
                "to_u16" => Ty::UInt16,
                "to_u32" => Ty::UInt32,
                "to_u64" | "to_size" => Ty::UInt64,
                "to_u128" => Ty::UInt128,
                "to_bits" => match bty.base_ty() {
                    Ty::Float32 => Ty::UInt32,
                    Ty::Float64 => Ty::UInt64,
                    Ty::Float16 | Ty::BFloat16 => Ty::UInt16,
                    _ => Ty::UInt8,
                },
                "nan?" | "is_nan?" | "finite?" | "is_finite?" => Ty::Bool,
                _ => {
                    let tn = match bty.base_ty() {
                        Ty::Float32 => "Float32",
                        Ty::Float16 => "Float16",
                        Ty::BFloat16 => "BFloat16",
                        Ty::Float8E4M3 => "Float8E4M3",
                        Ty::Float8E5M2 => "Float8E5M2",
                        Ty::Float4E2M1 => "Float4E2M1",
                        _ => "Float64",
                    };
                    self.methods
                        .get(&(tn.to_string(), field.to_string()))
                        .map(|s| {
                            resolved_sig = Some(s.clone());
                            s.effective_ret()
                        })
                        .unwrap_or(Ty::Unknown)
                }
            },
            Ty::Float4x2 => match field {
                "lo" | "hi" => Ty::Float4E2M1,
                "to_u8" | "bits" => Ty::UInt8,
                _ => Ty::Unknown,
            },
            Ty::GpuSlice(_) => match field {
                "len" | "size" => Ty::Int64,
                "empty?" => Ty::Bool,
                "as_ptr" | "as_mut_ptr" => Ty::RawPtr,
                _ => Ty::Unknown,
            },
            Ty::SimdVec(elem, n) => match field {
                "len" | "lanes" => Ty::UInt64,
                "bitmask" => Ty::UInt64,
                "sum" | "hsum" | "dot" => elem.as_ref().clone(),
                "dot_i8x16" => Ty::Int32,
                "min" | "max" | "fma" | "shuffle" | "sat_add" | "sat_sub" => {
                    Ty::SimdVec(elem.clone(), *n)
                }
                "store" | "store_aligned" | "stream_store" => Ty::Unit,
                "to_array" => Ty::FixedArray(elem.clone(), Some(*n)),
                "get" => elem.as_ref().clone(),
                _ => Ty::Unknown,
            },
            Ty::Int128
            | Ty::Int64
            | Ty::Int32
            | Ty::Int16
            | Ty::Int8
            | Ty::UInt128
            | Ty::UInt64
            | Ty::UInt32
            | Ty::UInt16
            | Ty::UInt8 => match field {
                "to_i8" => Ty::Int8,
                "to_i16" => Ty::Int16,
                "to_i32" => Ty::Int32,
                "to_i64" | "to_i64_exact" | "to_int" | "abs" => {
                    if field == "abs" && matches!(bty.base_ty(), Ty::Int128) {
                        Ty::Int128
                    } else {
                        Ty::Int64
                    }
                }
                "to_i128" => Ty::Int128,
                "to_u8" => Ty::UInt8,
                "to_u16" => Ty::UInt16,
                "to_u32" => Ty::UInt32,
                "to_u64" | "to_u64_exact" | "to_size" => Ty::UInt64,
                "to_u128" => Ty::UInt128,
                "to_f16" => Ty::Float16,
                "to_bf16" => Ty::BFloat16,
                "to_f8e4m3" | "to_f8" => Ty::Float8E4M3,
                "to_f8e5m2" => Ty::Float8E5M2,
                "to_f4" | "to_f4e2m1" => Ty::Float4E2M1,
                "to_f32" => Ty::Float32,
                "to_f64" => Ty::Float64,
                "rotl" | "rotr" | "bit_reverse" | "pext" | "pdep" | "sat_add" | "sat_sub"
                | "saturating_add" | "saturating_sub" | "bswap" => bty.base_ty().clone(),
                "wrapping_add" | "wrapping_sub" | "wrapping_mul" => {
                    let ret = bty.base_ty().clone();
                    resolved_sig = Some(Self::builtin_sig(
                        field,
                        vec![("rhs", ret.clone())],
                        ret.clone(),
                    ));
                    ret
                }
                "wrapping_neg" => {
                    let ret = bty.base_ty().clone();
                    resolved_sig = Some(Self::builtin_sig(field, vec![], ret.clone()));
                    ret
                }
                "checked_add" | "checked_sub" | "checked_mul" | "checked_div" => {
                    Ty::Option(Box::new(bty.base_ty().clone()))
                }
                "popcount" | "clz" | "ctz" | "hash64" => Ty::UInt64,
                "clmul" => Ty::UInt128,
                "widening_mul" => Ty::Tuple(vec![Ty::UInt64, Ty::UInt64]),
                "carrying_add" | "borrowing_sub" => Ty::Tuple(vec![Ty::UInt64, Ty::Bool]),
                "div_rem_u64" => Ty::Tuple(vec![Ty::UInt64, Ty::UInt64]),
                "ones" => Ty::BitOnesIter,
                "times" => Ty::Unit,
                "clone" => bty.base_ty().clone(),
                "equals?" => Ty::Bool,
                "compare" => Ty::Int64,
                "to_s" | "inspect" => Ty::String,
                _ => {
                    let tn = match bty.base_ty() {
                        Ty::Int128 => "Int128",
                        Ty::Int64 => "Int64",
                        Ty::Int32 => "Int32",
                        Ty::Int16 => "Int16",
                        Ty::Int8 => "Int8",
                        Ty::UInt128 => "UInt128",
                        Ty::UInt64 => "UInt64",
                        Ty::UInt32 => "UInt32",
                        Ty::UInt16 => "UInt16",
                        Ty::UInt8 => "UInt8",
                        _ => "Int64",
                    };
                    if let Some(s) = self.methods.get(&(tn.to_string(), field.to_string())) {
                        resolved_sig = Some(s.clone());
                        s.effective_ret()
                    } else if let Some((ty, sig)) = self.lookup_trait_impl_method(tn, field) {
                        resolved_sig = sig;
                        ty
                    } else {
                        const INT_BUILTINS: &[&str] = &[
                            "abs",
                            "bit_reverse",
                            "borrowing_sub",
                            "bswap",
                            "carrying_add",
                            "checked_add",
                            "checked_div",
                            "checked_mul",
                            "checked_sub",
                            "clmul",
                            "clone",
                            "clz",
                            "compare",
                            "ctz",
                            "div_rem_u64",
                            "equals?",
                            "hash64",
                            "inspect",
                            "ones",
                            "pdep",
                            "pext",
                            "popcount",
                            "rotl",
                            "rotr",
                            "sat_add",
                            "sat_sub",
                            "saturating_add",
                            "saturating_sub",
                            "times",
                            "to_f16",
                            "to_f32",
                            "to_f64",
                            "to_i8",
                            "to_i16",
                            "to_i32",
                            "to_i64",
                            "to_i128",
                            "to_int",
                            "to_s",
                            "to_size",
                            "to_u8",
                            "to_u16",
                            "to_u32",
                            "to_u64",
                            "to_u128",
                            "widening_mul",
                            "wrapping_add",
                            "wrapping_mul",
                            "wrapping_neg",
                            "wrapping_sub",
                        ];
                        let mut diag = Diagnostic::new(
                            format!("unknown method `{field}` on integer type `{tn}`"),
                            span,
                        )
                        .with_code("T0003")
                        .with_label(format!("no method `{field}` on `{tn}`"));
                        if let Some(cand) = Self::closest_match(field, INT_BUILTINS.iter().copied()) {
                            diag = diag.with_help(format!("did you mean `.{cand}`?"));
                        }
                        self.errors.push(diag);
                        Ty::Unknown
                    }
                }
            },
            Ty::Bool => self
                .methods
                .get(&("Bool".to_string(), field.to_string()))
                .map(|s| {
                    resolved_sig = Some(s.clone());
                    s.effective_ret()
                })
                .unwrap_or(Ty::Unknown),
            Ty::Char => self
                .methods
                .get(&("Char".to_string(), field.to_string()))
                .map(|s| {
                    resolved_sig = Some(s.clone());
                    s.effective_ret()
                })
                .unwrap_or(Ty::Unknown),
            Ty::String | Ty::Str => match field {
                "size" | "len" | "byte_len" | "bytesize" => Ty::Int64,
                "empty?" | "blank?" | "casecmp?" | "starts_with?" | "ends_with?" | "contains?" => {
                    Ty::Bool
                }
                "trim" | "as_str" | "take_chars" | "strip_prefix"
                | "strip_suffix" | "slice" | "slice_bytes" => Ty::Str,
                "take_graphemes" => {
                    self.errors.push(
                        Diagnostic::new(
                            "built-in `.take_graphemes` has been removed; use `std.text.unicode` `.graphemes` for UAX #29 graphemes or `.take_chars` for UTF-8 scalars",
                            span,
                        )
                        .with_code("T0004")
                        .with_label("`.take_graphemes` was removed")
                        .with_help("import `std.text.unicode` and use `.graphemes`, or call `.take_chars` for Unicode scalar values"),
                    );
                    Ty::Str
                }
                "to_string" | "clone" | "upcase" | "downcase" => Ty::String,
                "bytes" | "as_bytes" => Ty::Bytes,
                "to_array" => Ty::Array(Box::new(Ty::UInt8)),
                "as_cstr" => {
                    if matches!(bty.base_ty(), Ty::Str) {
                        self.errors.push(
                            Diagnostic::new(
                                "cannot call `.as_cstr` on a `StrView` slice (not guaranteed NUL-terminated); use `.to_string.as_cstr` or an owned `String`",
                                span,
                            )
                            .with_code("F0004")
                            .with_label("`StrView` is not guaranteed NUL-terminated")
                            .with_help("materialize an owned string first: `view.to_string.as_cstr` (or `CString.try_new(view)`)"),
                        );
                    }
                    Ty::CStr
                }
                "as_ptr" => Ty::RawPtr,
                "find" | "rfind" => {
                    let ret = Ty::Option(Box::new(Ty::Int64));
                    resolved_sig = Some(Self::builtin_sig(
                        field,
                        vec![("needle", Ty::Str)],
                        ret.clone(),
                    ));
                    ret
                }
                "find_char" | "rfind_char" => {
                    let ret = Ty::Option(Box::new(Ty::Int64));
                    resolved_sig = Some(Self::builtin_sig(
                        field,
                        vec![("ch", Ty::Char)],
                        ret.clone(),
                    ));
                    ret
                }
                "index_of" | "index_of_str" | "rindex_of" | "to_i64" | "to_int" | "parse_i64" => {
                    Ty::Int64
                }
                "to_f64" | "parse_f64" => Ty::Float64,
                "byte_at" => Ty::UInt8,
                "push!" | "push_str!" | "push_byte!" | "push_char!" | "clear!" | "reserve!"
                | "truncate!" => {
                    if matches!(bty.base_ty(), Ty::Str) {
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "cannot mutate borrowed `StrView` via `.{field}` (convert to owned `String` first)"
                                ),
                                span,
                            )
                            .with_code("M0002")
                            .with_label("`StrView` is an immutable borrowed view")
                            .with_help("convert to an owned mutable string first: `s = view.to_string`"),
                        );
                    } else {
                        self.check_string_receiver_mutable(
                            base,
                            &format!("`.{field}`"),
                            span,
                            env,
                            ctx,
                        );
                    }
                    match field {
                        "push_str!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("v", Ty::Str)],
                                Ty::Unit,
                            ));
                        }
                        "push_byte!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("b", Ty::UInt8)],
                                Ty::Unit,
                            ));
                        }
                        "push_char!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("c", Ty::Char)],
                                Ty::Unit,
                            ));
                        }
                        "reserve!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("extra", Ty::Int64)],
                                Ty::Unit,
                            ));
                        }
                        "truncate!" => {
                            resolved_sig = Some(Self::builtin_sig(
                                field,
                                vec![("new_len", Ty::Int64)],
                                Ty::Unit,
                            ));
                        }
                        _ => {}
                    }
                    Ty::Unit
                }
                _ => {
                    let tn = if matches!(bty.base_ty(), Ty::String) {
                        "String"
                    } else {
                        "Str"
                    };
                    self.methods
                        .get(&(tn.to_string(), field.to_string()))
                        .or_else(|| self.methods.get(&("Str".to_string(), field.to_string())))
                        .map(|s| {
                            resolved_sig = Some(s.clone());
                            s.effective_ret()
                        })
                        .unwrap_or(Ty::Unknown)
                }
            },
            Ty::Bytes => match field {
                "size" | "len" => Ty::UInt64,
                "empty?" => Ty::Bool,
                "byte_at" => Ty::UInt8,
                "slice" | "as_bytes" => Ty::Bytes,
                "to_array" => Ty::Array(Box::new(Ty::UInt8)),
                "as_ptr" => Ty::RawPtr,
                "as_cstr" => {
                    self.errors.push(
                        Diagnostic::new(
                            "cannot call `.as_cstr` on a `Bytes` slice (not guaranteed NUL-terminated); use an owned `String`",
                            span,
                        )
                        .with_code("F0004")
                        .with_label("`Bytes` is not guaranteed NUL-terminated")
                        .with_help("convert to an owned `String` or `CString` before calling `.as_cstr`"),
                    );
                    Ty::CStr
                }
                _ => self
                    .methods
                    .get(&("Bytes".to_string(), field.to_string()))
                    .map(|s| {
                        resolved_sig = Some(s.clone());
                        s.ret.clone()
                    })
                    .unwrap_or(Ty::Unknown),
            },
            Ty::RawPtr | Ty::CStr => match field {
                "null?" | "is_null?" => Ty::Bool,
                _ => Ty::Unknown,
            },
            Ty::Array(elem) => match field {
                "size" | "len" => Ty::UInt64,
                "empty?" | "any?" | "all?" | "none?" | "contains?" => Ty::Bool,
                "as_ptr" | "as_mut_ptr" => Ty::RawPtr,
                "as_bytes" => Ty::Bytes,
                "clear!" | "push!" | "reverse!" | "resize!" | "each" | "each_with_index" => {
                    Ty::Unit
                }
                "extend_bytes!" => {
                    self.check_array_receiver_mutable(base, "`.extend_bytes!`", span, env, ctx);
                    if !matches!(elem.base_ty(), Ty::UInt8) && !elem.is_unresolved() {
                        let elem_s = elem.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!(
                                    "`.extend_bytes!` is only supported on `Array[UInt8]`, found `Array[{elem_s}]`"
                                ),
                                span,
                            )
                            .with_code("T0004")
                            .with_label(format!("requires `Array[UInt8]`, found `Array[{elem_s}]`"))
                            .with_help("use `.push!` in a loop for non-byte arrays"),
                        );
                    }
                    Ty::Unit
                }
                "first" | "last" | "pop!" | "sum" => elem.as_ref().clone(),
                "map" | "flat_map" => Ty::Array(Box::new(Ty::Unknown)),
                "select" | "reject" | "take" | "drop" | "to_a" => Ty::Array(elem.clone()),
                "count" => Ty::Int64,
                "find" => Ty::Option(elem.clone()),
                "reduce" | "inject" => Ty::Unknown,
                "clone" => {
                    if let Some(s) = self.methods.get(&("Array".to_string(), "clone".to_string())) {
                        resolved_sig = Some(s.clone());
                        s.ret.clone()
                    } else {
                        self.errors.push(
                            Diagnostic::new(
                                "type `Array` does not implement `.clone`".to_string(),
                                span,
                            )
                            .with_code("T0007")
                            .with_label("`Array[T]` has no built-in `.clone` method")
                            .with_help(
                                "use `.to_a` for a shallow copy or build a new array cloning elements explicitly",
                            ),
                        );
                        Ty::Array(elem.clone())
                    }
                }
                _ => self
                    .methods
                    .get(&("Array".to_string(), field.to_string()))
                    .map(|s| {
                        resolved_sig = Some(s.clone());
                        s.ret.clone()
                    })
                    .unwrap_or(Ty::Unknown),
            },
            Ty::FixedArray(_, _) => match field {
                "size" | "len" => Ty::UInt64,
                "empty?" => Ty::Bool,
                "as_ptr" | "as_mut_ptr" => Ty::RawPtr,
                "clone" => {
                    let bty_s = bty.display_name();
                    self.errors.push(
                        Diagnostic::new(
                            format!("type `{bty_s}` does not implement `.clone`"),
                            span,
                        )
                        .with_code("T0007")
                        .with_label(format!("`{bty_s}` has no built-in `.clone` method"))
                        .with_help("copy `FixedArray` values by assignment or clone elements explicitly in a loop"),
                    );
                    bty.base_ty().clone()
                }
                _ => Ty::Unknown,
            },
            Ty::Pool(elem) => match field {
                "size" | "len" => Ty::UInt64,
                "empty?" | "is_empty?" | "contains?" | "remove!" | "with_pair!" => Ty::Bool,
                "insert!" => Ty::Handle(elem.clone()),
                "get" | "take!" => Ty::Option(elem.clone()),
                "at" => Ty::Option(Box::new(Ty::PoolCursor(elem.clone()))),
                "each_mut" => Ty::Unit,
                _ => Ty::Unknown,
            },
            Ty::Handle(_) => match field {
                "idx" | "gen" => Ty::UInt32,
                _ => Ty::Unknown,
            },
            Ty::PoolCursor(elem) => match field {
                "handle" => Ty::Handle(elem.clone()),
                "go" => Ty::Option(Box::new(Ty::PoolCursor(elem.clone()))),
                _ => match elem.base_ty() {
                    Ty::Struct { name, .. } => {
                        let (ty, sig) =
                            self.resolve_struct_member(name, field, false, base, span, env);
                        resolved_sig = sig;
                        match ty.base_ty() {
                            Ty::Handle(t) if t.base_ty() == elem.base_ty() => {
                                Ty::Option(Box::new(Ty::PoolCursor(elem.clone())))
                            }
                            Ty::Option(inner_h)
                                if matches!(inner_h.base_ty(), Ty::Handle(t) if t.base_ty() == elem.base_ty()) =>
                            {
                                Ty::Option(Box::new(Ty::PoolCursor(elem.clone())))
                            }
                            _ => ty,
                        }
                    }
                    Ty::Enum(name) => {
                        let (ty, sig) = self.resolve_enum_member(name, field, base, span, env);
                        resolved_sig = sig;
                        ty
                    }
                    _ => Ty::Unknown,
                },
            },
            Ty::Shared(inner) => match field {
                "get" => inner.as_ref().clone(),
                "clone" => Ty::Shared(inner.clone()),
                "strong_count" => Ty::Int64,
                "ptr_eq?" => Ty::Bool,
                _ => {
                    let res = match inner.base_ty() {
                        Ty::Struct { name, .. } => {
                            let (ty, sig) =
                                self.resolve_struct_member(name, field, false, base, span, env);
                            resolved_sig = sig;
                            ty
                        }
                        Ty::Enum(name) => {
                            let (ty, sig) =
                                self.resolve_enum_member(name, field, base, span, env);
                            resolved_sig = sig;
                            ty
                        }
                        Ty::String | Ty::Str => match field {
                            "size" | "len" | "byte_len" | "bytesize" => Ty::Int64,
                            "empty?" | "blank?" => Ty::Bool,
                            "trim" | "as_str" | "slice" | "slice_bytes" => Ty::Str,
                            _ => Ty::Unknown,
                        },
                        _ => Ty::Unknown,
                    };
                    if resolved_sig.is_some() {
                        let inner_type_name = match inner.base_ty() {
                            Ty::Struct { name, .. } | Ty::Enum(name) => Some(name.clone()),
                            _ => None,
                        };
                        let is_mutating_method = field.ends_with('!')
                            || inner_type_name.as_ref().is_some_and(|tn| {
                                self.mutating_methods
                                    .contains(&(tn.clone(), field.to_string()))
                            });
                        if is_mutating_method {
                            self.errors.push(
                                Diagnostic::new(
                                    format!(
                                        "cannot call mutating method `{field}` on immutable `Shared[{}]` (acyclic ARC is strictly read-only)",
                                        inner.display_name()
                                    ),
                                    span,
                                )
                                .with_code("M0002")
                                .with_label("`Shared[T]` exposes read-only access to prevent reference cycles")
                                .with_help("clone the inner value via `.get`, or use `Locked[T]` (`std.sync.mutex`) for shared mutable state"),
                            );
                        }
                    }
                    res
                }
            },
            Ty::Box(inner) => match field {
                "value" | "unbox" | "into_inner" => inner.as_ref().clone(),
                "clone" => Ty::Box(inner.clone()),
                _ => match inner.base_ty() {
                    Ty::Struct { name, .. } => {
                        let (ty, sig) =
                            self.resolve_struct_member(name, field, false, base, span, env);
                        resolved_sig = sig;
                        ty
                    }
                    Ty::Enum(name) => {
                        let (ty, sig) = self.resolve_enum_member(name, field, base, span, env);
                        resolved_sig = sig;
                        ty
                    }
                    Ty::String | Ty::Str => match field {
                        "size" | "len" | "byte_len" | "bytesize" => Ty::Int64,
                        "empty?" | "blank?" => Ty::Bool,
                        "trim" | "as_str" | "slice" | "slice_bytes" => Ty::Str,
                        _ => Ty::Unknown,
                    },
                    _ => Ty::Unknown,
                },
            },
            Ty::TypeParam(tp) if field == "clone" => {
                let has_clone_bound = self
                    .active_type_param_bounds
                    .get(tp)
                    .is_some_and(|bs| bs.contains("Clone"));
                if !has_clone_bound {
                    self.errors.push(
                        Diagnostic::new(
                            format!(
                                "cannot call `.clone` on generic type parameter `{tp}` without a `Clone` bound"
                            ),
                            span,
                        )
                        .with_code("T0007")
                        .with_label(format!("`{tp}` is not constrained by `Clone`"))
                        .with_help(format!("add a `Clone` trait bound: `[{tp}: Clone]`")),
                    );
                }
                Ty::TypeParam(tp.clone())
            }
            _ => Ty::Unknown,
        };
        if matches!(inner_ty, Ty::Unknown) && resolved_sig.is_none() {
            let narrowed_option_inner = if !safe_nav {
                if let ExprKind::Ident(name) = &base.kind {
                    env.get(name)
                        .and_then(|v| v.original_option_ty.as_ref())
                        .and_then(|orig| match orig.base_ty() {
                            Ty::Option(inner) => Some(inner.as_ref().clone()),
                            _ => None,
                        })
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(opt_inner) = narrowed_option_inner {
                match field {
                    "some?" | "is_some?" | "none?" | "is_none?" => {
                        inner_ty = Ty::Bool;
                    }
                    "unwrap_or" => {
                        inner_ty = opt_inner;
                    }
                    "unwrap" => {
                        self.errors.push(
                            Diagnostic::new(
                                "`.unwrap` does not exist in Demantoid (Demantoid is a panic-free language)".to_string(),
                                span,
                            )
                            .with_code("T0020")
                            .with_label("`.unwrap` is not part of the language because it can panic at runtime")
                            .with_help(
                                "this `Option` is already narrowed to its inner value — use the variable directly instead of `.unwrap`",
                            ),
                        );
                        inner_ty = opt_inner;
                    }
                    "ok?" | "is_ok?" | "err?" | "is_err?" | "unwrap_err" => {
                        let inner_s = opt_inner.display_name();
                        self.errors.push(
                            Diagnostic::new(
                                format!("cannot call `.{field}` on non-Result type `Option[{inner_s}]`"),
                                span,
                            )
                            .with_code("T0008")
                            .with_label(format!("`.{field}` is only available on `Result[T, E]`"))
                            .with_help("use `.some?`, `.none?`, or `match` on `Option` values"),
                        );
                    }
                    _ => {}
                }
            } else {
                let recv_ty = match bty.base_ty() {
                    Ty::Option(inner) if safe_nav => inner.base_ty(),
                    other => other,
                };
                let is_known_struct_field = matches!(
                    recv_ty,
                    Ty::Struct { name, .. }
                        if self
                            .structs
                            .get(name)
                            .is_some_and(|st| st.field_map.contains_key(field))
                );
                let is_known_trait_method = matches!(
                    recv_ty,
                    Ty::Trait(name) | Ty::AnyTrait(name)
                        if self
                            .traits
                            .get(name)
                            .is_some_and(|t| t.all_methods.contains(field))
                );
                if !recv_ty.is_unresolved() && !is_known_struct_field && !is_known_trait_method {
                    match field {
                        "unwrap" | "unwrap_or"
                            if !matches!(recv_ty, Ty::Option(_) | Ty::Result(_, _)) =>
                        {
                            let r_s = recv_ty.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!("cannot call `.{field}` on non-Option/Result type `{r_s}`"),
                                    span,
                                )
                                .with_code("T0008")
                                .with_label(format!("`{r_s}` is neither `Option` nor `Result`"))
                                .with_help("use the value directly without calling `.unwrap`"),
                            );
                        }
                        "some?" | "is_some?" | "none?" | "is_none?"
                            if !matches!(recv_ty, Ty::Option(_)) =>
                        {
                            let r_s = recv_ty.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!("cannot call `.{field}` on non-Option type `{r_s}`"),
                                    span,
                                )
                                .with_code("T0008")
                                .with_label(format!("`.{field}` requires `Option[T]`, found `{r_s}`"))
                                .with_help("if this is a `Result`, use `.ok?` / `.err?` instead"),
                            );
                        }
                        "ok?" | "is_ok?" | "err?" | "is_err?" | "unwrap_err"
                            if !matches!(recv_ty, Ty::Result(_, _)) =>
                        {
                            let r_s = recv_ty.display_name();
                            self.errors.push(
                                Diagnostic::new(
                                    format!("cannot call `.{field}` on non-Result type `{r_s}`"),
                                    span,
                                )
                                .with_code("T0008")
                                .with_label(format!("`.{field}` requires `Result[T, E]`, found `{r_s}`"))
                                .with_help("if this is an `Option`, use `.some?` / `.none?` instead"),
                            );
                        }
                        _ => {}
                    }
                }
            }
        }
        let res_ty = if safe_nav && !matches!(inner_ty, Ty::Option(_)) {
            Ty::Option(Box::new(inner_ty))
        } else {
            inner_ty
        };
        (res_ty, borigin, resolved_sig)
    }

    fn is_option_or_result_builtin_field(field: &str) -> bool {
        matches!(
            field,
            "unwrap"
                | "unwrap_or"
                | "some?"
                | "is_some?"
                | "none?"
                | "is_none?"
                | "ok?"
                | "is_ok?"
                | "err?"
                | "is_err?"
                | "unwrap_err"
        )
    }

    fn is_static_type_receiver(&self, base: &Expr, env: &HashMap<String, VarInfo>) -> bool {
        match &base.kind {
            ExprKind::Ident(n) => {
                !env.contains_key(n)
                    && (self.structs.contains_key(n) || self.enums.contains_key(n))
            }
            ExprKind::FieldAccess {
                base: inner,
                field: tname,
                safe_nav: false,
            } => {
                !Self::extract_root_ident(inner).is_some_and(|r| env.contains_key(r))
                    && (self.structs.contains_key(tname) || self.enums.contains_key(tname))
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
                block,
            } if !type_args.is_empty() && args.is_empty() && block.is_none() => {
                Self::extract_type_expr_ident(callee)
                    .is_some_and(|t| self.structs.contains_key(t) || self.enums.contains_key(t))
            }
            _ => false,
        }
    }

    fn qualified_module_fn_hint(
        &self,
        base: &Expr,
        field: &str,
        env: &HashMap<String, VarInfo>,
    ) -> Option<String> {
        if let ExprKind::FieldAccess {
            base: mod_base,
            field: type_name,
            safe_nav: false,
        } = &base.kind
        {
            if let Some(mod_expr) = Self::extract_dotted_ident(mod_base) {
                let root = mod_expr.split('.').next().unwrap_or("");
                if !env.contains_key(root) {
                    if let Some(m) = self.import_aliases.get(&mod_expr) {
                        if self.module_pub_fns.contains_key(&(m.clone(), field.to_string())) {
                            return Some(format!(
                                "did you mean module function `{mod_expr}.{field}` instead of `{mod_expr}.{type_name}.{field}`?"
                            ));
                        }
                    }
                }
            }
        }
        None
    }

    fn lookup_trait_impl_method(&self, type_name: &str, field: &str) -> Option<(Ty, Option<FnSig>)> {
        let impld = self.trait_impls.get(type_name)?;
        for tr_name in impld {
            if let Some(tr) = self.traits.get(tr_name) {
                if tr.all_methods.contains(field) {
                    let sig = tr.method_sigs.get(field).cloned();
                    let ret = sig
                        .as_ref()
                        .map(FnSig::effective_ret)
                        .unwrap_or(Ty::Unknown);
                    return Some((ret, sig));
                }
            }
        }
        None
    }

    fn resolve_struct_member(
        &mut self,
        name: &str,
        field: &str,
        is_static_receiver: bool,
        base: &Expr,
        span: Span,
        env: &HashMap<String, VarInfo>,
    ) -> (Ty, Option<FnSig>) {
        if !is_static_receiver {
            if let Some(fty) = self
                .structs
                .get(name)
                .and_then(|st| st.field_map.get(field))
                .cloned()
            {
                return (fty, None);
            }
        }
        if let Some(sig) = self.methods.get(&(name.to_string(), field.to_string())).cloned() {
            return (sig.effective_ret(), Some(sig));
        }
        if name == "Map" {
            let alias = match field {
                "contains?" => Some("has?"),
                "remove!" => Some("delete!"),
                _ => None,
            };
            if let Some(a) = alias {
                if let Some(sig) = self.methods.get(&("Map".to_string(), a.to_string())).cloned() {
                    return (sig.effective_ret(), Some(sig));
                }
            }
        }
        if let Some((ret, sig)) = self.lookup_trait_impl_method(name, field) {
            return (ret, sig);
        }
        if !is_static_receiver && Self::is_option_or_result_builtin_field(field) {
            return (Ty::Unknown, None);
        }
        let Some(st) = self.structs.get(name).cloned() else {
            return (Ty::Unknown, None);
        };
        if field == "clone" {
            self.errors.push(
                Diagnostic::new(
                    format!("type `{name}` does not implement `clone`"),
                    span,
                )
                .with_code("T0007")
                .with_label(format!("no `clone` method or `Clone` implementation on `{name}`"))
                .with_help(format!(
                    "add `#[derive(Clone)]` above `struct {name}` or implement `pub def clone -> Self` in `impl {name}`"
                )),
            );
            return (
                Ty::Struct {
                    name: st.name,
                    is_view: st.is_view,
                },
                None,
            );
        }
        let mut diag = if is_static_receiver {
            Diagnostic::new(
                format!("no associated function or method `{field}` on struct `{name}`"),
                span,
            )
            .with_code("T0003")
            .with_label(format!("no associated function `{field}` on `{name}`"))
        } else {
            Diagnostic::new(
                format!("no field or method `{field}` on struct `{name}`"),
                span,
            )
            .with_code("T0003")
            .with_label(format!("unknown field or method `{field}` on `{name}`"))
        };
        if let Some(mod_hint) = self.qualified_module_fn_hint(base, field, env) {
            diag = diag.with_help(mod_hint);
        } else if is_static_receiver && st.field_map.contains_key(field) {
            diag = diag.with_help(format!(
                "`{field}` is an instance field on `{name}`, not an associated function"
            ));
        } else {
            let mut cands: Vec<&str> = Vec::new();
            if !is_static_receiver {
                cands.extend(st.field_map.keys().map(String::as_str));
            }
            cands.extend(
                self.methods
                    .keys()
                    .filter(|(t, _)| t == name)
                    .map(|(_, m)| m.as_str()),
            );
            if let Some(cand) = Self::closest_match(field, cands) {
                diag = diag.with_help(format!("did you mean `{cand}`?"));
            } else if !is_static_receiver && !st.fields.is_empty() {
                let fnames: Vec<&str> = st.fields.iter().take(8).map(|(n, _, _)| n.as_str()).collect();
                let suffix = if st.fields.len() > 8 { ", ..." } else { "" };
                diag = diag.with_help(format!(
                    "available fields on `{name}`: {}{suffix}",
                    fnames.join(", ")
                ));
            }
        }
        self.errors.push(diag);
        (Ty::Unknown, None)
    }

    fn resolve_enum_member(
        &mut self,
        name: &str,
        field: &str,
        base: &Expr,
        span: Span,
        env: &HashMap<String, VarInfo>,
    ) -> (Ty, Option<FnSig>) {
        if let Some(sig) = self.methods.get(&(name.to_string(), field.to_string())).cloned() {
            return (sig.effective_ret(), Some(sig));
        }
        if let Some((ret, sig)) = self.lookup_trait_impl_method(name, field) {
            return (ret, sig);
        }
        if !self.is_static_type_receiver(base, env) && Self::is_option_or_result_builtin_field(field)
        {
            return (Ty::Unknown, None);
        }
        if !self.enums.contains_key(name) {
            return (Ty::Unknown, None);
        }
        if field == "clone" {
            self.errors.push(
                Diagnostic::new(
                    format!("type `{name}` does not implement `clone`"),
                    span,
                )
                .with_code("T0007")
                .with_label(format!("no `clone` method or `Clone` implementation on `{name}`"))
                .with_help(format!(
                    "add `#[derive(Clone)]` above `enum {name}` or implement `pub def clone -> Self` in `impl {name}`"
                )),
            );
            return (Ty::Enum(name.to_string()), None);
        }
        let mut diag = Diagnostic::new(
            format!("no method or associated function `{field}` on enum `{name}`"),
            span,
        )
        .with_code("T0003")
        .with_label(format!("`{name}` has no method `{field}`"));
        if self
            .enums
            .get(name)
            .is_some_and(|vs| vs.iter().any(|v| v == field))
        {
            diag = diag.with_help(format!(
                "did you mean enum variant `{name}::{field}` (use `::` instead of `.`)?"
            ));
        } else if let Some(mod_hint) = self.qualified_module_fn_hint(base, field, env) {
            diag = diag.with_help(mod_hint);
        } else {
            let cands: Vec<&str> = self
                .methods
                .keys()
                .filter(|(t, _)| t == name)
                .map(|(_, m)| m.as_str())
                .collect();
            if let Some(cand) = Self::closest_match(field, cands) {
                diag = diag.with_help(format!("did you mean `{cand}`?"));
            }
        }
        self.errors.push(diag);
        (Ty::Unknown, None)
    }
}
