use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_opt::IntRangeBound;

use crate::*;

#[derive(Debug, Clone)]
pub(crate) struct DropVar {
    pub(crate) name: String,
    pub(crate) ptr: String,
    pub(crate) ty: CgTy,
    pub(crate) flag_ptr: String,
}

#[derive(Debug, Clone)]
pub(crate) struct InlineRetFrame {
    pub(crate) end_lbl: String,
    pub(crate) res_slot: Option<LocalSlot>,
    pub(crate) ret_ty: CgTy,
    pub(crate) base_drop_depth: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct YieldTarget {
    pub(crate) block: Block,
    pub(crate) caller_locals: HashMap<String, LocalSlot>,
    pub(crate) caller_narrowed: HashMap<String, LocalSlot>,
    pub(crate) caller_owner: Option<String>,
    pub(crate) caller_subst: HashMap<String, CgTy>,
    pub(crate) caller_mod: String,
    pub(crate) caller_loop_stack: Vec<(String, usize, String, usize)>,
    pub(crate) caller_inline_ret_stack: Vec<InlineRetFrame>,
}

#[derive(Clone, Debug)]
pub(crate) struct CoalescedArrayBounds {
    pub(crate) base_elem_ptr: String,
    pub(crate) elem_ll: String,
    pub(crate) max_k: u64,
}

pub(crate) struct FnEmitCtx {
    pub(crate) fn_name: String,
    pub(crate) llvm_name: String,
    pub(crate) is_tail_recursive: bool,
    pub(crate) is_verified: bool,
    pub(crate) in_trusted_block: bool,
    pub(crate) saturating_mode: bool,
    pub(crate) active_cpu_features: Vec<String>,
    pub(crate) task_env_ty: Option<String>,
    pub(crate) immutable_param_bounds: HashMap<String, IntRangeBound>,
    pub(crate) owner: Option<String>,
    pub(crate) ret_ty: CgTy,
    pub(crate) ret_binding: String,
    pub(crate) locals: HashMap<String, LocalSlot>,
    pub(crate) old_snapshots: HashMap<String, Val>,
    pub(crate) contracts: Vec<ContractClause>,
    pub(crate) defers: Vec<(String, Vec<Stmt>)>,
    pub(crate) drop_scopes: Vec<Vec<DropVar>>,
    pub(crate) task_scopes: Vec<(String, usize)>,
    pub(crate) in_io_scope: bool,
    pub(crate) lock_guards: Vec<(String, usize, Option<String>)>,
    pub(crate) loop_stack: Vec<(String, usize, String, usize)>, // (break_lbl, break_drop_depth, cont_lbl, cont_drop_depth)
    pub(crate) yield_stack: Vec<YieldTarget>,
    pub(crate) inline_ret_stack: Vec<InlineRetFrame>,
    pub(crate) narrowed_option_origins: HashMap<String, LocalSlot>,
    pub(crate) terminated: bool,
    pub(crate) subst: HashMap<String, CgTy>,
    pub(crate) expected_ty: Option<CgTy>,
    pub(crate) mock_builders: HashMap<String, (String, String)>,
    pub(crate) coalesced_array_bounds: HashMap<(String, String), CoalescedArrayBounds>,
    pub(crate) unchecked_arrays: HashMap<String, UncheckedArrayInfo>,
    pub(crate) unchecked_push_arrays: HashMap<String, UncheckedPushInfo>,
    pub(crate) in_versioned_loop: bool,
    pub(crate) in_assume_guarded_loop: bool,
    pub(crate) ret_by_val: bool,
    pub(crate) ret_int_abi_ty: Option<&'static str>,
    pub(crate) rvo_dest: Option<String>,
    pub(crate) allow_verified_opts: bool,
    pub(crate) verified_in_bounds: HashSet<(String, String)>,
    pub(crate) stack_promoted_arrays: HashMap<String, usize>,
    pub(crate) active_stack_promoted_arrays: HashSet<String>,
    pub(crate) container_alloc_hints: HashMap<String, demantoid_opt::ContainerAllocHint>,
    pub(crate) mut_params: HashSet<String>,
}

#[derive(Clone)]
pub(crate) struct UncheckedArrayInfo {
    pub(crate) data_ptr: String,
    pub(crate) alias_mds: Option<(usize, usize)>,
}

#[derive(Clone)]
pub(crate) struct UncheckedPushInfo {
    pub(crate) data_ptr: String,
    pub(crate) len_slot_ptr: String,
    pub(crate) alias_mds: Option<(usize, usize)>,
}

pub(crate) fn sanitize_sym(name: &str) -> String {
    name.replace('!', "_bang").replace('?', "_q")
}

pub(crate) fn parse_int_literal_u128(raw: &str) -> Option<u128> {
    let mut s = raw;
    for suf in [
        "_i128", "_u128", "_i64", "_u64", "_i32", "_u32", "_i16", "_u16", "_i8", "_u8", "_isize",
        "_usize", "_size",
    ] {
        if let Some(stripped) = s.strip_suffix(suf) {
            s = stripped;
            break;
        }
    }
    let cleaned = s.replace('_', "");
    if let Some(hex) = cleaned.strip_prefix("0x").or_else(|| cleaned.strip_prefix("0X")) {
        u128::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = cleaned.strip_prefix("0b").or_else(|| cleaned.strip_prefix("0B")) {
        u128::from_str_radix(bin, 2).ok()
    } else if let Some(oct) = cleaned.strip_prefix("0o").or_else(|| cleaned.strip_prefix("0O")) {
        u128::from_str_radix(oct, 8).ok()
    } else {
        cleaned.parse::<u128>().ok()
    }
}

pub(crate) fn parse_int_literal_i128(raw: &str) -> Option<i128> {
    parse_int_literal_u128(raw).map(|u| u as i128)
}

pub(crate) fn parse_int_literal(raw: &str) -> Option<i64> {
    let cleaned = raw
        .split('_')
        .take_while(|part| {
            part.chars()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, 'x' | 'X' | 'b' | 'B' | 'o' | 'O'))
        })
        .collect::<String>();
    if let Some(hex) = cleaned.strip_prefix("0x").or_else(|| cleaned.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16)
            .or_else(|_| u64::from_str_radix(hex, 16).map(|u| u as i64))
            .ok()
    } else if let Some(bin) = cleaned.strip_prefix("0b").or_else(|| cleaned.strip_prefix("0B")) {
        i64::from_str_radix(bin, 2)
            .or_else(|_| u64::from_str_radix(bin, 2).map(|u| u as i64))
            .ok()
    } else if let Some(oct) = cleaned.strip_prefix("0o").or_else(|| cleaned.strip_prefix("0O")) {
        i64::from_str_radix(oct, 8)
            .or_else(|_| u64::from_str_radix(oct, 8).map(|u| u as i64))
            .ok()
    } else {
        cleaned
            .parse::<i64>()
            .or_else(|_| cleaned.parse::<u64>().map(|u| u as i64))
            .ok()
    }
}
