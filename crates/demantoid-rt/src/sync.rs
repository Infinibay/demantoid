//! Multiplatform concurrency primitives using Rust `std::sync` & `std::thread`:
//! - `DmAtomicI64` + memory fences
//! - `DmMutex`, `DmRwLock`, `DmCond` (with monotonic `Instant` timeout!)
//! - Bounded & unbounded MPMC channels (`DmChanI64`, `DmChanStr`)
//! - Structured concurrency (`DmTask`)
//! - Persistent parallel work-stealing thread pool (`DmParPool`)
//! - Thread helpers (`dm_thread_yield`, `dm_thread_current_id`)

use core::cell::Cell;
use core::ffi::{c_char, c_void};
use core::sync::atomic::{fence, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::string::{
    dm_string_drop, dm_string_from_bytes, dm_string_from_static, DmStr, DmString,
};

// ==================== Atomics ====================

struct DmAtomicI64 {
    val: AtomicI64,
}

#[inline]
fn dm_order_load(order: i32) -> Ordering {
    match order {
        0 => Ordering::Relaxed,
        1..=3 => Ordering::Acquire,
        _ => Ordering::SeqCst,
    }
}

#[inline]
fn dm_order_store(order: i32) -> Ordering {
    match order {
        0 => Ordering::Relaxed,
        1..=3 => Ordering::Release,
        _ => Ordering::SeqCst,
    }
}

#[inline]
fn dm_order_rmw(order: i32) -> Ordering {
    match order {
        0 => Ordering::Relaxed,
        1 => Ordering::Acquire,
        2 => Ordering::Release,
        3 => Ordering::AcqRel,
        _ => Ordering::SeqCst,
    }
}

#[inline]
fn dm_order_cas_fail(succ: Ordering) -> Ordering {
    match succ {
        Ordering::Release => Ordering::Relaxed,
        Ordering::AcqRel => Ordering::Acquire,
        other => other,
    }
}

#[no_mangle]
pub extern "C" fn dm_atomic_i64_new(init: i64) -> *mut c_void {
    Box::into_raw(Box::new(DmAtomicI64 {
        val: AtomicI64::new(init),
    })) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_free(p: *mut c_void) {
    if !p.is_null() {
        drop(Box::from_raw(p as *mut DmAtomicI64));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_load(p: *mut c_void, order: i32) -> i64 {
    if p.is_null() {
        return 0;
    }
    (*(p as *const DmAtomicI64)).val.load(dm_order_load(order))
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_store(p: *mut c_void, val: i64, order: i32) {
    if p.is_null() {
        return;
    }
    (*(p as *const DmAtomicI64))
        .val
        .store(val, dm_order_store(order));
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_swap(p: *mut c_void, val: i64, order: i32) -> i64 {
    if p.is_null() {
        return 0;
    }
    (*(p as *const DmAtomicI64))
        .val
        .swap(val, dm_order_rmw(order))
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_cas(
    p: *mut c_void,
    expected: i64,
    desired: i64,
    order: i32,
) -> bool {
    if p.is_null() {
        return false;
    }
    let succ = dm_order_rmw(order);
    let fail = dm_order_cas_fail(succ);
    (*(p as *const DmAtomicI64))
        .val
        .compare_exchange(expected, desired, succ, fail)
        .is_ok()
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_fetch_add(p: *mut c_void, v: i64, order: i32) -> i64 {
    if p.is_null() {
        return 0;
    }
    (*(p as *const DmAtomicI64))
        .val
        .fetch_add(v, dm_order_rmw(order))
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_fetch_sub(p: *mut c_void, v: i64, order: i32) -> i64 {
    if p.is_null() {
        return 0;
    }
    (*(p as *const DmAtomicI64))
        .val
        .fetch_sub(v, dm_order_rmw(order))
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_fetch_and(p: *mut c_void, v: i64, order: i32) -> i64 {
    if p.is_null() {
        return 0;
    }
    (*(p as *const DmAtomicI64))
        .val
        .fetch_and(v, dm_order_rmw(order))
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_fetch_or(p: *mut c_void, v: i64, order: i32) -> i64 {
    if p.is_null() {
        return 0;
    }
    (*(p as *const DmAtomicI64))
        .val
        .fetch_or(v, dm_order_rmw(order))
}

#[no_mangle]
pub unsafe extern "C" fn dm_atomic_i64_fetch_xor(p: *mut c_void, v: i64, order: i32) -> i64 {
    if p.is_null() {
        return 0;
    }
    (*(p as *const DmAtomicI64))
        .val
        .fetch_xor(v, dm_order_rmw(order))
}

#[no_mangle]
pub extern "C" fn dm_atomic_fence(order: i32) {
    let ord = match dm_order_rmw(order) {
        Ordering::Relaxed => Ordering::SeqCst,
        other => other,
    };
    fence(ord);
}

// ==================== Mutex, RwLock & Condvar (Real Multiplatform) ====================

struct DmMutex {
    state: Mutex<bool>,
    cv: Condvar,
}

impl DmMutex {
    fn lock(&self) {
        let mut locked = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while *locked {
            locked = self.cv.wait(locked).unwrap_or_else(|e| e.into_inner());
        }
        *locked = true;
    }

    fn try_lock(&self) -> bool {
        let mut locked = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if *locked {
            false
        } else {
            *locked = true;
            true
        }
    }

    fn unlock(&self) {
        let mut locked = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *locked = false;
        self.cv.notify_one();
    }
}

#[no_mangle]
pub extern "C" fn dm_sync_mutex_new() -> *mut c_void {
    Box::into_raw(Box::new(DmMutex {
        state: Mutex::new(false),
        cv: Condvar::new(),
    })) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_mutex_free(p: *mut c_void) {
    if !p.is_null() {
        drop(Box::from_raw(p as *mut DmMutex));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_mutex_lock(p: *mut c_void) {
    if !p.is_null() {
        (*(p as *const DmMutex)).lock();
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_mutex_try_lock(p: *mut c_void) -> bool {
    if p.is_null() {
        return false;
    }
    (*(p as *const DmMutex)).try_lock()
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_mutex_unlock(p: *mut c_void) {
    if !p.is_null() {
        (*(p as *const DmMutex)).unlock();
    }
}

struct RwState {
    readers: usize,
    writer: bool,
    waiting_writers: usize,
}

struct DmRwLock {
    state: Mutex<RwState>,
    cv: Condvar,
}

#[no_mangle]
pub extern "C" fn dm_sync_rwlock_new() -> *mut c_void {
    Box::into_raw(Box::new(DmRwLock {
        state: Mutex::new(RwState {
            readers: 0,
            writer: false,
            waiting_writers: 0,
        }),
        cv: Condvar::new(),
    })) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_rwlock_free(p: *mut c_void) {
    if !p.is_null() {
        drop(Box::from_raw(p as *mut DmRwLock));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_rwlock_read_lock(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    let rw = &*(p as *const DmRwLock);
    let mut st = rw.state.lock().unwrap_or_else(|e| e.into_inner());
    while st.writer || st.waiting_writers > 0 {
        st = rw.cv.wait(st).unwrap_or_else(|e| e.into_inner());
    }
    st.readers += 1;
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_rwlock_try_read_lock(p: *mut c_void) -> bool {
    if p.is_null() {
        return false;
    }
    let rw = &*(p as *const DmRwLock);
    let mut st = rw.state.lock().unwrap_or_else(|e| e.into_inner());
    if st.writer || st.waiting_writers > 0 {
        false
    } else {
        st.readers += 1;
        true
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_rwlock_write_lock(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    let rw = &*(p as *const DmRwLock);
    let mut st = rw.state.lock().unwrap_or_else(|e| e.into_inner());
    st.waiting_writers += 1;
    while st.writer || st.readers > 0 {
        st = rw.cv.wait(st).unwrap_or_else(|e| e.into_inner());
    }
    st.waiting_writers -= 1;
    st.writer = true;
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_rwlock_try_write_lock(p: *mut c_void) -> bool {
    if p.is_null() {
        return false;
    }
    let rw = &*(p as *const DmRwLock);
    let mut st = rw.state.lock().unwrap_or_else(|e| e.into_inner());
    if st.writer || st.readers > 0 {
        false
    } else {
        st.writer = true;
        true
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_rwlock_unlock(p: *mut c_void) {
    if p.is_null() {
        return;
    }
    let rw = &*(p as *const DmRwLock);
    let mut st = rw.state.lock().unwrap_or_else(|e| e.into_inner());
    if st.writer {
        st.writer = false;
        rw.cv.notify_all();
    } else if st.readers > 0 {
        st.readers -= 1;
        if st.readers == 0 {
            rw.cv.notify_all();
        }
    }
}

struct CondState {
    waiters: usize,
    pending_ones: usize,
    one_epoch: u64,
    broadcast_gen: u64,
}

struct DmCond {
    mu: Mutex<CondState>,
    cv: Condvar,
}

#[no_mangle]
pub extern "C" fn dm_sync_cond_new() -> *mut c_void {
    Box::into_raw(Box::new(DmCond {
        mu: Mutex::new(CondState {
            waiters: 0,
            pending_ones: 0,
            one_epoch: 0,
            broadcast_gen: 0,
        }),
        cv: Condvar::new(),
    })) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_cond_free(p: *mut c_void) {
    if !p.is_null() {
        drop(Box::from_raw(p as *mut DmCond));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_cond_wait(cv: *mut c_void, mu: *mut c_void) {
    if cv.is_null() || mu.is_null() {
        return;
    }
    let cond = &*(cv as *const DmCond);
    let mutex = &*(mu as *const DmMutex);

    {
        let mut st = cond.mu.lock().unwrap_or_else(|e| e.into_inner());
        let start_bcast = st.broadcast_gen;
        let start_one = st.one_epoch;
        st.waiters += 1;
        // Release logical mutex while holding cond.mu (eliminates lost-wakeup race).
        mutex.unlock();

        loop {
            if st.broadcast_gen != start_bcast {
                st.waiters -= 1;
                break;
            }
            if st.one_epoch != start_one && st.pending_ones > 0 {
                st.pending_ones -= 1;
                st.waiters -= 1;
                break;
            }
            st = cond.cv.wait(st).unwrap_or_else(|e| e.into_inner());
        }
    }

    // Re-acquire logical mutex after releasing cond.mu.
    mutex.lock();
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_cond_wait_timeout_ms(
    cv: *mut c_void,
    mu: *mut c_void,
    timeout_ms: i64,
) -> bool {
    if cv.is_null() || mu.is_null() {
        return false;
    }
    let cond = &*(cv as *const DmCond);
    let mutex = &*(mu as *const DmMutex);

    let clamped_ms = timeout_ms.clamp(0, 3_153_600_000_000) as u64;
    let deadline = Instant::now() + Duration::from_millis(clamped_ms);

    let notified = {
        let mut st = cond.mu.lock().unwrap_or_else(|e| e.into_inner());
        let start_bcast = st.broadcast_gen;
        let start_one = st.one_epoch;
        st.waiters += 1;
        mutex.unlock();

        loop {
            if st.broadcast_gen != start_bcast {
                st.waiters -= 1;
                break true;
            }
            if st.one_epoch != start_one && st.pending_ones > 0 {
                st.pending_ones -= 1;
                st.waiters -= 1;
                break true;
            }
            let now = Instant::now();
            if now >= deadline {
                st.waiters -= 1;
                if st.pending_ones > st.waiters {
                    st.pending_ones = st.waiters;
                }
                break false;
            }
            let rem = deadline - now;
            let (new_st, res) = cond
                .cv
                .wait_timeout(st, rem)
                .unwrap_or_else(|e| e.into_inner());
            st = new_st;
            if res.timed_out() {
                if st.broadcast_gen != start_bcast {
                    st.waiters -= 1;
                    break true;
                }
                if st.one_epoch != start_one && st.pending_ones > 0 {
                    st.pending_ones -= 1;
                    st.waiters -= 1;
                    break true;
                }
                st.waiters -= 1;
                if st.pending_ones > st.waiters {
                    st.pending_ones = st.waiters;
                }
                break false;
            }
        }
    };

    mutex.lock();
    notified
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_cond_notify_one(cv: *mut c_void) {
    if cv.is_null() {
        return;
    }
    let cond = &*(cv as *const DmCond);
    let mut st = cond.mu.lock().unwrap_or_else(|e| e.into_inner());
    if st.waiters > st.pending_ones {
        st.pending_ones += 1;
        st.one_epoch = st.one_epoch.wrapping_add(1);
        cond.cv.notify_one();
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sync_cond_notify_all(cv: *mut c_void) {
    if cv.is_null() {
        return;
    }
    let cond = &*(cv as *const DmCond);
    let mut st = cond.mu.lock().unwrap_or_else(|e| e.into_inner());
    st.pending_ones = 0;
    if st.waiters > 0 {
        st.broadcast_gen = st.broadcast_gen.wrapping_add(1);
        cond.cv.notify_all();
    }
}

// ==================== MPMC Channels (Int64 & String) ====================

struct ChanInner<T> {
    buf: VecDeque<T>,
    bound: usize, // 0 = unbounded
    closed: bool,
}

struct DmChan<T> {
    mu: Mutex<ChanInner<T>>,
    not_empty: Condvar,
    not_full: Condvar,
}

impl<T> DmChan<T> {
    fn new(cap: i64) -> Self {
        let bound = if cap > 0 {
            usize::try_from(cap).unwrap_or(usize::MAX)
        } else {
            0
        };
        let initial = if bound > 0 { bound.min(1024) } else { 16 };
        Self {
            mu: Mutex::new(ChanInner {
                buf: VecDeque::with_capacity(initial),
                bound,
                closed: false,
            }),
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
        }
    }

    fn send(&self, val: T) -> Result<(), T> {
        let mut st = self.mu.lock().unwrap_or_else(|e| e.into_inner());
        while !st.closed && st.bound > 0 && st.buf.len() >= st.bound {
            st = self.not_full.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        if st.closed {
            return Err(val);
        }
        st.buf.push_back(val);
        self.not_empty.notify_one();
        Ok(())
    }

    fn try_send(&self, val: T) -> Result<(), (i32, T)> {
        let mut st = self.mu.lock().unwrap_or_else(|e| e.into_inner());
        if st.closed {
            return Err((-1, val));
        }
        if st.bound > 0 && st.buf.len() >= st.bound {
            return Err((1, val));
        }
        st.buf.push_back(val);
        self.not_empty.notify_one();
        Ok(())
    }

    fn recv(&self) -> Option<T> {
        let mut st = self.mu.lock().unwrap_or_else(|e| e.into_inner());
        while st.buf.is_empty() && !st.closed {
            st = self.not_empty.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        let item = st.buf.pop_front()?;
        if st.bound > 0 {
            self.not_full.notify_one();
        }
        Some(item)
    }

    fn try_recv(&self) -> Result<T, i32> {
        let mut st = self.mu.lock().unwrap_or_else(|e| e.into_inner());
        match st.buf.pop_front() {
            Some(item) => {
                if st.bound > 0 {
                    self.not_full.notify_one();
                }
                Ok(item)
            }
            None => Err(if st.closed { -1 } else { 1 }),
        }
    }

    fn close(&self) {
        let mut st = self.mu.lock().unwrap_or_else(|e| e.into_inner());
        st.closed = true;
        self.not_empty.notify_all();
        self.not_full.notify_all();
    }

    fn len(&self) -> i64 {
        let st = self.mu.lock().unwrap_or_else(|e| e.into_inner());
        st.buf.len() as i64
    }

    fn is_closed(&self) -> bool {
        let st = self.mu.lock().unwrap_or_else(|e| e.into_inner());
        st.closed
    }
}

#[no_mangle]
pub extern "C" fn dm_chan_i64_new(cap: i64) -> *mut c_void {
    Box::into_raw(Box::new(DmChan::<i64>::new(cap))) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_i64_free(ch: *mut c_void) {
    if !ch.is_null() {
        drop(Box::from_raw(ch as *mut DmChan<i64>));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_i64_send(ch: *mut c_void, val: i64) -> i32 {
    if ch.is_null() {
        return -1;
    }
    match (*(ch as *const DmChan<i64>)).send(val) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_i64_try_send(ch: *mut c_void, val: i64) -> i32 {
    if ch.is_null() {
        return -1;
    }
    match (*(ch as *const DmChan<i64>)).try_send(val) {
        Ok(()) => 0,
        Err((rc, _)) => rc,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_i64_recv(ch: *mut c_void, out_val: *mut i64) -> i32 {
    if ch.is_null() {
        return -1;
    }
    match (*(ch as *const DmChan<i64>)).recv() {
        Some(v) => {
            if !out_val.is_null() {
                *out_val = v;
            }
            0
        }
        None => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_i64_try_recv(ch: *mut c_void, out_val: *mut i64) -> i32 {
    if ch.is_null() {
        return -1;
    }
    match (*(ch as *const DmChan<i64>)).try_recv() {
        Ok(v) => {
            if !out_val.is_null() {
                *out_val = v;
            }
            0
        }
        Err(rc) => rc,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_i64_close(ch: *mut c_void) {
    if !ch.is_null() {
        (*(ch as *const DmChan<i64>)).close();
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_i64_len(ch: *mut c_void) -> i64 {
    if ch.is_null() {
        return 0;
    }
    (*(ch as *const DmChan<i64>)).len()
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_i64_is_closed(ch: *mut c_void) -> bool {
    if ch.is_null() {
        return true;
    }
    (*(ch as *const DmChan<i64>)).is_closed()
}

// String Channel (stores owned DmString; safely drops remaining strings on free)

struct OwnedDmString(DmString);
unsafe impl Send for OwnedDmString {}

impl Drop for OwnedDmString {
    fn drop(&mut self) {
        unsafe {
            dm_string_drop(&mut self.0);
        }
    }
}

impl OwnedDmString {
    fn into_inner(mut self) -> DmString {
        let s = self.0;
        self.0 = DmString::empty();
        s
    }
}

#[no_mangle]
pub extern "C" fn dm_chan_str_new(cap: i64) -> *mut c_void {
    Box::into_raw(Box::new(DmChan::<OwnedDmString>::new(cap))) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_str_free(ch: *mut c_void) {
    if !ch.is_null() {
        drop(Box::from_raw(ch as *mut DmChan<OwnedDmString>));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_str_send(ch: *mut c_void, s: *const DmStr) -> i32 {
    if ch.is_null() {
        return -1;
    }
    let owned = if !s.is_null() && (*s).len > 0 {
        dm_string_from_bytes((*s).ptr as *const c_char, (*s).len)
    } else {
        dm_string_from_static(c"".as_ptr(), 0)
    };
    match (*(ch as *const DmChan<OwnedDmString>)).send(OwnedDmString(owned)) {
        Ok(()) => 0,
        Err(_returned) => -1, // _returned drops cleanly
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_str_try_send(ch: *mut c_void, s: *const DmStr) -> i32 {
    if ch.is_null() {
        return -1;
    }
    let owned = if !s.is_null() && (*s).len > 0 {
        dm_string_from_bytes((*s).ptr as *const c_char, (*s).len)
    } else {
        dm_string_from_static(c"".as_ptr(), 0)
    };
    match (*(ch as *const DmChan<OwnedDmString>)).try_send(OwnedDmString(owned)) {
        Ok(()) => 0,
        Err((rc, _returned)) => rc,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_str_recv(ch: *mut c_void, out_s: *mut DmString) -> i32 {
    if ch.is_null() {
        if !out_s.is_null() {
            *out_s = dm_string_from_static(c"".as_ptr(), 0);
        }
        return -1;
    }
    match (*(ch as *const DmChan<OwnedDmString>)).recv() {
        Some(v) => {
            if !out_s.is_null() {
                *out_s = v.into_inner();
            }
            0
        }
        None => {
            if !out_s.is_null() {
                *out_s = dm_string_from_static(c"".as_ptr(), 0);
            }
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_str_try_recv(ch: *mut c_void, out_s: *mut DmString) -> i32 {
    if ch.is_null() {
        if !out_s.is_null() {
            *out_s = dm_string_from_static(c"".as_ptr(), 0);
        }
        return -1;
    }
    match (*(ch as *const DmChan<OwnedDmString>)).try_recv() {
        Ok(v) => {
            if !out_s.is_null() {
                *out_s = v.into_inner();
            }
            0
        }
        Err(rc) => {
            if !out_s.is_null() {
                *out_s = dm_string_from_static(c"".as_ptr(), 0);
            }
            rc
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_str_close(ch: *mut c_void) {
    if !ch.is_null() {
        (*(ch as *const DmChan<OwnedDmString>)).close();
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_str_len(ch: *mut c_void) -> i64 {
    if ch.is_null() {
        return 0;
    }
    (*(ch as *const DmChan<OwnedDmString>)).len()
}

#[no_mangle]
pub unsafe extern "C" fn dm_chan_str_is_closed(ch: *mut c_void) -> bool {
    if ch.is_null() {
        return true;
    }
    (*(ch as *const DmChan<OwnedDmString>)).is_closed()
}

// ==================== Structured Concurrency (DmTask) ====================

pub struct DmTask {
    handle: Option<JoinHandle<()>>,
    fiber_id: Option<u64>,
}

struct SendTaskArgs {
    func: extern "C" fn(*mut c_void) -> *mut c_void,
    ctx: usize,
}

#[no_mangle]
pub extern "C" fn dm_task_spawn(
    func: Option<extern "C" fn(*mut c_void) -> *mut c_void>,
    ctx: *mut c_void,
) -> *mut DmTask {
    let handle = if let Some(f) = func {
        let args = SendTaskArgs {
            func: f,
            ctx: ctx as usize,
        };
        match thread::Builder::new().spawn(move || {
            let _ = (args.func)(args.ctx as *mut c_void);
        }) {
            Ok(h) => Some(h),
            Err(e) => {
                eprintln!("demantoid: thread spawn failed: {e}");
                std::process::abort();
            }
        }
    } else {
        None
    };
    Box::into_raw(Box::new(DmTask {
        handle,
        fiber_id: None,
    }))
}

#[no_mangle]
pub extern "C" fn dm_io_spawn(
    func: Option<extern "C" fn(*mut c_void) -> *mut c_void>,
    ctx: *mut c_void,
) -> *mut DmTask {
    let fiber_id = func.map(|f| crate::io_exec::spawn_fiber(f, ctx));
    Box::into_raw(Box::new(DmTask {
        handle: None,
        fiber_id,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn dm_task_join(t: *mut DmTask) {
    if t.is_null() {
        return;
    }
    let mut task = Box::from_raw(t);
    if let Some(fid) = task.fiber_id.take() {
        crate::io_exec::join_fiber(fid);
    }
    if let Some(h) = task.handle.take() {
        let _ = h.join();
    }
}

// ==================== Parallel Runtime (Persistent Thread Pool) ====================

const DM_MAX_WORKERS: usize = 64;

type DmParForFn = extern "C" fn(i64, i64, *mut c_void);
type DmParReduceI64Fn = extern "C" fn(i64, i64, *mut c_void) -> i64;
type DmParReduceF64Fn = extern "C" fn(i64, i64, *mut c_void) -> f64;

#[derive(Clone, Copy)]
enum ParJobFn {
    For(DmParForFn),
    ReduceI64(DmParReduceI64Fn),
    ReduceF64(DmParReduceF64Fn),
}

#[derive(Clone, Copy)]
struct ParJobSpec {
    start: i64,
    total_u: u64,
    chunk_size: u64,
    num_chunks: u32,
    ctx: usize,
    func: ParJobFn,
}

#[repr(C, align(64))]
struct AlignedResultSlot {
    bits: AtomicU64,
}

impl AlignedResultSlot {
    const fn new() -> Self {
        Self {
            bits: AtomicU64::new(0),
        }
    }
}

struct WakeState {
    generation: u64,
    active_bg: u32,
    job: Option<ParJobSpec>,
}

struct DmParPool {
    dispatch_mu: Mutex<()>,
    wake_mu: Mutex<WakeState>,
    wake_cv: Condvar,
    done_mu: Mutex<()>,
    done_cv: Condvar,
    num_workers: AtomicU32,
    remaining_workers: AtomicU32,
    next_chunk: AtomicU32,
    results: [AlignedResultSlot; DM_MAX_WORKERS],
}

static PAR_CONFIG_THREADS: OnceLock<u32> = OnceLock::new();
static PAR_POOL: OnceLock<&'static DmParPool> = OnceLock::new();

thread_local! {
    static IN_PAR_JOB: Cell<bool> = const { Cell::new(false) };
}

fn configured_par_threads() -> u32 {
    *PAR_CONFIG_THREADS.get_or_init(|| {
        let mut n: usize = 0;
        if let Ok(env) = std::env::var("DM_NUM_THREADS") {
            if let Ok(parsed) = env.trim().parse::<usize>() {
                if parsed >= 1 {
                    n = parsed;
                }
            }
        }
        if n == 0 {
            n = thread::available_parallelism()
                .map(|p| p.get())
                .unwrap_or(1);
        }
        n.clamp(1, DM_MAX_WORKERS) as u32
    })
}

fn par_execute_worker(pool: &DmParPool, job: ParJobSpec, worker_id: u32) {
    let ctx = job.ctx as *mut c_void;
    match job.func {
        ParJobFn::For(f) => loop {
            let c = pool.next_chunk.fetch_add(1, Ordering::Relaxed);
            if c >= job.num_chunks {
                break;
            }
            let lo_off = (c as u64).wrapping_mul(job.chunk_size);
            let hi_off = if job.chunk_size > job.total_u - lo_off {
                job.total_u
            } else {
                lo_off + job.chunk_size
            };
            let lo = (job.start as u64).wrapping_add(lo_off) as i64;
            let hi = (job.start as u64).wrapping_add(hi_off) as i64;
            f(lo, hi, ctx);
        },
        ParJobFn::ReduceI64(f) => {
            let base = job.total_u / (job.num_chunks as u64);
            let rem = job.total_u % (job.num_chunks as u64);
            let wid = worker_id as u64;
            let lo_off = wid * base + wid.min(rem);
            let len_i = base + if wid < rem { 1 } else { 0 };
            let lo = (job.start as u64).wrapping_add(lo_off) as i64;
            let hi = (job.start as u64).wrapping_add(lo_off + len_i) as i64;
            let val = f(lo, hi, ctx);
            pool.results[worker_id as usize]
                .bits
                .store(val as u64, Ordering::Relaxed);
        }
        ParJobFn::ReduceF64(f) => {
            let base = job.total_u / (job.num_chunks as u64);
            let rem = job.total_u % (job.num_chunks as u64);
            let wid = worker_id as u64;
            let lo_off = wid * base + wid.min(rem);
            let len_i = base + if wid < rem { 1 } else { 0 };
            let lo = (job.start as u64).wrapping_add(lo_off) as i64;
            let hi = (job.start as u64).wrapping_add(lo_off + len_i) as i64;
            let val = f(lo, hi, ctx);
            pool.results[worker_id as usize]
                .bits
                .store(val.to_bits(), Ordering::Relaxed);
        }
    }
}

fn get_par_pool() -> &'static DmParPool {
    PAR_POOL.get_or_init(|| {
        let target = configured_par_threads();
        let results: [AlignedResultSlot; DM_MAX_WORKERS] =
            core::array::from_fn(|_| AlignedResultSlot::new());
        let pool = Box::leak(Box::new(DmParPool {
            dispatch_mu: Mutex::new(()),
            wake_mu: Mutex::new(WakeState {
                generation: 0,
                active_bg: 0,
                job: None,
            }),
            wake_cv: Condvar::new(),
            done_mu: Mutex::new(()),
            done_cv: Condvar::new(),
            num_workers: AtomicU32::new(target),
            remaining_workers: AtomicU32::new(0),
            next_chunk: AtomicU32::new(0),
            results,
        }));

        let mut created = 1u32;
        for id in 1..target {
            let pool_ref: &'static DmParPool = pool;
            if thread::Builder::new()
                .name(format!("dm-par-{id}"))
                .spawn(move || {
                    let mut my_gen = 0u64;
                    loop {
                        let (active_bg, job_opt) = {
                            let mut st = pool_ref
                                .wake_mu
                                .lock()
                                .unwrap_or_else(|e| e.into_inner());
                            while st.generation == my_gen {
                                st = pool_ref
                                    .wake_cv
                                    .wait(st)
                                    .unwrap_or_else(|e| e.into_inner());
                            }
                            my_gen = st.generation;
                            (st.active_bg, st.job)
                        };
                        if id <= active_bg {
                            if let Some(job) = job_opt {
                                IN_PAR_JOB.with(|c| c.set(true));
                                par_execute_worker(pool_ref, job, id);
                                IN_PAR_JOB.with(|c| c.set(false));
                            }
                            if pool_ref
                                .remaining_workers
                                .fetch_sub(1, Ordering::AcqRel)
                                == 1
                            {
                                let _g = pool_ref
                                    .done_mu
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                pool_ref.done_cv.notify_one();
                            }
                        }
                    }
                })
                .is_ok()
            {
                created += 1;
            } else {
                break;
            }
        }
        pool.num_workers.store(created, Ordering::Release);
        pool
    })
}

fn par_dispatch_and_wait(pool: &DmParPool, job: ParJobSpec, active_bg: u32) {
    pool.remaining_workers.store(active_bg, Ordering::Relaxed);
    pool.next_chunk.store(0, Ordering::Relaxed);

    {
        let mut st = pool.wake_mu.lock().unwrap_or_else(|e| e.into_inner());
        st.job = Some(job);
        st.active_bg = active_bg;
        st.generation = st.generation.wrapping_add(1);
        pool.wake_cv.notify_all();
    }

    IN_PAR_JOB.with(|c| c.set(true));
    par_execute_worker(pool, job, 0);
    IN_PAR_JOB.with(|c| c.set(false));

    if pool.remaining_workers.load(Ordering::Acquire) != 0 {
        let mut g = pool.done_mu.lock().unwrap_or_else(|e| e.into_inner());
        while pool.remaining_workers.load(Ordering::Acquire) != 0 {
            g = pool.done_cv.wait(g).unwrap_or_else(|e| e.into_inner());
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_par_num_threads() -> i64 {
    configured_par_threads() as i64
}

#[no_mangle]
pub extern "C" fn dm_rt_par_num_threads() -> i64 {
    dm_par_num_threads()
}

#[no_mangle]
pub extern "C" fn dm_par_for(
    start: i64,
    end: i64,
    grain: i64,
    chunk_fn: Option<DmParForFn>,
    ctx: *mut c_void,
) {
    let Some(f) = chunk_fn else {
        return;
    };
    if end <= start {
        return;
    }
    let total_u = (end as u64).wrapping_sub(start as u64);
    let grain_u = if grain > 1 { grain as u64 } else { 1 };
    if total_u <= grain_u || IN_PAR_JOB.with(|c| c.get()) || configured_par_threads() <= 1 {
        f(start, end, ctx);
        return;
    }

    let pool = get_par_pool();
    let w = pool.num_workers.load(Ordering::Acquire);
    let Ok(_dispatch_guard) = pool.dispatch_mu.try_lock() else {
        f(start, end, ctx);
        return;
    };
    if w <= 1 {
        f(start, end, ctx);
        return;
    }

    let max_chunks_by_grain = (total_u - 1) / grain_u + 1;
    let cap_chunks = (w as u64) * 16;
    let (chunk_size, num_chunks) = if max_chunks_by_grain <= cap_chunks {
        (grain_u, max_chunks_by_grain as u32)
    } else {
        let cs = (total_u - 1) / cap_chunks + 1;
        let nc = ((total_u - 1) / cs + 1) as u32;
        (cs, nc)
    };
    let active_bg = num_chunks.min(w) - 1;

    let job = ParJobSpec {
        start,
        total_u,
        chunk_size,
        num_chunks,
        ctx: ctx as usize,
        func: ParJobFn::For(f),
    };
    par_dispatch_and_wait(pool, job, active_bg);
}

#[no_mangle]
pub extern "C" fn dm_par_reduce_i64(
    start: i64,
    end: i64,
    grain: i64,
    identity: i64,
    chunk_fn: Option<DmParReduceI64Fn>,
    combine: Option<extern "C" fn(i64, i64) -> i64>,
    ctx: *mut c_void,
) -> i64 {
    let Some(f) = chunk_fn else {
        return identity;
    };
    if end <= start {
        return identity;
    }
    let total_u = (end as u64).wrapping_sub(start as u64);
    let grain_u = if grain > 1 { grain as u64 } else { 1 };
    let Some(comb) = combine else {
        return f(start, end, ctx);
    };
    if total_u <= grain_u || IN_PAR_JOB.with(|c| c.get()) || configured_par_threads() <= 1 {
        return f(start, end, ctx);
    }

    let pool = get_par_pool();
    let w = pool.num_workers.load(Ordering::Acquire);
    let Ok(_dispatch_guard) = pool.dispatch_mu.try_lock() else {
        return f(start, end, ctx);
    };
    if w <= 1 {
        return f(start, end, ctx);
    }

    let max_chunks = (total_u - 1) / grain_u + 1;
    let num_chunks = max_chunks.min(w as u64) as u32;
    let active_bg = num_chunks - 1;

    let job = ParJobSpec {
        start,
        total_u,
        chunk_size: 0,
        num_chunks,
        ctx: ctx as usize,
        func: ParJobFn::ReduceI64(f),
    };
    par_dispatch_and_wait(pool, job, active_bg);

    let mut local_res = [0i64; DM_MAX_WORKERS];
    for (slot, res) in local_res.iter_mut().zip(pool.results.iter()).take(num_chunks as usize) {
        *slot = res.bits.load(Ordering::Relaxed) as i64;
    }
    drop(_dispatch_guard);

    let mut acc = local_res[0];
    for &val in local_res.iter().take(num_chunks as usize).skip(1) {
        acc = comb(acc, val);
    }
    acc
}

#[no_mangle]
pub extern "C" fn dm_par_reduce_f64(
    start: i64,
    end: i64,
    grain: i64,
    identity: f64,
    chunk_fn: Option<DmParReduceF64Fn>,
    combine: Option<extern "C" fn(f64, f64) -> f64>,
    ctx: *mut c_void,
) -> f64 {
    let Some(f) = chunk_fn else {
        return identity;
    };
    if end <= start {
        return identity;
    }
    let total_u = (end as u64).wrapping_sub(start as u64);
    let grain_u = if grain > 1 { grain as u64 } else { 1 };
    let Some(comb) = combine else {
        return f(start, end, ctx);
    };
    if total_u <= grain_u || IN_PAR_JOB.with(|c| c.get()) || configured_par_threads() <= 1 {
        return f(start, end, ctx);
    }

    let pool = get_par_pool();
    let w = pool.num_workers.load(Ordering::Acquire);
    let Ok(_dispatch_guard) = pool.dispatch_mu.try_lock() else {
        return f(start, end, ctx);
    };
    if w <= 1 {
        return f(start, end, ctx);
    }

    let max_chunks = (total_u - 1) / grain_u + 1;
    let num_chunks = max_chunks.min(w as u64) as u32;
    let active_bg = num_chunks - 1;

    let job = ParJobSpec {
        start,
        total_u,
        chunk_size: 0,
        num_chunks,
        ctx: ctx as usize,
        func: ParJobFn::ReduceF64(f),
    };
    par_dispatch_and_wait(pool, job, active_bg);

    let mut local_res = [0.0f64; DM_MAX_WORKERS];
    for (slot, res) in local_res.iter_mut().zip(pool.results.iter()).take(num_chunks as usize) {
        *slot = f64::from_bits(res.bits.load(Ordering::Relaxed));
    }
    drop(_dispatch_guard);

    let mut acc = local_res[0];
    for &val in local_res.iter().take(num_chunks as usize).skip(1) {
        acc = comb(acc, val);
    }
    acc
}

// ==================== Thread Helpers ====================

static NEXT_THREAD_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static CURRENT_THREAD_ID: u64 = NEXT_THREAD_ID.fetch_add(1, Ordering::Relaxed);
}

#[no_mangle]
pub extern "C" fn dm_thread_yield() {
    thread::yield_now();
}

#[no_mangle]
pub extern "C" fn dm_thread_current_id() -> u64 {
    CURRENT_THREAD_ID.with(|&id| id)
}
