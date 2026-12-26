//! Cooperative single-threaded fiber executor + `poll(2)` I/O reactor for `io_scope` / `async def`.
//!
//! All fibers spawned inside `io_scope` execute cooperatively on the **calling OS thread**
//! (zero `pthread_create`), multiplexing non-blocking socket/pipe I/O via POSIX `poll(2)` and
//! timer deadlines via a monotonic clock.

use core::ffi::c_void;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

const FIBER_STACK_SIZE: usize = 256 * 1024; // 256 KiB per cooperative fiber

#[derive(Clone, Copy, PartialEq, Eq)]
enum FiberState {
    Ready,
    WaitingTimer(Instant),
    WaitingFd {
        fd: i32,
        events: i16,
        deadline: Option<Instant>,
    },
    Finished,
}

struct Fiber {
    id: u64,
    func: extern "C" fn(*mut c_void) -> *mut c_void,
    ctx: *mut c_void,
    state: FiberState,
    rsp: usize,
    _stack: Vec<u8>,
    poll_revents: i32,
}

struct IoExecutor {
    next_id: u64,
    sched_rsp: usize,
    current: Option<u64>,
    fibers: HashMap<u64, Fiber>,
    ready: VecDeque<u64>,
}

impl IoExecutor {
    fn new() -> Self {
        Self {
            next_id: 1,
            sched_rsp: 0,
            current: None,
            fibers: HashMap::new(),
            ready: VecDeque::new(),
        }
    }
}

thread_local! {
    static IO_EXEC: RefCell<IoExecutor> = RefCell::new(IoExecutor::new());
}

#[cfg(all(unix, target_arch = "x86_64"))]
#[inline(never)]
unsafe fn fiber_switch(old_rsp: *mut usize, new_rsp: usize) {
    core::arch::asm!(
        "lea rax, [rip + 2f]",
        "push rax",
        "push rbp",
        "push rbx",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "mov [rdi], rsp",
        "mov rsp, rsi",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop rbx",
        "pop rbp",
        "ret",
        "2:",
        in("rdi") old_rsp,
        in("rsi") new_rsp,
        out("rax") _,
        clobber_abi("C"),
    );
}

#[cfg(all(unix, target_arch = "aarch64"))]
#[inline(never)]
unsafe fn fiber_switch(old_rsp: *mut usize, new_rsp: usize) {
    core::arch::asm!(
        "adr x9, 2f",
        "stp x19, x20, [sp, #-16]!",
        "stp x21, x22, [sp, #-16]!",
        "stp x23, x24, [sp, #-16]!",
        "stp x25, x26, [sp, #-16]!",
        "stp x27, x28, [sp, #-16]!",
        "stp x29, x9, [sp, #-16]!",
        "mov x10, sp",
        "str x10, [x0]",
        "mov sp, x1",
        "ldp x29, x30, [sp], #16",
        "ldp x27, x28, [sp], #16",
        "ldp x25, x26, [sp], #16",
        "ldp x23, x24, [sp], #16",
        "ldp x21, x22, [sp], #16",
        "ldp x19, x20, [sp], #16",
        "br x30",
        "2:",
        in("x0") old_rsp,
        in("x1") new_rsp,
        out("x9") _,
        out("x10") _,
        clobber_abi("C"),
    );
}

#[cfg(all(unix, any(target_arch = "x86_64", target_arch = "aarch64")))]
extern "C" fn fiber_trampoline() {
    let (func, ctx) = IO_EXEC.with(|cell| {
        let exec = cell.borrow();
        let cur = exec.current.expect("current fiber set");
        let f = exec.fibers.get(&cur).expect("fiber exists");
        (f.func, f.ctx)
    });

    let _ = (func)(ctx);

    let (old_rsp_ptr, sched_rsp) = IO_EXEC.with(|cell| {
        let mut exec = cell.borrow_mut();
        let cur = exec.current.take().expect("current fiber set");
        let sched = exec.sched_rsp;
        let f = exec.fibers.get_mut(&cur).expect("fiber exists");
        f.state = FiberState::Finished;
        (&mut f.rsp as *mut usize, sched)
    });

    unsafe {
        fiber_switch(old_rsp_ptr, sched_rsp);
    }
    unreachable!("finished fiber should never be resumed");
}

#[cfg(all(unix, target_arch = "x86_64"))]
fn init_fiber_stack(stack: &mut [u8]) -> usize {
    let top = (stack.as_mut_ptr() as usize + stack.len()) & !15usize;
    unsafe {
        // Reserve 8B dummy return address so `fiber_trampoline` enters with rsp % 16 == 8.
        let mut sp = top as *mut usize;
        sp = sp.sub(1);
        *sp = 0;
        // Return address popped by `ret` in `fiber_switch`
        sp = sp.sub(1);
        *sp = fiber_trampoline as *const () as usize;
        // 6 callee-saved regs: rbp, rbx, r12, r13, r14, r15
        for _ in 0..6 {
            sp = sp.sub(1);
            *sp = 0;
        }
        sp as usize
    }
}

#[cfg(all(unix, target_arch = "aarch64"))]
fn init_fiber_stack(stack: &mut [u8]) -> usize {
    let top = (stack.as_mut_ptr() as usize + stack.len()) & !15usize;
    unsafe {
        let mut sp = top as *mut usize;
        // x19..x28 (10 regs) + x29 (fp) + x30 (lr = fiber_trampoline)
        for _ in 0..10 {
            sp = sp.sub(1);
            *sp = 0;
        }
        // stp x29, x30 puts x29 at [sp] and x30 at [sp + 8]
        sp = sp.sub(1);
        *sp = fiber_trampoline as *const () as usize; // x30 (lr)
        sp = sp.sub(1);
        *sp = 0; // x29 (fp)
        sp as usize
    }
}

#[cfg(all(unix, any(target_arch = "x86_64", target_arch = "aarch64")))]
pub(crate) fn spawn_fiber(
    func: extern "C" fn(*mut c_void) -> *mut c_void,
    ctx: *mut c_void,
) -> u64 {
    IO_EXEC.with(|cell| {
        let mut exec = cell.borrow_mut();
        let id = exec.next_id;
        exec.next_id += 1;
        let mut stack = vec![0u8; FIBER_STACK_SIZE];
        let rsp = init_fiber_stack(&mut stack);
        exec.fibers.insert(
            id,
            Fiber {
                id,
                func,
                ctx,
                state: FiberState::Ready,
                rsp,
                _stack: stack,
                poll_revents: 0,
            },
        );
        exec.ready.push_back(id);
        id
    })
}

#[cfg(not(all(unix, any(target_arch = "x86_64", target_arch = "aarch64"))))]
pub(crate) fn spawn_fiber(
    func: extern "C" fn(*mut c_void) -> *mut c_void,
    ctx: *mut c_void,
) -> u64 {
    let _ = (func)(ctx);
    0
}

#[cfg(all(unix, any(target_arch = "x86_64", target_arch = "aarch64")))]
fn step_scheduler() -> bool {
    // 1. Wake any expired timers
    let now = Instant::now();
    IO_EXEC.with(|cell| {
        let mut exec = cell.borrow_mut();
        let mut to_wake = Vec::new();
        for (id, f) in exec.fibers.iter_mut() {
            if let FiberState::WaitingTimer(dl) = f.state {
                if now >= dl {
                    f.state = FiberState::Ready;
                    to_wake.push(*id);
                }
            }
        }
        for id in to_wake {
            exec.ready.push_back(id);
        }
    });

    // 2. Run one ready fiber if available
    let next_id = IO_EXEC.with(|cell| {
        let mut exec = cell.borrow_mut();
        while let Some(id) = exec.ready.pop_front() {
            if exec.fibers.get(&id).is_some_and(|f| f.state == FiberState::Ready) {
                return Some(id);
            }
        }
        None
    });

    if let Some(fid) = next_id {
        let (sched_rsp_ptr, fiber_rsp) = IO_EXEC.with(|cell| {
            let mut exec = cell.borrow_mut();
            exec.current = Some(fid);
            let frsp = exec.fibers.get(&fid).expect("fiber exists").rsp;
            (&mut exec.sched_rsp as *mut usize, frsp)
        });
        unsafe {
            fiber_switch(sched_rsp_ptr, fiber_rsp);
        }
        return true;
    }

    // 3. No ready fiber: collect parked FDs and nearest timer deadline, then call `poll(2)`!
    let mut poll_fds: Vec<i32> = Vec::new();
    let mut poll_events: Vec<i16> = Vec::new();
    let mut poll_fiber_ids: Vec<u64> = Vec::new();
    let mut earliest_deadline: Option<Instant> = None;

    IO_EXEC.with(|cell| {
        let exec = cell.borrow();
        for f in exec.fibers.values() {
            match f.state {
                FiberState::WaitingTimer(dl) => {
                    earliest_deadline = Some(match earliest_deadline {
                        Some(cur) => cur.min(dl),
                        None => dl,
                    });
                }
                FiberState::WaitingFd {
                    fd,
                    events,
                    deadline,
                } => {
                    poll_fds.push(fd);
                    poll_events.push(events);
                    poll_fiber_ids.push(f.id);
                    if let Some(dl) = deadline {
                        earliest_deadline = Some(match earliest_deadline {
                            Some(cur) => cur.min(dl),
                            None => dl,
                        });
                    }
                }
                FiberState::Ready | FiberState::Finished => {}
            }
        }
    });

    if poll_fds.is_empty() && earliest_deadline.is_none() {
        return false;
    }

    let timeout_ms: i32 = match earliest_deadline {
        Some(dl) => {
            let now2 = Instant::now();
            if dl <= now2 {
                0
            } else {
                let rem = dl.duration_since(now2).as_millis();
                rem.min(i32::MAX as u128) as i32
            }
        }
        None => 100, // bounded poll slice for safety
    };

    if !poll_fds.is_empty() {
        let mut revents = vec![0i16; poll_fds.len()];
        let rc = unsafe {
            crate::sys::dm_sys_poll_many(
                poll_fds.as_ptr(),
                poll_events.as_ptr(),
                revents.as_mut_ptr(),
                poll_fds.len() as i32,
                timeout_ms,
            )
        };
        let now3 = Instant::now();
        IO_EXEC.with(|cell| {
            let mut exec = cell.borrow_mut();
            let mut to_wake = Vec::new();
            for (idx, &fid) in poll_fiber_ids.iter().enumerate() {
                if let Some(f) = exec.fibers.get_mut(&fid) {
                    if rc > 0 && revents[idx] != 0 {
                        f.poll_revents = revents[idx] as i32;
                        f.state = FiberState::Ready;
                        to_wake.push(fid);
                    } else if let FiberState::WaitingFd {
                        deadline: Some(dl), ..
                    } = f.state
                    {
                        if now3 >= dl {
                            f.poll_revents = 0;
                            f.state = FiberState::Ready;
                            to_wake.push(fid);
                        }
                    }
                }
            }
            for id in to_wake {
                exec.ready.push_back(id);
            }
        });
    } else if timeout_ms > 0 {
        std::thread::sleep(Duration::from_millis(timeout_ms as u64));
    }
    true
}

#[cfg(all(unix, any(target_arch = "x86_64", target_arch = "aarch64")))]
pub(crate) fn join_fiber(id: u64) {
    if id == 0 {
        return;
    }
    loop {
        let (done, in_fiber) = IO_EXEC.with(|cell| {
            let exec = cell.borrow();
            let finished = exec
                .fibers
                .get(&id)
                .map(|f| f.state == FiberState::Finished)
                .unwrap_or(true);
            (finished, exec.current.is_some())
        });
        if done {
            IO_EXEC.with(|cell| {
                cell.borrow_mut().fibers.remove(&id);
            });
            return;
        }
        if in_fiber {
            // Nested await from inside a fiber: yield back to scheduler!
            dm_io_yield();
        } else if !step_scheduler() {
            return;
        }
    }
}

#[cfg(not(all(unix, any(target_arch = "x86_64", target_arch = "aarch64"))))]
pub(crate) fn join_fiber(_id: u64) {}

/// Cooperatively yields the current `io_scope` fiber back to the reactor scheduler.
#[no_mangle]
pub extern "C" fn dm_io_yield() {
    #[cfg(all(unix, any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        let switch_info = IO_EXEC.with(|cell| {
            let mut exec = cell.borrow_mut();
            let cur = exec.current.take()?;
            let sched = exec.sched_rsp;
            exec.ready.push_back(cur);
            let f = exec.fibers.get_mut(&cur)?;
            f.state = FiberState::Ready;
            Some((&mut f.rsp as *mut usize, sched))
        });
        if let Some((old_rsp_ptr, sched_rsp)) = switch_info {
            unsafe {
                fiber_switch(old_rsp_ptr, sched_rsp);
            }
        }
    }
}

/// Cooperatively sleeps for `ms` milliseconds inside an `io_scope` fiber (or thread-sleeps outside).
#[no_mangle]
pub extern "C" fn dm_io_sleep_ms(ms: i64) {
    if ms <= 0 {
        dm_io_yield();
        return;
    }
    #[cfg(all(unix, any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        let deadline = Instant::now() + Duration::from_millis(ms as u64);
        let switch_info = IO_EXEC.with(|cell| {
            let mut exec = cell.borrow_mut();
            let cur = exec.current.take()?;
            let sched = exec.sched_rsp;
            let f = exec.fibers.get_mut(&cur)?;
            f.state = FiberState::WaitingTimer(deadline);
            Some((&mut f.rsp as *mut usize, sched))
        });
        if let Some((old_rsp_ptr, sched_rsp)) = switch_info {
            unsafe {
                fiber_switch(old_rsp_ptr, sched_rsp);
            }
            return;
        }
    }
    std::thread::sleep(Duration::from_millis(ms as u64));
}

/// Cooperatively awaits readiness (`events`: `POLL_IN=1`, `POLL_OUT=4`) on `fd` via `poll(2)`.
/// Returns `revents > 0` when ready, `0` on timeout, or `-1` on error.
#[no_mangle]
pub extern "C" fn dm_io_wait_fd(fd: i32, events: i16, timeout_ms: i64) -> i32 {
    if fd < 0 {
        return -1;
    }
    #[cfg(all(unix, any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        let deadline = if timeout_ms >= 0 {
            Some(Instant::now() + Duration::from_millis(timeout_ms as u64))
        } else {
            None
        };
        let switch_info = IO_EXEC.with(|cell| {
            let mut exec = cell.borrow_mut();
            let cur = exec.current.take()?;
            let sched = exec.sched_rsp;
            let f = exec.fibers.get_mut(&cur)?;
            f.poll_revents = 0;
            f.state = FiberState::WaitingFd {
                fd,
                events,
                deadline,
            };
            Some((cur, &mut f.rsp as *mut usize, sched))
        });
        if let Some((cur_id, old_rsp_ptr, sched_rsp)) = switch_info {
            unsafe {
                fiber_switch(old_rsp_ptr, sched_rsp);
            }
            return IO_EXEC.with(|cell| {
                cell.borrow()
                    .fibers
                    .get(&cur_id)
                    .map(|f| f.poll_revents)
                    .unwrap_or(-1)
            });
        }
    }
    // Outside an `io_scope` fiber: single-fd blocking poll fallback
    let mut rev: i16 = 0;
    let t_ms = timeout_ms.clamp(-1, i32::MAX as i64) as i32;
    let rc = unsafe { crate::sys::dm_sys_poll_many(&fd, &events, &mut rev, 1, t_ms) };
    if rc < 0 {
        -1
    } else if rc == 0 {
        0
    } else {
        rev as i32
    }
}
