//! Pure-Rust Mock, Stub, Spy, Factory-Sequence, and Ambient RSpec Runtime (`demantoid-rt`)
//!
//! Zero external dependencies. Only referenced by binaries compiled with `#[cfg(test)]` / `dm test`.
//! Production builds (`dm build`) never emit references to any symbol in this module.

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::string::DmStr;

// ============================================================================
// Global Lock-Free Fast-Path Counters
// ============================================================================

/// Number of active mock rules/spies across all open scopes.
/// Checked with a single relaxed atomic load before touching any mutex.
static MOCK_ACTIVE_COUNT: AtomicUsize = AtomicUsize::new(0);
static NEXT_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_SCOPE_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_RULE_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_CALL_SEQ: AtomicU64 = AtomicU64::new(1);

// ============================================================================
// Factory Sequence Counters
// ============================================================================

static FACTORY_SEQS: OnceLock<Mutex<HashMap<u64, i64>>> = OnceLock::new();

fn factory_seqs() -> &'static Mutex<HashMap<u64, i64>> {
    FACTORY_SEQS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[no_mangle]
pub extern "C" fn dm_factory_next_seq(seq_id: u64) -> i64 {
    let mut map = factory_seqs().lock().unwrap_or_else(|e| e.into_inner());
    let entry = map.entry(seq_id).or_insert(0);
    *entry += 1;
    *entry
}

#[no_mangle]
pub extern "C" fn dm_factory_reset_sequences() {
    let mut map = factory_seqs().lock().unwrap_or_else(|e| e.into_inner());
    map.clear();
}

// ============================================================================
// Owned Value Wrapper (MVS-safe clone + drop for stubbed return values & matchers)
// ============================================================================

type CloneFn = unsafe extern "C" fn(*const u8, *mut u8);
type DropFn = unsafe extern "C" fn(*mut u8);
type EqFn = unsafe extern "C" fn(*const u8, *const u8) -> i32;
type PredFn = unsafe extern "C" fn(*mut u8, *const u8) -> i32;

struct OwnedVal {
    bytes: Vec<u8>,
    clone_fn: Option<CloneFn>,
    drop_fn: Option<DropFn>,
}

unsafe impl Send for OwnedVal {}

impl OwnedVal {
    unsafe fn from_raw(
        ptr: *const u8,
        size: usize,
        clone_fn: Option<CloneFn>,
        drop_fn: Option<DropFn>,
    ) -> Self {
        let mut bytes = vec![0u8; size];
        if size > 0 && !ptr.is_null() {
            ptr::copy_nonoverlapping(ptr, bytes.as_mut_ptr(), size);
        }
        Self {
            bytes,
            clone_fn,
            drop_fn,
        }
    }

    unsafe fn copy_or_clone_into(&self, out_ptr: *mut u8) {
        if self.bytes.is_empty() || out_ptr.is_null() {
            return;
        }
        if let Some(cf) = self.clone_fn {
            cf(self.bytes.as_ptr(), out_ptr);
        } else {
            ptr::copy_nonoverlapping(self.bytes.as_ptr(), out_ptr, self.bytes.len());
        }
    }
}

impl Drop for OwnedVal {
    fn drop(&mut self) {
        if let Some(df) = self.drop_fn {
            if !self.bytes.is_empty() {
                unsafe {
                    df(self.bytes.as_mut_ptr());
                }
            }
        }
    }
}

// ============================================================================
// Argument Matchers, Actions, Rules, Calls, and Scopes
// ============================================================================

enum ArgMatcher {
    Any,
    Exact {
        expected: OwnedVal,
        eq_fn: Option<EqFn>,
        desc: String,
    },
    Pred {
        pred_fn: PredFn,
        env_ptr: *mut u8,
        env_drop: Option<DropFn>,
        desc: String,
    },
    RangeI64 {
        lo: i64,
        hi: i64,
        inclusive: bool,
    },
    RangeU64 {
        lo: u64,
        hi: u64,
        inclusive: bool,
    },
}

unsafe impl Send for ArgMatcher {}

impl Drop for ArgMatcher {
    fn drop(&mut self) {
        if let ArgMatcher::Pred {
            env_ptr,
            env_drop: Some(df),
            ..
        } = self
        {
            if !env_ptr.is_null() {
                unsafe {
                    df(*env_ptr);
                }
            }
        }
    }
}

impl ArgMatcher {
    unsafe fn matches(&self, arg_ptr: *const u8) -> bool {
        match self {
            ArgMatcher::Any => true,
            ArgMatcher::Exact {
                expected, eq_fn, ..
            } => {
                if arg_ptr.is_null() {
                    return false;
                }
                if let Some(eq) = eq_fn {
                    eq(arg_ptr, expected.bytes.as_ptr()) != 0
                } else {
                    let slice = core::slice::from_raw_parts(arg_ptr, expected.bytes.len());
                    slice == expected.bytes.as_slice()
                }
            }
            ArgMatcher::Pred {
                pred_fn, env_ptr, ..
            } => {
                if arg_ptr.is_null() {
                    return false;
                }
                pred_fn(*env_ptr, arg_ptr) != 0
            }
            ArgMatcher::RangeI64 { lo, hi, inclusive } => {
                if arg_ptr.is_null() {
                    return false;
                }
                let v = ptr::read_unaligned(arg_ptr as *const i64);
                if *inclusive {
                    v >= *lo && v <= *hi
                } else {
                    v >= *lo && v < *hi
                }
            }
            ArgMatcher::RangeU64 { lo, hi, inclusive } => {
                if arg_ptr.is_null() {
                    return false;
                }
                let v = ptr::read_unaligned(arg_ptr as *const u64);
                if *inclusive {
                    v >= *lo && v <= *hi
                } else {
                    v >= *lo && v < *hi
                }
            }
        }
    }

    fn describe(&self) -> String {
        match self {
            ArgMatcher::Any => "any_arg".to_string(),
            ArgMatcher::Exact { desc, .. } => desc.clone(),
            ArgMatcher::Pred { desc, .. } => desc.clone(),
            ArgMatcher::RangeI64 { lo, hi, inclusive } => {
                if *inclusive {
                    format!("in_range({lo}..{hi})")
                } else {
                    format!("in_range({lo}...{hi})")
                }
            }
            ArgMatcher::RangeU64 { lo, hi, inclusive } => {
                if *inclusive {
                    format!("in_range({lo}..{hi})")
                } else {
                    format!("in_range({lo}...{hi})")
                }
            }
        }
    }
}

enum MockAction {
    None,
    CallOriginal,
    ReturnValue(OwnedVal),
    ReturnSequence {
        values: Vec<OwnedVal>,
        next_idx: usize,
    },
    CallFn {
        fn_ptr: *const c_void,
        env_ptr: *mut u8,
        env_drop: Option<DropFn>,
    },
}

unsafe impl Send for MockAction {}

impl Drop for MockAction {
    fn drop(&mut self) {
        if let MockAction::CallFn {
            env_ptr,
            env_drop: Some(df),
            ..
        } = self
        {
            if !env_ptr.is_null() {
                unsafe {
                    df(*env_ptr);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RuleKind {
    Allow,
    Expect,
    ExpectNoCall,
    Spy,
}

struct MockRule {
    id: u64,
    target_id: u64,
    target_name: String,
    instance_id: u64,
    kind: RuleKind,
    matchers: Option<Vec<ArgMatcher>>,
    action: MockAction,
    min_calls: u64,
    max_calls: u64,
    min_explicit: bool,
    max_explicit: bool,
    ordered: bool,
    matched_calls: u64,
    matched_seqs: Vec<u64>,
}

struct RecordedCall {
    _seq: u64,
    target_id: u64,
    instance_id: u64,
    formatted_args: String,
}

struct MockScope {
    id: u64,
    in_order_mode: bool,
    rules: Vec<MockRule>,
    calls: Vec<RecordedCall>,
}

struct MockRegistry {
    scopes: Vec<MockScope>,
}

impl MockRegistry {
    fn new() -> Self {
        Self {
            scopes: vec![MockScope {
                id: 0,
                in_order_mode: false,
                rules: Vec::new(),
                calls: Vec::new(),
            }],
        }
    }

    fn current_scope_mut(&mut self) -> &mut MockScope {
        if self.scopes.is_empty() {
            self.scopes.push(MockScope {
                id: 0,
                in_order_mode: false,
                rules: Vec::new(),
                calls: Vec::new(),
            });
        }
        self.scopes.last_mut().unwrap()
    }

    fn find_rule_mut(&mut self, rule_id: u64) -> Option<&mut MockRule> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(r) = scope.rules.iter_mut().find(|r| r.id == rule_id) {
                return Some(r);
            }
        }
        None
    }

    fn recompute_active_count(&self) {
        let count: usize = self.scopes.iter().map(|s| s.rules.len()).sum();
        MOCK_ACTIVE_COUNT.store(count, Ordering::Relaxed);
    }
}

static MOCK_REGISTRY: OnceLock<Mutex<MockRegistry>> = OnceLock::new();

fn mock_registry() -> &'static Mutex<MockRegistry> {
    MOCK_REGISTRY.get_or_init(|| Mutex::new(MockRegistry::new()))
}

unsafe fn dm_str_ptr_to_string(s: *const DmStr) -> String {
    if s.is_null() {
        return String::new();
    }
    let st = &*s;
    if st.ptr.is_null() || st.len == 0 {
        return String::new();
    }
    let slice = core::slice::from_raw_parts(st.ptr, st.len);
    String::from_utf8_lossy(slice).into_owned()
}

#[no_mangle]
pub extern "C" fn dm_mock_is_active() -> i32 {
    if MOCK_ACTIVE_COUNT.load(Ordering::Relaxed) > 0 {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn dm_mock_has_target(target_id: u64) -> i32 {
    if MOCK_ACTIVE_COUNT.load(Ordering::Relaxed) == 0 {
        return 0;
    }
    let reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    for scope in reg.scopes.iter().rev() {
        if scope.rules.iter().any(|r| r.target_id == target_id) {
            return 1;
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn dm_mock_next_instance_id() -> u64 {
    NEXT_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)
}

#[no_mangle]
pub extern "C" fn dm_mock_scope_enter() -> u64 {
    let id = NEXT_SCOPE_ID.fetch_add(1, Ordering::Relaxed);
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    reg.scopes.push(MockScope {
        id,
        in_order_mode: false,
        rules: Vec::new(),
        calls: Vec::new(),
    });
    id
}

#[no_mangle]
pub extern "C" fn dm_mock_set_in_order(flag: i32) {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    reg.current_scope_mut().in_order_mode = flag != 0;
}

fn format_cardinality(rule: &MockRule) -> String {
    if rule.min_calls == 0 && rule.max_calls == 0 {
        "0 times (never)".to_string()
    } else if rule.min_calls == rule.max_calls {
        if rule.min_calls == 1 {
            "1 time (once)".to_string()
        } else if rule.min_calls == 2 {
            "2 times (twice)".to_string()
        } else {
            format!("exactly {} times", rule.min_calls)
        }
    } else if rule.max_calls == u64::MAX {
        format!("at least {} time(s)", rule.min_calls)
    } else if rule.min_calls == 0 {
        format!("at most {} time(s)", rule.max_calls)
    } else {
        format!("between {} and {} times", rule.min_calls, rule.max_calls)
    }
}

fn format_matcher_list(matchers: &Option<Vec<ArgMatcher>>) -> String {
    match matchers {
        None => "(any arguments)".to_string(),
        Some(ms) => {
            let parts: Vec<String> = ms.iter().map(|m| m.describe()).collect();
            format!("({})", parts.join(", "))
        }
    }
}

fn format_received_calls(calls: &[RecordedCall], target_id: u64, instance_id: u64) -> String {
    let relevant: Vec<&RecordedCall> = calls
        .iter()
        .filter(|c| c.target_id == target_id && (instance_id == 0 || c.instance_id == instance_id))
        .collect();
    if relevant.is_empty() {
        return "  received calls: (none)".to_string();
    }
    let mut out = String::from("  received calls:");
    for (idx, c) in relevant.iter().enumerate() {
        out.push_str(&format!("\n    {}) ({})", idx + 1, c.formatted_args));
    }
    out
}

fn verify_scope(scope: &MockScope) -> Vec<String> {
    let mut errors = Vec::new();
    let mut last_ordered_seq: u64 = 0;
    let mut last_ordered_name: Option<String> = None;

    for rule in &scope.rules {
        if !matches!(rule.kind, RuleKind::Expect | RuleKind::ExpectNoCall) {
            continue;
        }
        let ok = rule.matched_calls >= rule.min_calls && rule.matched_calls <= rule.max_calls;
        if !ok {
            let expected_card = format_cardinality(rule);
            let with_desc = format_matcher_list(&rule.matchers);
            let received_list = format_received_calls(&scope.calls, rule.target_id, rule.instance_id);
            errors.push(format!(
                "Mock expectation failed for `{}` with {}:\n  expected: {}\n  actual:   {} matching call(s)\n{}",
                rule.target_name, with_desc, expected_card, rule.matched_calls, received_list
            ));
        } else if rule.ordered && rule.min_calls > 0 {
            if let Some(&first_seq) = rule.matched_seqs.first() {
                if first_seq < last_ordered_seq {
                    let prev = last_ordered_name.as_deref().unwrap_or("<previous>");
                    errors.push(format!(
                        "Mock order expectation failed for `{}`: expected call AFTER `{}` (seq {}), but was called earlier (seq {})",
                        rule.target_name, prev, last_ordered_seq, first_seq
                    ));
                }
                if let Some(&max_seq) = rule.matched_seqs.last() {
                    if max_seq > last_ordered_seq {
                        last_ordered_seq = max_seq;
                        last_ordered_name = Some(rule.target_name.clone());
                    }
                }
            }
        }
    }
    errors
}

#[no_mangle]
pub extern "C" fn dm_mock_scope_exit(scope_id: u64) -> i32 {
    let popped_scopes = {
        let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
        let mut popped = Vec::new();
        while reg.scopes.len() > 1 {
            let top_id = reg.scopes.last().unwrap().id;
            let s = reg.scopes.pop().unwrap();
            popped.push(s);
            if top_id == scope_id {
                break;
            }
        }
        reg.recompute_active_count();
        popped
    };

    let mut all_errors = Vec::new();
    for scope in &popped_scopes {
        all_errors.extend(verify_scope(scope));
    }
    // `popped_scopes` drops here, releasing all OwnedVal & env closures outside the mutex lock.
    drop(popped_scopes);

    if all_errors.is_empty() {
        1
    } else {
        for err in &all_errors {
            record_spec_failure(err);
        }
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_mock_rule_new(
    target_id: u64,
    target_name: *const DmStr,
    instance_id: u64,
    kind_code: i32,
) -> u64 {
    let id = NEXT_RULE_ID.fetch_add(1, Ordering::Relaxed);
    let kind = match kind_code {
        1 => RuleKind::Expect,
        2 => RuleKind::ExpectNoCall,
        3 => RuleKind::Spy,
        _ => RuleKind::Allow,
    };
    let (min_calls, max_calls, action) = match kind {
        RuleKind::Allow => (0, u64::MAX, MockAction::None),
        RuleKind::Expect => (1, u64::MAX, MockAction::None),
        RuleKind::ExpectNoCall => (0, 0, MockAction::None),
        RuleKind::Spy => (0, u64::MAX, MockAction::CallOriginal),
    };
    let name = dm_str_ptr_to_string(target_name);
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    let ordered = reg.current_scope_mut().in_order_mode && kind == RuleKind::Expect;
    reg.current_scope_mut().rules.push(MockRule {
        id,
        target_id,
        target_name: name,
        instance_id,
        kind,
        matchers: None,
        action,
        min_calls,
        max_calls,
        min_explicit: false,
        max_explicit: false,
        ordered,
        matched_calls: 0,
        matched_seqs: Vec::new(),
    });
    reg.recompute_active_count();
    id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_begin_with(rule_id: u64) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.matchers = Some(Vec::new());
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_add_matcher_any(rule_id: u64) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.matchers.get_or_insert_with(Vec::new).push(ArgMatcher::Any);
    }
    rule_id
}

#[no_mangle]
pub unsafe extern "C" fn dm_mock_rule_add_matcher_exact(
    rule_id: u64,
    expected_ptr: *const u8,
    val_size: usize,
    eq_fn: Option<EqFn>,
    drop_fn: Option<DropFn>,
    desc: *const DmStr,
) -> u64 {
    let owned = OwnedVal::from_raw(expected_ptr, val_size, None, drop_fn);
    let desc_s = dm_str_ptr_to_string(desc);
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.matchers.get_or_insert_with(Vec::new).push(ArgMatcher::Exact {
            expected: owned,
            eq_fn,
            desc: desc_s,
        });
    }
    rule_id
}

#[no_mangle]
pub unsafe extern "C" fn dm_mock_rule_add_matcher_pred(
    rule_id: u64,
    pred_fn: *const c_void,
    env_ptr: *mut u8,
    env_drop: Option<DropFn>,
    desc: *const DmStr,
) -> u64 {
    let pf: PredFn = core::mem::transmute(pred_fn);
    let desc_s = dm_str_ptr_to_string(desc);
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.matchers.get_or_insert_with(Vec::new).push(ArgMatcher::Pred {
            pred_fn: pf,
            env_ptr,
            env_drop,
            desc: desc_s,
        });
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_add_matcher_range_i64(
    rule_id: u64,
    lo: i64,
    hi: i64,
    inclusive: i32,
) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.matchers.get_or_insert_with(Vec::new).push(ArgMatcher::RangeI64 {
            lo,
            hi,
            inclusive: inclusive != 0,
        });
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_add_matcher_range_u64(
    rule_id: u64,
    lo: u64,
    hi: u64,
    inclusive: i32,
) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.matchers.get_or_insert_with(Vec::new).push(ArgMatcher::RangeU64 {
            lo,
            hi,
            inclusive: inclusive != 0,
        });
    }
    rule_id
}

#[no_mangle]
pub unsafe extern "C" fn dm_mock_rule_set_return_val(
    rule_id: u64,
    val_ptr: *const u8,
    val_size: usize,
    clone_fn: Option<CloneFn>,
    drop_fn: Option<DropFn>,
) -> u64 {
    let owned = OwnedVal::from_raw(val_ptr, val_size, clone_fn, drop_fn);
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.action = MockAction::ReturnValue(owned);
    }
    rule_id
}

#[no_mangle]
pub unsafe extern "C" fn dm_mock_rule_push_return_seq_val(
    rule_id: u64,
    val_ptr: *const u8,
    val_size: usize,
    clone_fn: Option<CloneFn>,
    drop_fn: Option<DropFn>,
) -> u64 {
    let owned = OwnedVal::from_raw(val_ptr, val_size, clone_fn, drop_fn);
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        match &mut r.action {
            MockAction::ReturnSequence { values, .. } => {
                values.push(owned);
            }
            _ => {
                r.action = MockAction::ReturnSequence {
                    values: vec![owned],
                    next_idx: 0,
                };
            }
        }
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_set_call_fn(
    rule_id: u64,
    fn_ptr: *const c_void,
    env_ptr: *mut u8,
    env_drop: Option<DropFn>,
) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.action = MockAction::CallFn {
            fn_ptr,
            env_ptr,
            env_drop,
        };
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_set_call_original(rule_id: u64) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.action = MockAction::CallOriginal;
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_set_exact(rule_id: u64, n: u64) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.min_calls = n;
        r.max_calls = n;
        r.min_explicit = true;
        r.max_explicit = true;
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_set_at_least(rule_id: u64, n: u64) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.min_calls = n;
        r.min_explicit = true;
        if !r.max_explicit {
            r.max_calls = u64::MAX;
        }
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_set_at_most(rule_id: u64, n: u64) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.max_calls = n;
        r.max_explicit = true;
        if !r.min_explicit {
            r.min_calls = 0;
        }
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_set_between(rule_id: u64, lo: u64, hi: u64) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.min_calls = lo;
        r.max_calls = hi;
        r.min_explicit = true;
        r.max_explicit = true;
    }
    rule_id
}

#[no_mangle]
pub extern "C" fn dm_mock_rule_set_ordered(rule_id: u64) -> u64 {
    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = reg.find_rule_mut(rule_id) {
        r.ordered = true;
    }
    rule_id
}

unsafe fn rule_matches_args(rule: &MockRule, arg_ptrs: *const *const u8, arg_count: usize) -> bool {
    let Some(ref ms) = rule.matchers else {
        return true;
    };
    if ms.len() != arg_count {
        return false;
    }
    for (i, m) in ms.iter().enumerate() {
        let ptr = *arg_ptrs.add(i);
        if !m.matches(ptr) {
            return false;
        }
    }
    true
}

/// Returns:
/// - `0`: call original implementation
/// - `1`: stubbed return value was copied/cloned into `out_ret_ptr`
/// - `2`: invoke dynamic callback `*out_call_fn(*out_call_env, actual_args...)`
#[no_mangle]
pub unsafe extern "C" fn dm_mock_dispatch(
    target_id: u64,
    instance_id: u64,
    arg_ptrs: *const *const u8,
    arg_count: usize,
    formatted_args: *const DmStr,
    out_ret_ptr: *mut u8,
    out_call_fn: *mut *const c_void,
    out_call_env: *mut *mut c_void,
) -> i32 {
    if !out_call_fn.is_null() {
        *out_call_fn = ptr::null();
    }
    if !out_call_env.is_null() {
        *out_call_env = ptr::null_mut();
    }
    if MOCK_ACTIVE_COUNT.load(Ordering::Relaxed) == 0 {
        return 0;
    }
    let seq = NEXT_CALL_SEQ.fetch_add(1, Ordering::Relaxed);
    let args_str = dm_str_ptr_to_string(formatted_args);

    let mut reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());

    // Record call in every active scope that mentions this target (usually just current scope).
    for scope in reg.scopes.iter_mut().rev() {
        if scope.rules.iter().any(|r| r.target_id == target_id) {
            scope.calls.push(RecordedCall {
                _seq: seq,
                target_id,
                instance_id,
                formatted_args: args_str.clone(),
            });
        }
    }

    // Track matches across scopes (innermost scope first, newest rule first).
    // Instance-specific rules (`instance_id > 0`) take priority over class-wide (`instance_id == 0`) for action selection.
    let mut chosen_action_loc: Option<(usize, usize, bool)> = None; // (scope_idx, rule_idx, is_instance_specific)

    for s_idx in (0..reg.scopes.len()).rev() {
        let n_rules = reg.scopes[s_idx].rules.len();
        for r_idx in (0..n_rules).rev() {
            let rule = &mut reg.scopes[s_idx].rules[r_idx];
            if rule.target_id != target_id {
                continue;
            }
            if rule.instance_id != 0 && rule.instance_id != instance_id {
                continue;
            }
            if !rule_matches_args(rule, arg_ptrs, arg_count) {
                continue;
            }
            rule.matched_calls += 1;
            rule.matched_seqs.push(seq);

            let has_action = !matches!(rule.action, MockAction::None);
            if has_action {
                let is_inst = rule.instance_id != 0;
                match chosen_action_loc {
                    None => chosen_action_loc = Some((s_idx, r_idx, is_inst)),
                    Some((_, _, prev_inst)) if is_inst && !prev_inst => {
                        chosen_action_loc = Some((s_idx, r_idx, is_inst));
                    }
                    _ => {}
                }
            }
        }
    }

    let Some((s_idx, r_idx, _)) = chosen_action_loc else {
        return 0;
    };

    let rule = &mut reg.scopes[s_idx].rules[r_idx];
    match &mut rule.action {
        MockAction::None | MockAction::CallOriginal => 0,
        MockAction::ReturnValue(val) => {
            val.copy_or_clone_into(out_ret_ptr);
            1
        }
        MockAction::ReturnSequence { values, next_idx } => {
            if values.is_empty() {
                return 0;
            }
            let idx = (*next_idx).min(values.len() - 1);
            *next_idx = next_idx.saturating_add(1);
            values[idx].copy_or_clone_into(out_ret_ptr);
            1
        }
        MockAction::CallFn {
            fn_ptr, env_ptr, ..
        } => {
            if !out_call_fn.is_null() {
                *out_call_fn = *fn_ptr;
            }
            if !out_call_env.is_null() {
                *out_call_env = *env_ptr as *mut c_void;
            }
            2
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_mock_call_count(target_id: u64, instance_id: u64) -> i64 {
    let reg = mock_registry().lock().unwrap_or_else(|e| e.into_inner());
    let mut total = 0i64;
    for scope in reg.scopes.iter().rev() {
        for c in &scope.calls {
            if c.target_id == target_id && (instance_id == 0 || c.instance_id == instance_id) {
                total += 1;
            }
        }
    }
    total
}

#[no_mangle]
pub unsafe extern "C" fn dm_mock_unexpected_call(
    target_name: *const DmStr,
    formatted_args: *const DmStr,
) {
    let name = dm_str_ptr_to_string(target_name);
    let args = dm_str_ptr_to_string(formatted_args);
    let msg = format!(
        "Mock `{name}` called with ({args}) but no stubbed return value was configured"
    );
    record_spec_failure(&msg);
}

// ============================================================================
// Ambient RSpec Runner (supports top-level `describe` / `context` / `it`)
// ============================================================================

type HookFn = unsafe extern "C" fn();

struct SpecHook {
    depth: usize,
    fn_ptr: HookFn,
    ran: bool,
}

struct AmbientSpecState {
    group_names: Vec<String>,
    group_ran_any: Vec<bool>,
    before_all: Vec<SpecHook>,
    after_all: Vec<SpecHook>,
    before_each: Vec<SpecHook>,
    after_each: Vec<SpecHook>,
    in_example: bool,
    current_example_name: String,
    current_example_full_name: String,
    current_example_scope_id: u64,
    current_failures: Vec<String>,
    failures: Vec<(String, Vec<String>)>,
    passed: usize,
    failed: usize,
    pending: usize,
    filtered: usize,
    start: Option<Instant>,
    top_level_group_depth: usize,
}

impl AmbientSpecState {
    fn new() -> Self {
        Self {
            group_names: Vec::new(),
            group_ran_any: Vec::new(),
            before_all: Vec::new(),
            after_all: Vec::new(),
            before_each: Vec::new(),
            after_each: Vec::new(),
            in_example: false,
            current_example_name: String::new(),
            current_example_full_name: String::new(),
            current_example_scope_id: 0,
            current_failures: Vec::new(),
            failures: Vec::new(),
            passed: 0,
            failed: 0,
            pending: 0,
            filtered: 0,
            start: None,
            top_level_group_depth: 0,
        }
    }

    fn full_name(&self, example: &str) -> String {
        if self.group_names.is_empty() {
            example.to_string()
        } else {
            format!("{} > {}", self.group_names.join(" > "), example)
        }
    }
}

static SPEC_STATE: OnceLock<Mutex<AmbientSpecState>> = OnceLock::new();

fn spec_state() -> &'static Mutex<AmbientSpecState> {
    SPEC_STATE.get_or_init(|| Mutex::new(AmbientSpecState::new()))
}

fn use_color() -> bool {
    std::env::var_os("NO_COLOR").is_none()
}

fn ansi(code: &str, text: &str) -> String {
    if use_color() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

fn matches_env_filter(full_name: &str) -> bool {
    if let Ok(exact) = std::env::var("DM_TEST_EXACT_FILTERS") {
        if !exact.is_empty()
            && !exact
                .lines()
                .any(|target| !target.is_empty() && target == full_name)
        {
            return false;
        }
    }
    match std::env::var("DM_TEST_FILTER") {
        Ok(flt) if !flt.is_empty() => full_name.contains(&flt),
        _ => true,
    }
}

fn record_spec_failure(msg: &str) {
    // Also bridge to legacy `SpecSuite` env-var channel when active
    if std::env::var_os("__DM_SPEC_ACTIVE").is_some() {
        let prev = std::env::var("__DM_SPEC_FAILS").unwrap_or_default();
        let next = if prev.is_empty() {
            msg.to_string()
        } else {
            format!("{prev}\n{msg}")
        };
        std::env::set_var("__DM_SPEC_FAILS", next);
        return;
    }

    let mut st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
    if st.in_example {
        st.current_failures.push(msg.to_string());
    } else {
        drop(st);
        eprintln!("FAIL expectation: {msg}");
        std::process::exit(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_spec_fail(msg: *const DmStr) {
    let s = dm_str_ptr_to_string(msg);
    record_spec_failure(&s);
}

#[no_mangle]
pub extern "C" fn dm_spec_is_active() -> i32 {
    if std::env::var_os("__DM_SPEC_ACTIVE").is_some() {
        return 1;
    }
    let st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
    if st.in_example { 1 } else { 0 }
}

#[no_mangle]
pub unsafe extern "C" fn dm_spec_enter_group(name: *const DmStr) {
    let gname = dm_str_ptr_to_string(name);
    let mut st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
    if st.start.is_none() {
        st.start = Some(Instant::now());
    }
    let depth = st.group_names.len();
    let indent = "  ".repeat(depth);
    println!("{indent}{}", ansi("1", &gname));
    st.group_names.push(gname);
    st.group_ran_any.push(false);
    st.top_level_group_depth += 1;
}

#[no_mangle]
pub extern "C" fn dm_spec_exit_group(auto_finish: i32) {
    let (after_hooks, should_finish) = {
        let mut st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
        let depth = st.group_names.len();
        let ran_here = depth > 0 && st.group_ran_any.get(depth - 1).copied().unwrap_or(false);
        let mut hooks = Vec::new();
        if ran_here {
            for h in st.after_all.iter().rev() {
                if h.depth == depth {
                    hooks.push(h.fn_ptr);
                }
            }
        }
        st.before_all.retain(|h| h.depth < depth);
        st.after_all.retain(|h| h.depth < depth);
        st.before_each.retain(|h| h.depth < depth);
        st.after_each.retain(|h| h.depth < depth);
        st.group_names.pop();
        st.group_ran_any.pop();
        st.top_level_group_depth = st.top_level_group_depth.saturating_sub(1);
        (hooks, auto_finish != 0 && st.top_level_group_depth == 0)
    };

    for h in after_hooks {
        unsafe {
            h();
        }
    }

    if should_finish {
        let ok = dm_spec_summary();
        dm_spec_reset();
        if ok == 0 {
            std::process::exit(1);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_spec_register_hook(kind: i32, fn_ptr: *const c_void) {
    if fn_ptr.is_null() {
        return;
    }
    let f: HookFn = core::mem::transmute(fn_ptr);
    let mut st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
    let depth = st.group_names.len();
    let hook = SpecHook {
        depth,
        fn_ptr: f,
        ran: false,
    };
    match kind {
        0 => st.before_all.push(hook),
        1 => st.after_all.push(hook),
        2 => st.before_each.push(hook),
        3 => st.after_each.push(hook),
        _ => {}
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_spec_begin_example(name: *const DmStr) -> i32 {
    let ex_name = dm_str_ptr_to_string(name);
    let (before_all_to_run, before_each_to_run) = {
        let mut st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
        if st.start.is_none() {
            st.start = Some(Instant::now());
        }
        let full = st.full_name(&ex_name);
        if !matches_env_filter(&full) {
            st.filtered += 1;
            return 0;
        }
        let mut ba = Vec::new();
        for h in &mut st.before_all {
            if !h.ran {
                h.ran = true;
                ba.push(h.fn_ptr);
            }
        }
        st.group_ran_any.fill(true);
        let be: Vec<HookFn> = st.before_each.iter().map(|h| h.fn_ptr).collect();
        let scope_id = dm_mock_scope_enter();
        st.in_example = true;
        st.current_example_name = ex_name;
        st.current_example_full_name = full;
        st.current_example_scope_id = scope_id;
        st.current_failures.clear();
        (ba, be)
    };

    for h in before_all_to_run {
        h();
    }
    for h in before_each_to_run {
        h();
    }
    1
}

#[no_mangle]
pub extern "C" fn dm_spec_end_example() {
    let (after_each_to_run, scope_id) = {
        let st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
        let ae: Vec<HookFn> = st.after_each.iter().rev().map(|h| h.fn_ptr).collect();
        (ae, st.current_example_scope_id)
    };

    for h in after_each_to_run {
        unsafe {
            h();
        }
    }

    // Verify and clean up all mocks/stubs/expectations registered in this example!
    let _ = dm_mock_scope_exit(scope_id);

    let mut st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
    st.in_example = false;
    let indent = "  ".repeat(st.group_names.len());
    let name = st.current_example_name.clone();
    let full = st.current_example_full_name.clone();
    let fails = core::mem::take(&mut st.current_failures);
    if fails.is_empty() {
        st.passed += 1;
        println!("{indent}{} {name}", ansi("32", "✓"));
    } else {
        st.failed += 1;
        println!("{indent}{}", ansi("31", &format!("✗ {name}")));
        for f in &fails {
            for line in f.lines() {
                println!("{indent}  -> {line}");
            }
        }
        st.failures.push((full, fails));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_spec_pending(name: *const DmStr) {
    let ex_name = dm_str_ptr_to_string(name);
    let mut st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
    let full = st.full_name(&ex_name);
    if !matches_env_filter(&full) {
        st.filtered += 1;
        return;
    }
    st.pending += 1;
    let indent = "  ".repeat(st.group_names.len());
    println!("{indent}{}", ansi("33", &format!("○ {ex_name} (PENDING)")));
}

#[no_mangle]
pub extern "C" fn dm_spec_summary() -> i32 {
    let st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
    let elapsed_ms = st
        .start
        .map(|t| t.elapsed().as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    if !st.failures.is_empty() {
        println!();
        println!("Failures:");
        for (i, (full, details)) in st.failures.iter().enumerate() {
            println!("  {}) {full}", i + 1);
            for d in details {
                for line in d.lines() {
                    println!("     {line}");
                }
            }
        }
    }
    println!();
    let total = st.passed + st.failed + st.pending;
    let filt_note = if st.filtered > 0 {
        format!(", {} filtered", st.filtered)
    } else {
        String::new()
    };
    let line = format!(
        "{total} examples, {} passed, {} failed, {} pending{filt_note} ({elapsed_ms:.2} ms)",
        st.passed, st.failed, st.pending
    );
    if st.failed == 0 {
        println!("{}", ansi("32", &line));
        1
    } else {
        println!("{}", ansi("31", &line));
        0
    }
}

#[no_mangle]
pub extern "C" fn dm_spec_reset() {
    let mut st = spec_state().lock().unwrap_or_else(|e| e.into_inner());
    *st = AmbientSpecState::new();
}

#[cfg(test)]
mod tests {
    use super::*;

    static MOCK_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn mk_str(s: &str) -> DmStr {
        DmStr {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    #[test]
    fn factory_sequences_increment_and_reset() {
        let _g = MOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        dm_factory_reset_sequences();
        assert_eq!(dm_factory_next_seq(42), 1);
        assert_eq!(dm_factory_next_seq(42), 2);
        assert_eq!(dm_factory_next_seq(99), 1);
        dm_factory_reset_sequences();
        assert_eq!(dm_factory_next_seq(42), 1);
    }

    #[test]
    fn mock_scopes_stub_sequence_and_cleanup() {
        let _g = MOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let scope = dm_mock_scope_enter();
        assert_eq!(dm_mock_is_active(), 0);

        unsafe {
            let name = mk_str("Clock.monotonic_ns");
            let empty = mk_str("");
            let rule = dm_mock_rule_new(1001, &name, 0, 0);
            assert_eq!(dm_mock_is_active(), 1);
            for v in [1000u64, 2000u64, 5000u64] {
                dm_mock_rule_push_return_seq_val(
                    rule,
                    &v as *const u64 as *const u8,
                    8,
                    None,
                    None,
                );
            }

            let mut out: u64 = 0;
            let mut fn_out: *const c_void = ptr::null();
            let mut env_out: *mut c_void = ptr::null_mut();
            for expected in [1000u64, 2000u64, 5000u64, 5000u64] {
                let act = dm_mock_dispatch(
                    1001,
                    0,
                    ptr::null(),
                    0,
                    &empty,
                    &mut out as *mut u64 as *mut u8,
                    &mut fn_out,
                    &mut env_out,
                );
                assert_eq!(act, 1);
                assert_eq!(out, expected);
            }
        }

        assert_eq!(dm_mock_scope_exit(scope), 1);
        assert_eq!(dm_mock_is_active(), 0);
    }

    #[test]
    fn mock_expectations_and_order_verification() {
        let _g = MOCK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let scope = dm_mock_scope_enter();
        dm_mock_set_in_order(1);
        unsafe {
            let na = mk_str("step_a");
            let nb = mk_str("step_b");
            let empty = mk_str("");
            let r1 = dm_mock_rule_new(2001, &na, 0, 1);
            dm_mock_rule_set_exact(r1, 1);
            let r2 = dm_mock_rule_new(2002, &nb, 0, 1);
            dm_mock_rule_set_exact(r2, 1);

            let _ = dm_mock_dispatch(2001, 0, ptr::null(), 0, &empty, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            let _ = dm_mock_dispatch(2002, 0, ptr::null(), 0, &empty, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        }
        assert_eq!(dm_mock_scope_exit(scope), 1);

        // Out-of-order should fail!
        let scope2 = dm_mock_scope_enter();
        dm_mock_set_in_order(1);
        {
            let mut st = spec_state().lock().unwrap();
            st.in_example = true;
            st.current_failures.clear();
        }
        unsafe {
            let na = mk_str("step_a");
            let nb = mk_str("step_b");
            let empty = mk_str("");
            let r1 = dm_mock_rule_new(2001, &na, 0, 1);
            dm_mock_rule_set_exact(r1, 1);
            let r2 = dm_mock_rule_new(2002, &nb, 0, 1);
            dm_mock_rule_set_exact(r2, 1);

            let _ = dm_mock_dispatch(2002, 0, ptr::null(), 0, &empty, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            let _ = dm_mock_dispatch(2001, 0, ptr::null(), 0, &empty, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        }
        assert_eq!(dm_mock_scope_exit(scope2), 0);
        let fails = {
            let mut st = spec_state().lock().unwrap();
            st.in_example = false;
            core::mem::take(&mut st.current_failures)
        };
        assert!(fails.iter().any(|m| m.contains("order expectation failed")));
    }
}
