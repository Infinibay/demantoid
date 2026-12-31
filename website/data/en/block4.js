// Demantoid Language Tutorial & Reference Guide — Block 4 (English)
// Concurrency, Systems, SIMD & FFI (Chapters 4.1 - 4.5)
// Loaded before `data/en/guide.js` via <script src="data/en/block4.js"></script>

window.DEMANTOID_BLOCK4_EN = [
  // ===========================================================================
  // CHAPTER 4.1: LAYER 5 — STRUCTURED CONCURRENCY (`task_scope`) & `std.sync.*`
  // ===========================================================================
  {
    slug: "concurrency-task-scope",
    part: "bloque-4",
    number: "4.1",
    title: "Layer 5: Structured Concurrency (`task_scope`) & `std.sync.*`",
    shortTitle: "Concurrency & std.sync",
    level: "Intermediate",
    readMinutes: 22,
    cardSummary:
      "Write race-free concurrent systems with dual executors (`task_scope` OS threads & cooperative `io_scope`), `async def` / `Task[T]`, MVS `s.spawn(take buf)`, zero-copy `Locked[T].lock!`, hardware atomics (`AtomicU128`, `InlineAtomic*`), `Channel[T]`, `std.sync.par`, `PollSet` + `TimerQueue`, and compiler auto-parallelization.",
    summary:
      "Layer 5 of Demantoid's MVS memory model pairs dual structured executors (`task_scope` on POSIX pthreads and cooperative single-threaded `io_scope`) with `async def`/`Task[T]`, compile-time data-race prevention (`M0010`/`M0001`/`W0001`), the full `std.sync.*` suite (`atomic`, `mutex`, `channel`, `par`, `reactor`), and LLVM-backed loop auto-parallelization.",
    badges: ["Layer 5", "task_scope & io_scope", "async def", "Locked[T]", "Channel[T]", "std.sync.par"],
    sections: [
      {
        id: "structured-task-scope",
        title: "Dual Executors (`task_scope` vs `io_scope`) & `async def` / `Task[T]`",
        blocks: [
          {
            type: "concept",
            why: "Unstructured threads (`pthread_create` or detached goroutines) outlive stack frames, leak handles on early returns, and force either a tracing GC or heavy `Arc<Mutex<T>>` wrappers just to share read-only context across workers.",
            when: "Use `task_scope do |s| ... end` for CPU-bound or blocking parallel work on real OS threads. Use `io_scope do |io| ... end` for lightweight cooperative single-threaded orchestration with zero `pthread_create` overhead. Mark functions or struct methods `async def` when you want composable `Task[T]` handles.",
            how: "`task_scope` spawns POSIX pthreads (`dm_task_spawn`), while `io_scope` runs both `io.spawn` and `async def` calls inline on the calling OS thread. Both scopes guarantee auto-joining of all unjoined handles before exiting—even inside loops. Demantoid uses this dual-executor model (OS threads + cooperative `io_scope` + persistent `dm_par_*` thread pool), **not** an M:N stackful green-thread runtime."
          },
          {
            type: "p",
            text: "In Layer 5 of Demantoid's [5-Layer MVS Memory Model](#guide/mvs-ownership-raii), thread lifetimes follow lexical scope just like RAII resources. Every `scope.spawn { ... }` returns a typed handle `h` whose `.join` awaits the OS thread and moves the computed result (`Int64`, `Float64`, `String`, structs) back to the caller. Any handle you do not explicitly `.join` is automatically joined before `task_scope` exits, preventing orphan threads and dangling stack references:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Structured fan-out on POSIX pthreads (`programs/19_raii_and_task_scope.dm`)",
            code: "salt: UInt64 = 0xDEADBEEF_u64\ntag = \"pthread-worker\"\n\ncombined = task_scope do |scope|\n  t_fib_a = scope.spawn { fib(28) }\n  t_fib_b = scope.spawn { fib(29) }\n  t_chk_a = scope.spawn { range_checksum(0, 50000, salt) }\n  t_label = scope.spawn do\n    \"#{tag}:fib20=#{fib(20)}\"\n  end\n\n  # Unjoined background task: guaranteed to auto-join before `task_scope` exits\n  _bg = scope.spawn { range_checksum(50000, 100000, salt) }\n\n  fa = t_fib_a.join\n  fb = t_fib_b.join\n  _ca = t_chk_a.join\n  _lbl = t_label.join\n  fa + fb\nend",
            caption: "Outer immutable bindings (`salt`, `tag`) are safely read by all workers without manual `Arc` wrappers because `task_scope` never returns while a worker is still running."
          },
          {
            type: "h3",
            text: "`async def`, `Task[T]`, and Dual Executors (`task_scope` vs `io_scope`)"
          },
          {
            type: "p",
            text: "Both free functions and `struct` methods can be declared `async def`, returning a `Task[T]` resolved via `.await`, `.wait`, or `.join` (all three wait for completion and move the result to the caller; `.join` also collects results from OS-thread handles spawned via `scope.spawn`). Inside `task_scope` or `io_scope`, unawaited tasks are automatically joined at scope exit; at top level, resolve each `Task[T]` explicitly with `.await`/`.wait`. Inside `io_scope do |io| ... end`, both `io.spawn` and `async def` execute cooperatively on the calling OS thread with zero `pthread_create` overhead. Today, `task_scope` (structured OS threads) and `io_scope` (cooperative single-thread) are the production executors; `spawn_detached` for fire-and-forget outliving work is on the runtime roadmap."
          },
          {
            type: "code",
            lang: "dm",
            title: "Runnable `async def` (free function + struct method) with `task_scope` and `io_scope`",
            doctest: true,
            code: "module AsyncDualExecutorDemo\n\nstruct WorkerPool\n  factor: Int64\nend\n\nimpl WorkerPool\n  async def scale(x: Int64) -> Int64\n    x * @factor\n  end\nend\n\nasync def square(n: Int64) -> Int64\n  n * n\nend\n\ndef main -> Int64\n  pool = WorkerPool.new(factor: 3)\n\n  # Top-level async calls return `Task[T]`, resolved via `.await`, `.wait`, or `.join`\n  t1 = square(7)\n  t2 = pool.scale(10)\n  assert t1.await == 49\n  assert t2.wait == 30\n\n  # Parallel OS threads (`task_scope`) for CPU-bound fan-out\n  cpu_sum = task_scope do |s|\n    a = s.spawn { square(6).await }\n    b = s.spawn { pool.scale(8).await }\n    a.join + b.join\n  end\n  assert cpu_sum == 60\n\n  # Cooperative single-threaded executor (`io_scope`): zero pthread_create overhead\n  io_sum = io_scope do |io|\n    a = io.spawn { 10 + 5 }\n    b = io.spawn { pool.scale(4).await }\n    a.await + b.await\n  end\n  assert io_sum == 27\n  0\nend",
            caption: "Verified with `dm check`. Combines `async def` free functions and struct methods with both production executors (`task_scope` and `io_scope`)."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Safe inside loops & zero M:N runtime overhead",
            text: "Because `task_scope` and `io_scope` track and auto-join all handles created within their bodies before exiting each iteration, placing either scope inside a `while` or `for` loop cleanly reclaims resources with zero leaks and zero M:N green-thread scheduler overhead."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Errors, early exits (`return`/`try`), fatal `assert` traps & `io_scope` blocking",
            text: "If a spawned task returns `Err(...)`, the error comes back cleanly to the parent via `.join` (`Result[T, E]`). If the parent hits an early `return` or propagates an error with `try` inside `task_scope`, remaining handles are still auto-joined before the scope exits; an unrecoverable `assert` trap inside a worker, however, aborts the process. Finally, because `io_scope` runs cooperatively on the calling OS thread, blocking syscalls or tight CPU loops starve sibling tasks—offload CPU-bound or blocking work to `task_scope`."
          }
        ]
      },
      {
        id: "mvs-memory-and-data-race-prevention",
        title: "MVS Data-Race Prevention (`M0010`/`M0001`/`W0001`) & Memory Under Concurrency",
        blocks: [
          {
            type: "concept",
            why: "Data races happen when two threads unsynchronizedly mutate—or read and mutate—the same memory. Meanwhile, blindly capturing a large `Array[T]` into a spawned closure can trigger expensive hidden clones if you do not know how the runtime moves or shares each type.",
            when: "Transfer exclusive mutable ownership into a worker with `s.spawn(take buf) do |mut b| ... end`, share synchronized mutable state with `Locked[T]`/`Channel[T]`/`Atomic*`, and use `std.sync.par` for large read-only or in-place parallel arrays.",
            how: "`dm check` rejects mutating an outer non-sync variable from a spawned closure (`M0010`), rejects reusing a binding moved via `take` (`M0001`), and warns when a binding is shadowed or unused (`W0001`). Sync handles (`Locked[T]`, `Channel[T]`, `Atomic*`, `Mutex`, `RwLock`, `OnceCell`, `CancelToken`, `PollSet`, sockets) are on the compiler's Sync-Type Allowlist and are exempt from `M0010`."
          },
          {
            type: "table",
            caption: "Memory Under Concurrency: exact capture & ownership behavior across `task_scope`",
            headers: ["Capture / Transfer Pattern", "Memory Behavior", "Compiler Check & Guidance"],
            rows: [
              ["`Copy` locals (`Int64`, `Float64`, `Bool`, `UInt64`)", "Copied by value into the task environment.", "Zero heap overhead; safe across any number of workers."],
              ["`String` captured read-only", "**O(1) ARC refcount bump** (or 24B SSO/Static copy), safe COW detach on mutation, dropped when worker exits.", "Fast and safe to share read-only across workers without manual `Arc`."],
              ["`Array[T]` / plain structs captured read-only", "**O(N) deep-clone** into the task environment!", "Avoid capturing huge arrays by value—prefer `std.sync.par`, `s.spawn(take arr)`, or `Locked[Array[T]]`."],
              ["`s.spawn(take x) do |mut y| ... end`", "**0-copy ownership transfer** into the worker.", "`M0001` use-after-move error if the parent tries to reuse `x` after `take`."],
              ["Sync handles (`Locked[T]`, `Channel[T]`, `Atomic*`, `Mutex`, `RwLock`, `OnceCell`, `CancelToken`, `PollSet`, sockets)", "Exempt from `M0010`; shallow-copied handle into worker, parent drops deterministically after `task_scope` auto-joins.", "Use for synchronized shared mutable state across threads."],
              ["Views (`StrView`, `Bytes`, `view struct`)", "Zero-copy borrow inside `task_scope` (`auto-join` guarantees lifetime).", "2nd-class views can never be stored inside `Locked[T]` or sent through `Channel[T]`."]
            ]
          },
          {
            type: "compare",
            leftTitle: "Rejected at compile time (`M0010` / `M0001`)",
            leftLang: "dm",
            leftCode: "buf = [1, 2, 3]\ntask_scope do |s|\n  # ERROR M0010: cannot mutate outer non-sync\n  # local `buf` inside spawned task\n  _t = s.spawn { buf.push!(4); 0 }\nend\n\ntask_scope do |s|\n  _t = s.spawn(take buf) do |mut b|\n    b.push!(4); 0\n  end\n  # ERROR M0001: use of moved value `buf`\n  _n = buf.size\nend",
            rightTitle: "Safe MVS patterns (`take` move & `Locked[T].lock!`)",
            rightLang: "dm",
            rightCode: "# 1. Zero-copy move for exclusive worker ownership\nbuf = [1, 2, 3]\nsum = task_scope do |s|\n  h = s.spawn(take buf) do |mut b|\n    b.push!(4)\n    b.size.to_int\n  end\n  h.join\nend\n\n# 2. Zero-copy synchronized mutation via Locked[T]\nshared = Locked[Array[Int64]].new(take [1, 2])\ntask_scope do |s|\n  _a = s.spawn { shared.lock! { |mut v| v.push!(3) }; 0 }\n  _b = s.spawn { shared.lock! { |mut v| v.push!(4) }; 0 }\nend"
          },
          {
            type: "code",
            lang: "dm",
            title: "Runnable MVS concurrency: `s.spawn(take buf)` and zero-copy `Locked[T].lock!`",
            doctest: true,
            code: "module MvsConcurrencyDemo\n\nimport std.sync.mutex\n\ndef main -> Int64\n  # 1. Zero-copy ownership transfer into a worker via `s.spawn(take buf)`\n  buf = [10, 20, 30, 40]\n  moved_sum = task_scope do |s|\n    h = s.spawn(take buf) do |mut b|\n      b.push!(50)\n      acc = 0\n      for x in b\n        acc += x\n      end\n      acc\n    end\n    h.join\n  end\n  assert moved_sum == 150\n\n  # 2. Shared mutable state via `Locked[T]` (zero-copy, no `Clone` bound, `defer` unlock)\n  log = Locked[Array[Int64]].new(take Array[Int64].new)\n  task_scope do |s|\n    _a = s.spawn do\n      log.lock! do |mut items|\n        items.push!(1)\n      end\n      0\n    end\n    _b = s.spawn do\n      log.lock! do |mut items|\n        items.push!(2)\n      end\n      0\n    end\n  end\n\n  total_items = 0\n  log.lock! do |mut items|\n    total_items = items.size.to_int\n  end\n  assert total_items == 2\n  0\nend",
            caption: "Verified with `dm check`. `Locked[T].lock! do |mut v| ... end` yields direct in-place mutable access without requiring `Clone` and unlocks deterministically via `defer`."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Deadlocks & double-`take`: what MVS prevents vs. what remains up to you",
            text: "`Locked[T]` eliminates **data races**, not **deadlocks**: its mutex is non-reentrant (nesting `shared.lock!` inside itself on the same thread deadlocks immediately) and multiple locks must always be acquired in a consistent global order. By contrast, passing `take buf` to two sibling `s.spawn` calls is caught statically at compile time with error `M0001` (use-after-move)."
          }
        ]
      },
      {
        id: "atomics-and-sync-primitives",
        title: "Hardware Atomics (`std.sync.atomic`) & Synchronization (`std.sync.mutex`)",
        blocks: [
          {
            type: "concept",
            why: "Sharing mutable state across threads requires hardware memory ordering guarantees. Raw lock-free code is prone to ABA bugs on 64-bit pointers, while untyped locks invite forgetting to lock before reading protected data.",
            when: "Use `AtomicI64`, `AtomicU64`, `AtomicI32`, and `AtomicBool` for heap-backed RAII atomic handles across threads; `InlineAtomicI64`/`InlineAtomicU64` for zero-alloc struct-embedded atomics; `AtomicU128` for ABA-free lock-free structures; `Locked[T]` for zero-copy mutex-guarded values; `OnceCell[T]` for lazy singletons; and `RwLock`/`Barrier`/`Semaphore` for multi-phase coordination.",
            how: "Heap atomics wrap C11/LLVM atomic cells with explicit `ORDER_RELAXED`/`ACQUIRE`/`RELEASE`/`ACQ_REL`/`SEQ_CST` orderings and `impl Drop`. `InlineAtomicI64`/`InlineAtomicU64` use inline LLVM atomics with 0 `malloc` and 0 C FFI. `AtomicU128` is `#[repr(C, align(16))]`, lowering directly to `LOCK CMPXCHG16B` on x86_64 and `CASP` on ARM64."
          },
          {
            type: "table",
            caption: "Core primitives in `std.sync.atomic` and `std.sync.mutex`",
            headers: ["Type / Module", "Backing Mechanism", "Key Operations", "Primary Use Case"],
            rows: [
              ["`AtomicI64` (`std.sync.atomic`)", "C11 `_Atomic int64_t` (RAII `Drop`)", "`load`, `store!`, `fetch_add!`, `compare_exchange!`, `*_ord`", "Lock-free metrics, sequence numbers, work stealing."],
              ["`AtomicU64` / `AtomicI32` (`std.sync.atomic`)", "LLVM native atomic cell (RAII `Drop`)", "`load`/`load_acquire`, `store!`/`store_release!`, `fetch_add!`, `compare_exchange!`", "Unsigned bitmasks/counters (`AtomicU64`) and compact 32-bit states (`AtomicI32`)."],
              ["`InlineAtomicI64` / `InlineAtomicU64` (`std.sync.atomic`)", "Zero-alloc inline LLVM atomics (0 `malloc`, 0 C FFI)", "`new`, `load*`, `store*!`, `swap!`, `compare_exchange!`, `fetch_add!`", "Struct-embedded atomics, lock-free rings, shared buffers."],
              ["`AtomicBool` (`std.sync.atomic`)", "C11 `_Atomic bool` / 32-bit inline", "`load`, `store!`, `swap!`, `compare_exchange!`", "Shutdown flags, spinlocks, one-shot readiness."],
              ["`AtomicU128` (`std.sync.atomic`)", "`#[repr(C, align(16))]` (`CMPXCHG16B`/`CASP`)", "`pack(lo, hi)`, `unpack_lo`, `unpack_hi`, `load`, `compare_exchange!`", "ABA-free lock-free stacks/queues (`ptr` + `gen`)."],
              ["`Mutex` / `MutexI64` (`std.sync.mutex`)", "POSIX `pthread_mutex_t`", "`lock!`, `try_lock!`, `unlock!`; `MutexI64.add!`", "Low-level mutual exclusion and atomic integer boxes."],
              ["`Locked[T]` (`std.sync.mutex`)", "Generic mutex-guarded slot (zero-copy, no `Clone` bound)", "`Locked[T].new(take val)`, `lock! do |mut v| ... end` (`defer` unlock)", "Type-safe shared mutable state where data cannot be accessed unlocked."],
              ["`OnceCell[T]` (`std.sync.mutex`)", "Thread-safe single-assignment cell (`T: Clone`)", "`set!`, `get`, `get_or_init!`, `is_init?`", "Race-free lazy initialization across worker threads."],
              ["`RwLock` / `Barrier` / `Semaphore`", "POSIX reader-writer & condvar", "`read_lock!`, `write_lock!`, `wait!`, `acquire!`, `release!`", "Read-heavy tables, phased parallel steps, bounded concurrency."]
            ]
          },
          {
            type: "p",
            text: "Notice how `AtomicU128.pack(lo, hi)` packs a 64-bit address or slot index together with a monotonic 64-bit generation counter so a concurrent pop/push cycle can never masquerade as the original state (eliminating the classic lock-free ABA race)."
          }
        ]
      },
      {
        id: "channels-par-and-reactor",
        title: "Channels (`std.sync.channel`), Parallel Reductions (`std.sync.par`) & Event Reactor (`std.sync.reactor`)",
        blocks: [
          {
            type: "concept",
            why: "Hand-rolling producer-consumer queues, parallel array reductions, or non-blocking I/O event loops over raw `poll(2)` and timers leads to subtle wake-up races and timer memory leaks.",
            when: "Use `Channel[T]` for typed MPMC pipelines (with `or break`, `recv_timeout!`, and `select_first`), `SpscRingI64` for zero-allocation single-producer/single-consumer hot paths, `std.sync.par` for explicit multi-core array reductions (`PAR_MIN_CHUNK = 2048`), and `std.sync.reactor` (`PollSet`, `TimerQueue`, `CancelToken`) for event-driven services.",
            how: "`Channel[T].bounded(cap)` applies backpressure on `send!` and yields `None` from `recv!` once closed and drained—handled cleanly with `item = ch.recv! or break`. `PollSet` multiplexes real POSIX file descriptors, `TimerQueue` schedules deadlines in an `O(log N)` binary heap with automatic cancelled-entry pruning, and `CancelToken` + `Deadline` propagate cooperative cancellation."
          },
          {
            type: "code",
            lang: "dm",
            title: "Panic-free channels (`or break`, `recv_timeout!`, `select_first`), `SpscRingI64`, `CancelToken` & `AtomicU128`",
            doctest: true,
            code: "module ChannelAndCancelDemo\n\nimport std.sync.atomic\nimport std.sync.channel\nimport std.sync.mutex\nimport std.sync.reactor\nimport std.sync.thread\n\ndef main -> Int64\n  processed = AtomicI64.new(0)\n  ch = Channel[Int64].bounded(16)\n  config = OnceCell[String].new\n  cancel = CancelToken.new\n  deadline = Deadline.after_ms(500)\n\n  total = task_scope do |s|\n    producer = s.spawn do\n      _ = config.set!(\"worker-v1\".to_string)\n      i = 1\n      while i <= 100 && !cancel.cancelled? && !deadline.expired?\n        _ = ch.send!(i)\n        i += 1\n      end\n      ch.close!\n      0\n    end\n\n    worker = s.spawn do\n      acc = 0\n      while true\n        # Panic-free receive: exits cleanly when closed and drained\n        item = ch.recv! or break\n        processed.fetch_add!(1)\n        acc += item\n      end\n      acc\n    end\n\n    _ = producer.join\n    worker.join\n  end\n\n  assert total == 5050\n  assert processed.load == 100\n  assert config.is_init?\n\n  # Timeout receive & multi-channel `select_first`\n  ch_a = Channel[Int64].bounded(4)\n  ch_b = Channel[Int64].bounded(4)\n  assert ch_a.recv_timeout!(1).none?\n  _ = ch_b.send!(42)\n  if chosen = channel.select_first(mut ch_a, mut ch_b, 50)\n    assert chosen == 42\n  else\n    return 1\n  end\n\n  # Zero-heap lock-free SPSC ring (`SpscRingI64`)\n  ring = SpscRingI64.new\n  assert ring.push!(99)\n  if popped = ring.pop!\n    assert popped == 99\n  else\n    return 1\n  end\n\n  # Lock-free 128-bit atomic CAS (tagged pointer + generation)\n  v0 = AtomicU128.pack(0x1000_u64, 1_u64)\n  v1 = AtomicU128.pack(0x2000_u64, 2_u64)\n  head = AtomicU128.new(v0)\n  assert head.compare_exchange!(v0, v1)\n  assert AtomicU128.unpack_hi(head.load) == 2_u64\n  0\nend",
            caption: "Verified with `dm check` (panic-free). Combines `Channel[Int64]` with `or break`, `recv_timeout!`, `select_first`, `SpscRingI64`, `CancelToken`, `Deadline`, `OnceCell[String]`, and `AtomicU128`."
          },
          {
            type: "p",
            text: "For data-parallel numeric arrays and event-driven servers, `std.sync.par` (which automatically falls back to sequential execution below `PAR_MIN_CHUNK = 2048` elements) and `std.sync.reactor` (`PollSet`, `TimerQueue`, and formally verified `effective_timeout_ms`) compose cleanly:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Runnable `std.sync.par` reductions/transforms & `std.sync.reactor` (`PollSet` + `TimerQueue`)",
            doctest: true,
            code: "module ParAndReactorDemo\n\nimport std.sync.par\nimport std.sync.reactor\n\ndef main -> Int64\n  # 1. Explicit multi-core reductions & in-place transform (`PAR_MIN_CHUNK = 2048`)\n  nums = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]\n  assert par.sum_i64(nums) == 55\n\n  xs = [1.0, 2.0, 3.0, 4.0]\n  ys = [10.0, 20.0, 30.0, 40.0]\n  assert par.dot_f64(xs, ys) == 300.0\n  par.scale_f64!(mut xs, 2.0)\n  assert xs[0] == 2.0 && xs[3] == 8.0\n\n  # 2. Multi-FD `PollSet` + O(log N) `TimerQueue` + verified `effective_timeout_ms`\n  ps = PollSet.new\n  tq = TimerQueue.new\n  t_cancel = tq.schedule_after_ms!(100)\n  t_live = tq.schedule_after_ms!(1)\n  assert tq.cancel!(t_cancel)\n\n  wait_ms = reactor.effective_timeout_ms(50, tq.next_deadline_ms)\n  assert wait_ms >= 0 && wait_ms <= 50\n  match ps.poll!(wait_ms)\n    when Ok(events) then assert events.size == 0_u64\n    when Err(_) then return 1\n  end\n  if fired = tq.wait_next!\n    assert fired == t_live\n  else\n    return 1\n  end\n  0\nend",
            caption: "Verified with `dm check`. `par.sum_i64`, `par.dot_f64`, and `par.scale_f64!` split large arrays across OS threads (`PAR_MIN_CHUNK = 2048`) while `PollSet` + `TimerQueue` drive non-blocking event loops."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`std.sync.par`:** provides `par.sum_i64`, `par.sum_f64`, `par.dot_f64`, `par.min_i64`, `par.max_i64`, and in-place `par.scale_f64!` with automatic sequential fallback below `PAR_MIN_CHUNK = 2048`.",
              "**`PollSet`:** registers multiple POSIX file descriptors (`POLL_IN` / `POLL_OUT`), waits via `poll!(timeout_ms)`, and returns `Ok([])` on timeout, `Ok(events)` on ready or hung-up FDs (`ev.fd`, `ev.readable?`, `ev.writable?`, `ev.hangup?`, `ev.error?`), or `Err(IoError)` on OS errors.",
              "**`TimerQueue`:** schedules timers via `schedule_after_ms!(ms)`, supports `O(1)` logical `cancel!(tid)` with automatic heap pruning so cancelling thousands of timers never leaks memory, and computes `next_deadline_ms` for `reactor.effective_timeout_ms`.",
              "**`CancelToken`:** atomic cooperative cancellation flag (`cancel!`, `cancelled?`) shared cleanly across `task_scope` workers alongside `Deadline.after_ms(ms)` from `std.sync.thread`."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Bounded `Channel[T]` backpressure, forgetting `ch.close!` & `SpscRingI64` discipline",
            text: "On a bounded `Channel[T]`, `send!` blocks while full (backpressure) and returns `false` once the channel is closed. **Forgetting `ch.close!`—for example on an early error `return`—deadlocks** consumers waiting in `ch.recv! or break` and stalls `task_scope` exit: always pair the producer with `defer { ch.close! }`. Meanwhile, `SpscRingI64` is strictly **single-producer / single-consumer** (`push!` returns `false` without blocking when full)."
          }
        ]
      },
      {
        id: "compiler-auto-parallelization",
        title: "Compiler Auto-Parallelization (`-O3`, `--auto-parallel`, `--opt-report`)",
        blocks: [
          {
            type: "concept",
            why: "Pure numeric reduction loops over millions of iterations are embarrassingly parallel, yet manually chunking them into thread pools clutters hot kernels and risks off-by-one range bugs.",
            when: "Enable `-O3` (which turns on auto-parallelization automatically) or pass `--auto-parallel` explicitly on compute-bound counted loops. Use `--par-threshold <n>` to tune the minimum trip count before spawning worker slices, and `--opt-report` to verify which loops were parallelized.",
            how: "Because MVS guarantees non-aliasing and Demantoid tracks purity (`has_sync_or_io_call`), the optimizer proves when a counted `Int64` or `Float64` reduction loop has zero loop-carried side effects and outlines it into a multi-threaded work-sharing runtime call."
          },
          {
            type: "code",
            lang: "dm",
            title: "Pure counted reductions eligible for automatic parallelization (`programs/20_optimizer_simd_parallel_bench.dm`)",
            code: "# Auto-parallelized at -O3 / --auto-parallel (no manual thread pool needed)\nsum_i = 0\ni = 0\nwhile i < 20_000_000\n  sum_i += (i * 3 + 1) ^ (i >> 2)\n  i += 1\nend\n\nsum_f = 0.0\nj = 0\nwhile j < 8_000_000\n  sum_f += 1.0 / (1.0 + j.to_f64 * 0.0001)\n  j += 1\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Inspecting and tuning auto-parallelization from the CLI",
            code: "# Build at -O3 with optimization report and custom trip-count threshold\ndm build -O3 --auto-parallel --par-threshold 50000 --opt-report programs/20_optimizer_simd_parallel_bench.dm -o bench\n\n# Disable auto-parallelization explicitly when benchmarking single-core latency\ndm build -O3 --no-auto-parallel programs/20_optimizer_simd_parallel_bench.dm -o bench_1t"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Loop eligibility & IEEE-754 rounding in `Float64` reductions",
            text: "`--auto-parallel` parallelizes pure `Int64` and `Float64` reductions (`+=` / `*=`, step `+1`) and automatically disqualifies loops with `break`, side effects, or aliasing writes. Because IEEE-754 floating-point addition is not strictly associative, parallel `Float64` reductions may differ in the last ULP compared to sequential execution; pass `--no-auto-parallel` when strict bit-for-bit reproducibility is required."
          },
          {
            type: "callout",
            kind: "info",
            title: "Safe interaction with LLVM `nosync`",
            text: "Any built-in mutator or operator performing cross-thread ARC atomics marks the function as synchronizing so LLVM `-O3` never emits unsound `nosync` attributes across thread boundaries. See [LLVM 23 Proof-Guided Optimization](#guide/llvm-proof-optimization) for the full optimization pipeline."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What happens if a thread spawned inside `task_scope do |scope| ... end` is not explicitly `.join`ed before the block finishes?",
        options: [
          "The thread is leaked and continues running after the function returns",
          "`task_scope` automatically joins all unjoined handles before exiting the lexical scope",
          "The compiler aborts the process with `SIGABRT`",
          "The thread is converted into a `spawn_detached` task"
        ],
        answerIndex: 1,
        explanation: "Structured concurrency guarantees that every task spawned inside a `task_scope` completes before the scope exits, which is why workers can safely read outer stack bindings without dangling pointers."
      },
      {
        question: "Why does `std.sync.atomic` provide `AtomicU128` with `#[repr(C, align(16))]`?",
        options: [
          "To store 16-byte UTF-8 strings inside an atomic variable",
          "To support hardware 128-bit atomic CAS (`LOCK CMPXCHG16B` on x86_64 / `CASP` on ARM64) for ABA-free lock-free structures packing a pointer and a 64-bit generation tag",
          "Because `AtomicI64` is not supported on 64-bit CPUs",
          "To bypass POSIX pthreads when using `Channel[T]`"
        ],
        answerIndex: 1,
        explanation: "`AtomicU128` enforces 16-byte alignment required by `CMPXCHG16B`/`CASP`, allowing lock-free algorithms to atomically update `(pointer, generation)` together and eliminate ABA races."
      },
      {
        question: "What happens in memory when a large `Array[T]` is captured read-only inside `s.spawn { ... }` vs moved via `s.spawn(take arr)` or wrapped in `Locked[Array[T]]`?",
        options: [
          "Capturing an `Array[T]` read-only bumps an O(1) ARC refcount like `String`",
          "Capturing an `Array[T]` read-only performs an O(N) deep-clone into the task environment; use `s.spawn(take arr)` (0-copy move), `Locked[Array[T]]`, or `std.sync.par` for large arrays",
          "Arrays cannot be used inside `task_scope` at all",
          "`s.spawn(take arr)` deep-clones the array twice"
        ],
        answerIndex: 1,
        explanation: "While `String` uses O(1) ARC refcounting on read-only capture, `Array[T]` and plain structs are deep-cloned into the task environment. Use `s.spawn(take arr)` for 0-copy ownership transfer (`M0001` prevents parent reuse), `Locked[Array[T]]` for synchronized sharing, or `std.sync.par` for parallel reductions."
      },
      {
        question: "Which CLI flags let you tune the minimum iteration threshold for compiler auto-parallelization and verify which loops were parallelized?",
        options: [
          "`--target` and `--os`",
          "`--par-threshold <n>` and `--opt-report`",
          "`--verified` and `--lock-specs`",
          "`--c-src` and `-l`"
        ],
        answerIndex: 1,
        explanation: "`--par-threshold <n>` sets the minimum loop trip count for auto-parallelization (enabled at `-O3` or via `--auto-parallel`), and `--opt-report` prints which loops were vectorized or parallelized."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 4.2: SYSTEMS PROGRAMMING — `#[repr(C)]`, BITS, ENDIANNESS, MMIO & 128-BIT
  // ===========================================================================
  {
    slug: "systems-low-level",
    part: "bloque-4",
    number: "4.2",
    title: "Systems Programming: `#[repr(C)]`, Bits, Endianness, MMIO & 128-bit",
    shortTitle: "Low-Level Systems",
    level: "Advanced",
    readMinutes: 17,
    cardSummary:
      "Control exact memory layout and cache-line alignment with `#[repr(C, align(N))]`, `Mem.size_of[T]()`, hardware bit manipulation (`pext`/`pdep`/`clmul64`), double-width 128-bit math, zero-copy endian readers, MMIO registers, and cache prefetching.",
    summary:
      "Everything you need for kernels, drivers, allocators, binary protocols, and high-frequency engines—100% `no_alloc`: deterministic C ABI struct layout and alignment, `std.core.{bits, endian, mmio, mem, cpu, checksum}`, double-width 64x64->128 arithmetic, volatile MMIO registers, and non-temporal streaming stores.",
    badges: ["no_alloc", "#[repr(C, align(N))]", "std.core.*", "MMIO", "128-bit", "Non-Temporal"],
    sections: [
      {
        id: "layout-alignment-introspection",
        title: "Deterministic Struct Layout (`#[repr(C)]`, `#[align(N)]`) & `Mem` Introspection",
        blocks: [
          {
            type: "concept",
            why: "By default, the compiler is free to reorder fields to minimize padding. When mapping structs onto wire protocols, DMA descriptors, C11 headers, or cache lines to prevent false sharing, you need exact, predictable field offsets and alignment.",
            when: "Use `#[repr(C)]` for C ABI and wire-format structs, `#[align(N)]` or `#[repr(C, align(N))]` for cache-line isolation (`64`), SIMD alignment (`16`/`32`), or 128-bit atomics (`16`), and inspect layouts with `Mem.size_of[T]()` and `Mem.align_of[T]()`.",
            how: "`#[repr(C)]` fixes field order and C11 padding rules; `align(N)` rounds the struct's alignment and stride up to a power-of-two boundary `N`. Both `Mem.size_of[T]()` and `Mem.align_of[T]()` fold to compile-time `UInt64` constants."
          },
          {
            type: "code",
            lang: "dm",
            title: "Cache-line isolated DMA descriptor with compile-time layout assertions",
            code: "#[repr(C, align(64))]\nstruct DmaRingSlot\n  phys_addr: UInt64\n  length: UInt32\n  flags: UInt32\n  seq: UInt64\nend\n\n# Exact size is padded to 64 bytes so adjacent slots never share a cache line\nassert Mem.size_of[DmaRingSlot]() == 64_u64\nassert Mem.align_of[DmaRingSlot]() == 64_u64"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Zero-heap guarantee across `std.core.*`",
            text: "Every module under `std.core.*` (`bits`, `endian`, `mmio`, `mem`, `cpu`, `checksum`, `simd`) declares `no_alloc`, meaning it compiles with zero heap allocations and is safe for firmware, kernels, and [DME bare-metal targets](#guide/no-alloc-and-dme)."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Packed wire formats, power-of-two `align(N)` & C-ABI field rules",
            text: "`align(N)` strictly requires a power of two (`1, 2, 4, 8, 16, 32, 64...`); any other value is rejected at compile time. For unaligned/packed binary wire protocols without padding, parse and serialize bytes explicitly with `std.core.endian` instead of raw packed struct casts. Likewise, keep only fixed-size C-ABI types inside `#[repr(C)]` structs shared with C—never Demantoid-managed containers such as `String` or `Array[T]`."
          }
        ]
      },
      {
        id: "hardware-bits-and-128bit",
        title: "Hardware Bit Manipulation & Double-Width 128-bit Arithmetic (`std.core.bits`)",
        blocks: [
          {
            type: "concept",
            why: "Cryptographic primitives, big-integer libraries, Morton curves, and bitboard engines rely on single-cycle hardware instructions (`ROR`/`ROL`, `RBIT`, BMI2 `PEXT`/`PDEP`, `PCLMULQDQ`/`PMULL`, `MULX`, `ADC`/`SBB`, `DIVQ`). Emulating them in scalar loops wastes 10x–50x cycles.",
            when: "Import `std.core.bits` whenever you need rotations, bit reversal, parallel bit deposit/extract, carry-less GF(2) multiplication, or exact 128-bit intermediate arithmetic without overflow.",
            how: "`std.core.bits` lowers directly to LLVM intrinsics and uses `dispatch cpu` where optional ISA extensions (BMI2, PCLMULQDQ, PMULL) apply, falling back transparently to exact portable implementations on other CPUs."
          },
          {
            type: "table",
            caption: "Hardware bit manipulation & double-width primitives in `std.core.bits`",
            headers: ["Function / Method", "Signature", "Hardware Lowering", "Typical Use"],
            rows: [
              ["`bits.rotl64` / `rotr64`", "`(UInt64, UInt64) -> UInt64`", "`ROL` / `ROR` (`@llvm.fshl`/`fshr`)", "Hash functions, ChaCha20, SHA-2."],
              ["`bits.bit_reverse64`", "`(UInt64) -> UInt64`", "`RBIT` (ARM64) / `@llvm.bitreverse`", "FFT bit-reversal, reflected CRCs."],
              ["`bits.pext64` / `pdep64`", "`(UInt64, UInt64) -> UInt64`", "x86_64 BMI2 `PEXT` / `PDEP` (or portable)", "Morton Z-order curves, bitboards, compact bitmasks."],
              ["`bits.clmul64`", "`(UInt64, UInt64) -> UInt128`", "`PCLMULQDQ` (x86_64) / `PMULL` (ARM64)", "GHASH (AES-GCM), hardware CRC folding."],
              ["`bits.widening_mul64`", "`(UInt64, UInt64) -> (UInt64, UInt64)`", "`MULQ`/`MULX` (x86_64) / `MUL`+`UMULH`", "Exact 64x64->128 multiplication `(lo, hi)`."],
              ["`bits.carrying_add64`", "`(UInt64, UInt64, Bool) -> (UInt64, Bool)`", "`ADC` (x86_64) / `ADCS` (ARM64)", "Multi-limb big-integer addition."],
              ["`bits.borrowing_sub64`", "`(UInt64, UInt64, Bool) -> (UInt64, Bool)`", "`SBB` (x86_64) / `SBCS` (ARM64)", "Multi-limb big-integer subtraction."],
              ["`bits.div_rem_u128_u64`", "`(UInt128, UInt64) -> (UInt64, UInt64)`", "`DIVQ` (when `hi < divisor`)", "Barrett reduction, decimal/bigint division."]
            ]
          },
          {
            type: "p",
            text: "Remember that Demantoid intentionally omits unary `~` for bitwise inversion—use explicit XOR masks such as `x ^ 0xFFFFFFFF_u32` or `x ^ 0xFFFFFFFFFFFFFFFF_u64` so the bit width is always unambiguous. On edge cases: `bits.rotl64` and `bits.rotr64` cleanly wrap shift counts modulo 64, whereas `bits.div_rem_u128_u64(n, divisor)` requires `divisor > 0` and that the quotient fits in `UInt64` (i.e., `hi < divisor`, where `hi = (n >> 64).to_u64`)—check both preconditions before calling to avoid a hardware `#DE` trap."
          },
          {
            type: "code",
            lang: "dm",
            title: "Multi-use-case `std.core.bits`: 2D Morton Z-order (`pdep64`/`pext64`) & exact 128-bit multiply",
            code: "# 1. Pack & unpack 2D grid coordinates (x, y) into a 64-bit Morton Z-order key (BMI2 PDEP/PEXT)\nEVEN_BITS: UInt64 = 0x5555555555555555_u64\nODD_BITS:  UInt64 = 0xAAAAAAAAAAAAAAAA_u64\nmorton = bits.pdep64(x, EVEN_BITS) | bits.pdep64(y, ODD_BITS)\norig_x = bits.pext64(morton, EVEN_BITS)\norig_y = bits.pext64(morton, ODD_BITS)\n\n# 2. Exact 64x64 -> 128-bit product without overflow (MULX / MUL+UMULH)\n(lo, hi) = bits.widening_mul64(a, b)\n# 3. Carry-less GF(2) multiply for AES-GCM GHASH / CRC folding (PCLMULQDQ / PMULL)\ngf_prod: UInt128 = bits.clmul64(a, b)"
          }
        ]
      },
      {
        id: "endian-mmio-mem-cpu",
        title: "Zero-Copy Endianness, Volatile MMIO, Cache Prefetch & Non-Temporal Stores",
        blocks: [
          {
            type: "concept",
            why: "Bare-metal drivers and high-throughput engines must parse network byte order without alignment faults, prevent the optimizer from eliding hardware register reads/writes, and stream bulk DMA buffers without thrashing L1/L2 caches.",
            when: "Use `std.core.endian` for bounds-checked big/little-endian parsing, `std.core.mmio` (`MmioReg32`/`64` for verified/simulated models and `HwMmioReg32`/`64` for volatile hardware addresses), `std.core.mem` for cache prefetching and non-temporal stores, `std.core.cpu` for `cycles` and `spin_hint`, and `std.core.checksum` for hardware-accelerated CRC32C.",
            how: "`HwMmioReg32`/`64` emit `Mem.volatile_read_u32/u64` and `Mem.volatile_write_u32/u64` with optional write-masks that preserve read-only hardware bits; `mem.prefetch_read`/`prefetch_write` emit `PREFETCHT0..NTA`/`PRFM`, and `mem.stream_store_u64!`/`stream_copy!` emit `MOVNTI`/`STNP` cache-bypassing stores."
          },
          {
            type: "code",
            lang: "dm",
            title: "Complete `no_alloc` low-level systems example: layout, bits, 128-bit math, MMIO & CPU cycles",
            doctest: true,
            code: "module LowLevelSystemsDemo\nno_alloc\n\nimport std.core.bits\nimport std.core.endian\nimport std.core.mmio\nimport std.core.cpu\n\n#[repr(C, align(64))]\nstruct CacheLineHeader\n  magic: UInt32\n  flags: UInt32\n  seq: UInt64\nend\n\ndef main -> Int64\n  assert Mem.size_of[CacheLineHeader]() == 64_u64\n  assert Mem.align_of[CacheLineHeader]() == 64_u64\n\n  # Hardware bit ops & double-width 128-bit arithmetic\n  rot = bits.rotl64(0x8000000000000001_u64, 1_u64)\n  assert rot == 3_u64\n  extracted = bits.pext64(0b10110100_u64, 0b11001100_u64)\n  assert extracted == 0b1001_u64\n  (lo, hi) = bits.widening_mul64(0x1_0000_0000_u64, 0x1_0000_0000_u64)\n  assert lo == 0_u64 && hi == 1_u64\n  (sum, carry) = bits.carrying_add64(UInt64::MAX, 1_u64, false)\n  assert sum == 0_u64 && carry\n\n  # Masked MMIO register (upper 8 bits read-only)\n  ctrl = MmioReg32.with_mask(0x40020000_u64, 0xA5000000_u32, 0x00FFFFFF_u32)\n  ctrl.write_field!(4_u32, 4_u32, 0x9_u32)\n  assert ctrl.read_field(4_u32, 4_u32) == 0x9_u32\n  assert (ctrl.read & 0xFF000000_u32) == 0xA5000000_u32\n\n  # Hardware cycle counter & spin-wait hint\n  t0 = cpu.cycles\n  cpu.spin_hint\n  assert cpu.cycles >= t0\n  0\nend",
            caption: "100% `no_alloc` and verified with `dm check`. Exercises `#[repr(C, align(64))]`, `Mem.size_of`/`align_of`, `std.core.bits`, `MmioReg32`, and `std.core.cpu`."
          },
          {
            type: "p",
            text: "For zero-copy, alignment-safe binary protocol parsing, `std.core.endian` provides bounds-checked readers over `Bytes`—for instance, `endian.try_read_be_u32(buf, off)` checks `off <= buf.size && buf.size - off >= 4` and returns `Option[UInt32]` (`None` on truncated frames), while `endian.read_be_u32(buf, off)` expects pre-validated offsets and `endian.write_be_u32(val)` returns a zero-alloc `FixedArray[UInt8, 4]`."
          },
          {
            type: "h3",
            text: "Cache Prefetching, Non-Temporal Stores & Hardware CRC32C"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`mem.prefetch_read(ptr, locality)` & `mem.prefetch_write(ptr, locality)`:** hint the memory controller (`PREFETCHT0..NTA` / `PREFETCHW` on x86_64, `PRFM` on ARM64) before touching the next hash bucket or ring slot.",
              "**`mem.stream_store_u64!(ptr, val)`, `stream_store_u128!(ptr, val)` & `stream_copy!(dst, src, len)`:** bypass L1/L2 caches (`MOVNTI` / `STNP`) when writing large framebuffers, WAL segments, or DMA payloads you will not immediately re-read.",
              "**`cpu.cycles` & `cpu.spin_hint`:** read hardware cycle counters (`RDTSC` / `CNTVCT_EL0`) for nanosecond micro-profiling and emit `PAUSE`/`YIELD` inside spin-wait loops (paired with formally verified `cpu.backoff_next`).",
              "**`std.core.checksum`:** computes IEEE CRC-32, hardware-accelerated CRC-32C (SSE4.2 / ARMv8 CRC via `dispatch cpu`), xxHash64, and SipHash-2-4 with zero heap allocations."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Simulated vs. real hardware MMIO & memory fences after streaming stores",
            text: "`MmioReg32`/`MmioReg64` are safe in-memory simulated models for host tests and formal proofs; for real volatile reads/writes to hardware addresses use `HwMmioReg32`/`HwMmioReg64` inside a `trusted` boundary. Furthermore, because `mem.stream_store_*` and `stream_copy!` bypass normal cache coherence, always issue an explicit memory fence (e.g., an `ORDER_RELEASE` atomic fence / `SFENCE`) before subsequent normal reads expect to observe the written data."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What does `#[repr(C, align(64))]` guarantee on a Demantoid struct?",
        options: [
          "The struct is allocated on the heap in 64-byte chunks",
          "Field order matches C11 ABI rules and the struct's alignment and stride are rounded up to 64 bytes (ideal for preventing cache-line false sharing)",
          "Every field inside the struct becomes a 64-bit integer",
          "The struct can only be used inside `trusted` blocks"
        ],
        answerIndex: 1,
        explanation: "`#[repr(C)]` fixes C11 field ordering and padding, while `align(64)` aligns instances to 64-byte cache-line boundaries—inspectable at compile time via `Mem.size_of[T]()` and `Mem.align_of[T]()`."
      },
      {
        question: "How do you invert all bits of a `UInt32` value `x` in Demantoid?",
        options: [
          "`~x`",
          "`!x`",
          "`x ^ 0xFFFFFFFF_u32`",
          "`Bits.not(x)`"
        ],
        answerIndex: 2,
        explanation: "Demantoid omits unary `~` to avoid width ambiguity; bitwise inversion is written explicitly with XOR masks like `x ^ 0xFFFFFFFF_u32`."
      },
      {
        question: "When should you prefer `mem.stream_store_u64!` / `mem.stream_copy!` over a normal memory store?",
        options: [
          "For small hot stack variables read on every loop iteration",
          "When writing large DMA buffers, logs, or framebuffers that will not be read back soon, avoiding L1/L2 cache pollution",
          "Only when compiling to Wasm32",
          "Whenever you need atomic thread synchronization"
        ],
        answerIndex: 1,
        explanation: "Non-temporal streaming stores (`MOVNTI` on x86_64, `STNP` on ARM64) bypass L1/L2 caches so bulk writes do not evict hot working sets."
      },
      {
        question: "What is the role of the `write_mask` parameter in `MmioReg32.with_mask` and `HwMmioReg32.with_mask`?",
        options: [
          "It encrypts the register value before writing to hardware",
          "It preserves read-only / reserved hardware bits by masking writes to only the writable bit positions",
          "It disables volatile memory ordering",
          "It automatically converts little-endian values to big-endian"
        ],
        answerIndex: 1,
        explanation: "Hardware control registers frequently mix read-only status bits with writable configuration fields; `write_mask` guarantees read-modify-write operations (`write!`, `write_field!`, `set_bits!`) never clobber protected bits."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 4.3: NATIVE SIMD, `dispatch cpu`, `#[multiversion]` & `saturating do`
  // ===========================================================================
  {
    slug: "simd-and-cpu-dispatch",
    part: "bloque-4",
    number: "4.3",
    title: "Native SIMD, `dispatch cpu`, `#[multiversion]` & `saturating do`",
    shortTitle: "SIMD & CPU Dispatch",
    level: "Advanced",
    readMinutes: 17,
    cardSummary:
      "Write portable, zero-overhead SIMD using native `Vec[T, N]` (`u8x16`..`f64x4`), `for bit in mask.ones` (`TZCNT`+`BLSR`), hardware-saturating `saturating do` blocks, runtime `dispatch cpu`, and automatic `#[multiversion]` function cloning.",
    summary:
      "Demantoid treats SIMD and runtime ISA specialization as first-class language features: native LLVM vector types (`u8x16` through `f64x4`), `.shuffle`, `.bitmask`, `.dot_i8x16`, zero-alloc bit-iteration via `mask.ones`, `saturating do` blocks, `dispatch cpu`, `#[target_feature]`, and `#[multiversion]`.",
    badges: ["Vec[T, N]", "saturating do", "dispatch cpu", "#[multiversion]", "TZCNT+BLSR"],
    sections: [
      {
        id: "native-simd-vectors",
        title: "Native `Vec[T, N]` Types (`u8x16`..`f64x4`) & `for bit in mask.ones`",
        blocks: [
          {
            type: "concept",
            why: "Auto-vectorizers are fragile on branchy parsers, byte scanners (like JSON/CSV/UTF-8), and quantized dot products, while raw vendor intrinsics (`_mm256_movemask_epi8`, `vqtbl1q_u8`) lock your code to a single CPU architecture.",
            when: "Use Demantoid's native vector types (`u8x16`, `u8x32`, `i8x16`, `i32x4`, `f32x4`, `f64x4`, `u64x4`, or generic `Vec[T, N]`) whenever you want deterministic SIMD codegen across x86_64 (SSE/AVX2/AVX-512), ARM64 (NEON/dotprod), and Wasm SIMD.",
            how: "Native vectors compile directly to LLVM `<N x T>` register values. Comparisons produce lane masks whose `.bitmask` extracts a scalar integer (`PMOVMSKB` / NEON mask), and `for bit in mask.ones` compiles to a zero-alloc `TZCNT` + `BLSR` (`mask &= mask - 1`) loop."
          },
          {
            type: "table",
            caption: "Core operations on native `Vec[T, N]` vectors",
            headers: ["Operation", "Example", "Hardware Lowering"],
            rows: [
              ["Broadcast (`.splat`)", "`u8x16.splat(44_u8)` / `f64x4.splat(0.5)`", "`VPBROADCASTB` / `DUP`"],
              ["Memory `.load` / `.store`", "`u8x32.load(ptr, off)` / `v.store(ptr, off)`", "Unaligned vector load/store (`VMOVDQU` / `LD1`)"],
              ["Lane arithmetic & FMA", "`a + b`, `a * b`, `a.fma(b, c)`, `a.min(b)`", "`VFMADD213PD` / `FMLA`"],
              ["Dynamic LUT `.shuffle`", "`table.shuffle(indices)` (`u8x16`)", "`PSHUFB` (x86_64 SSSE3/AVX2) / `TBL` (ARM64 NEON)"],
              ["Compare & `.bitmask`", "`mask = (v == needle).bitmask`", "`PCMPEQB` + `PMOVMSKB` / `CMEQ` + NEON mask"],
              ["Set-bit iteration", "`for bit in mask.ones ... end`", "`TZCNT` (`@llvm.cttz`) + `BLSR` (`m & (m - 1)`)"],
              ["Quantized `.dot_i8x16`", "`a.dot_i8x16(b)` -> `Int32`", "`SDOT` (ARM64 dotprod) / `VPMADDUBSW` (x86_64)"]
            ]
          },
          {
            type: "p",
            text: "Combining `.load`, lane comparison `(v == needle).bitmask`, and `for bit in mask.ones` gives you `simdjson`-style structural scanning in clean, readable Demantoid with zero raw intrinsics:"
          },
          {
            type: "code",
            lang: "dm",
            title: "SIMD byte-scanning pattern: `.bitmask` + zero-alloc `for bit in mask.ones`",
            code: "# Scan 16 bytes at once for JSON structural delimiters (',' = 44, ':' = 58)\nv = u8x16.load(ptr, offset)\nmask = ((v == 44_u8) | (v == 58_u8)).bitmask\nfor bit in mask.ones\n  pos = offset + bit.to_i64\n  record_token_pos!(pos)\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Non-multiple buffer tails & 256-bit vectors on CPUs without AVX2",
            text: "When a buffer's length is not a multiple of 16 or 32, always guard the SIMD loop with `offset + lanes <= buf.size` (never load past `buf.size`) and handle the remaining bytes with a **scalar tail loop** (`while i < n`). If you use 256-bit vectors (`u8x32` or `f64x4`) on a CPU without AVX2, LLVM automatically legalizes and splits each operation into 128-bit instructions—no `SIGILL` crash."
          }
        ]
      },
      {
        id: "saturating-arithmetic-blocks",
        title: "Hardware-Saturating Arithmetic (`saturating do ... end`)",
        blocks: [
          {
            type: "concept",
            why: "Image blending, audio mixing, and pixel SAD (Sum of Absolute Differences) require clamping overflows to `0` or `MAX` instead of wrapping or trapping. Writing per-lane `if` branches destroys SIMD throughput.",
            when: "Wrap unsigned or signed integer/vector additions and subtractions in `saturating do ... end` whenever clamping semantics are desired.",
            how: "Inside `saturating do`, `+` and `-` lower directly to LLVM's `@llvm.uadd.sat`, `@llvm.sadd.sat`, `@llvm.usub.sat`, and `@llvm.ssub.sat` intrinsics—compiling to single instructions like `PADDUSB` / `PSUBUSB` (x86_64) or `UQADD` / `UQSUB` (ARM64)."
          },
          {
            type: "code",
            lang: "dm",
            title: "Branchless SIMD pixel clamping & 16-lane SAD using `saturating do`",
            code: "# 1. Clamp brightness boost to 255 across 16 UInt8 pixels in 1 instruction (PADDUSB / UQADD)\nbrightened = saturating do\n  pixels + u8x16.splat(32_u8)\nend\n\n# 2. Compute |a - b| across 16 UInt8 lanes in 3 instructions (PSUBUSB + PSUBUSB + POR)\ndiff = saturating do\n  (a - b) | (b - a)\nend"
          },
          {
            type: "p",
            text: "Note that `saturating do ... end` is strictly **lexical** and applies only to integer or SIMD vector `+` and `-` operations written directly inside the block: `*`, `/`, floating-point math, and helper functions called from inside keep their normal semantics."
          }
        ]
      },
      {
        id: "runtime-cpu-dispatch-and-multiversion",
        title: "Runtime CPU Dispatch (`dispatch cpu`), `#[target_feature]` & `#[multiversion]`",
        blocks: [
          {
            type: "concept",
            why: "Portable release binaries must run on baseline x86_64-v1 or ARMv8-A CPUs, yet leaving AVX2, FMA, AES-NI, or NEON dotprod unused sacrifices 2x–8x throughput on modern servers and laptops.",
            when: "Use `#[multiversion(\"x86_64:avx2,fma\", \"aarch64:neon\")]` when the *same* algorithm simply benefits from wider target instructions/FMA; use `dispatch cpu` when different ISAs warrant *different* loop widths (e.g., 32-byte `u8x32` on AVX2 vs 16-byte `u8x16` on SSE2/NEON); use `#[target_feature(\"...\")]` on private helper kernels called behind a feature guard.",
            how: "At startup, the runtime caches hardware CPUID / `AT_HWCAP` bits into a 64-bit mask. `dispatch cpu` tests that cached mask in ~1 cycle and jumps to the specialized arm compiled with the corresponding LLVM target features. `#[multiversion]` automatically clones the function per ISA variant and emits a single cached dispatch stub."
          },
          {
            type: "code",
            lang: "dm",
            title: "Complete `no_alloc` SIMD example: `#[multiversion]`, `dispatch cpu`, `mask.ones`, `saturating do` & `dot_i8x16`",
            doctest: true,
            code: "module SimdDispatchDemo\nno_alloc\n\nimport std.core.simd\n\n#[multiversion(\"x86_64:avx2,fma\", \"aarch64:neon\")]\npub def dot_f64x4_pair(a: f64x4, b: f64x4) -> Float64\n  prod = a * b\n  lanes = prod.to_array\n  lanes[0] + lanes[1] + lanes[2] + lanes[3]\nend\n\npub def count_byte_matches(buf: Bytes, needle: UInt8) -> Int64\n  p = buf.as_ptr\n  n = buf.size\n  hits = 0\n  i: Size = 0_u64\n  dispatch cpu\n    when x86_64(\"avx2\")\n      while i + 32_u64 <= n\n        v = u8x32.load(p, i.to_i64)\n        mask = (v == needle).bitmask\n        for _bit in mask.ones\n          hits += 1\n        end\n        i += 32_u64\n      end\n    when aarch64(\"neon\")\n      while i + 16_u64 <= n\n        v = u8x16.load(p, i.to_i64)\n        mask = (v == needle).bitmask\n        for _bit in mask.ones\n          hits += 1\n        end\n        i += 16_u64\n      end\n    else\n      while i + 16_u64 <= n\n        v = u8x16.load(p, i.to_i64)\n        mask = (v == needle).bitmask\n        for _bit in mask.ones\n          hits += 1\n        end\n        i += 16_u64\n      end\n  end\n  while i < n\n    hits += 1 if buf.byte_at(i) == needle\n    i += 1_u64\n  end\n  hits\nend\n\ndef main -> Int64\n  # Saturating vector arithmetic (@llvm.uadd.sat.v16i8 / usub.sat.v16i8)\n  a = u8x16.splat(250_u8)\n  b = u8x16.splat(30_u8)\n  clamped = saturating do\n    a + b\n  end\n  assert clamped.to_array[0] == 255_u8\n\n  # Quantized int8 dot product (SDOT / VPMADDUBSW)\n  assert simd.dot_i8x16(i8x16.splat(2_i8), i8x16.splat(3_i8)) == 96_i32\n\n  # SIMD byte match scan using bitmask + mask.ones\n  assert count_byte_matches(\"alpha,beta,gamma,delta\".as_bytes, 44_u8) == 3\n  0\nend",
            caption: "100% `no_alloc` and verified with `dm check`. Demonstrates `#[multiversion]`, runtime `dispatch cpu` (AVX2 32-byte vs NEON 16-byte), `mask.ones`, `saturating do`, and `dot_i8x16`."
          },
          {
            type: "compare",
            leftTitle: "`#[multiversion]` (same source, multi-ISA clones)",
            leftLang: "dm",
            leftCode: "# Compiler clones the body for AVX2+FMA, NEON,\n# and baseline, dispatching once via CPUID/HWCAP\n#[multiversion(\"x86_64:avx2,fma\", \"aarch64:neon\")]\npub def axpy(a: Float64, x: Array[Float64], mut y: Array[Float64])\n  i: Size = 0_u64\n  while i < x.size\n    y[i] = a * x[i] + y[i]\n    i += 1_u64\n  end\nend",
            rightTitle: "`#[target_feature]` + explicit `dispatch cpu`",
            rightLang: "dm",
            rightCode: "# Use when arms have different vector widths or algorithms\n#[target_feature(\"avx2\")]\ndef scan_avx2(p: RawPtr, n: Size, b: UInt8) -> Int64\n  # 32-byte u8x32 loop\n  0\nend\n\npub def scan(buf: Bytes, b: UInt8) -> Int64\n  dispatch cpu\n    when x86_64(\"avx2\") then scan_avx2(buf.as_ptr, buf.size, b)\n    else simd.find_byte(buf, b)\n  end\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Mandatory `else` fallback & never call `#[target_feature]` unguarded",
            text: "In `dispatch cpu`, the `else` fallback branch is **mandatory**, guaranteeing portability when no optional SIMD extension is available. Never call a `#[target_feature(\"avx2\")]` function directly outside a matching `dispatch cpu` guard—executing unguarded AVX2 instructions on older CPUs traps immediately with `SIGILL`."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What LLVM/hardware loop does `for bit in mask.ones` compile to when iterating over a SIMD comparison `.bitmask`?",
        options: [
          "It allocates an `Array[UInt64]` on the heap with every set bit index",
          "A zero-allocation loop using `TZCNT` (`@llvm.cttz`) to read the lowest set bit and `BLSR` (`mask & (mask - 1)`) to clear it",
          "A fixed 64-iteration loop checking every bit position sequentially",
          "A POSIX pthread parallel reduction"
        ],
        answerIndex: 1,
        explanation: "`mask.ones` is a compiler-recognized zero-alloc bit iterator that executes only once per set bit using trailing-zero count (`TZCNT`/`CTZ`) and lowest-set-bit reset (`BLSR`)."
      },
      {
        question: "What happens to `+` and `-` inside a `saturating do ... end` block?",
        options: [
          "They wrap modulo `2^N` silently",
          "They trap and abort the program on overflow",
          "They compile to hardware saturating intrinsics (`@llvm.uadd.sat`/`sadd.sat`/`usub.sat`/`ssub.sat`), clamping at `0`/`MIN`/`MAX`",
          "They automatically widen integers to `UInt128`"
        ],
        answerIndex: 2,
        explanation: "`saturating do` lowers integer and SIMD vector `+`/`-` directly to LLVM's saturating arithmetic intrinsics (e.g., `PADDUSB`/`UQADD`), enabling branchless clamping."
      },
      {
        question: "When is `dispatch cpu` preferred over `#[multiversion(...)]`?",
        options: [
          "When you want the exact same scalar loop recompiled with different LLVM target flags",
          "When different CPU ISAs should execute structurally different algorithms or vector widths (such as 32-byte `u8x32` on AVX2 vs 16-byte `u8x16` on NEON)",
          "When targeting bare-metal `no_alloc` code (`#[multiversion]` is forbidden in `no_alloc`)",
          "When calling C libraries over FFI"
        ],
        answerIndex: 1,
        explanation: "`#[multiversion]` clones one identical function body per target feature set; `dispatch cpu` lets each `when` arm choose a distinct vector width (`u8x32` vs `u8x16`) or algorithm."
      },
      {
        question: "What does `a.dot_i8x16(b)` compute and how does it lower on modern CPUs?",
        options: [
          "A 16-lane floating-point dot product returning `Float64`",
          "A quantized 16-lane signed `Int8` dot product returning `Int32`, lowering to ARM64 `SDOT` or x86_64 `VPMADDUBSW`",
          "A bitwise XOR reduction across 16 bytes",
          "A string comparison returning `Bool`"
        ],
        answerIndex: 1,
        explanation: "`dot_i8x16` accelerates INT8 quantized inference and signal processing by mapping directly to hardware 8-bit dot-product instructions."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 4.4: FIRST-CLASS C FFI (`extern_spec`, `trusted`) & `dm audit`
  // ===========================================================================
  {
    slug: "c-ffi-and-audit",
    part: "bloque-4",
    number: "4.4",
    title: "First-Class C FFI (`extern_spec`, `trusted`) & `dm audit`",
    shortTitle: "C FFI & dm audit",
    level: "Advanced",
    readMinutes: 18,
    cardSummary:
      "Call C11 libraries safely across the DME / `libc` boundary using allocator-annotated `extern_spec`, `safe def`, ownership annotations (`borrows`, `consumes`, `out_owned`, `returns_owned`), RAII wrappers in `std.os.ffi`, `#[extern_c(no_unwind)]`, `sandbox: :process`, and `dm audit --strict-ffi`.",
    summary:
      "Demantoid enforces a strict, machine-auditable boundary between its DME allocator and external C libraries: `extern_spec` declares allocator, sandbox, and ownership contracts; `trusted` isolates raw pointer operations; `std.os.ffi` provides move-only RAII wrappers (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`, `CString`); runtime guards trap cross-allocator frees; and `dm audit --strict-ffi` + `specs.lock` seal the entire TCB.",
    badges: ["extern_spec", "trusted", "CAllocBuf / DmeRawBuf", "sandbox: :process", "dm audit --strict-ffi"],
    sections: [
      {
        id: "extern-spec-and-trusted-tcb",
        title: "The Auditable TCB Boundary: `extern_spec`, DME vs `libc` & `trusted`",
        blocks: [
          {
            type: "concept",
            why: "Demantoid objects (`String`, `Array`, `Map`, `Pool`) live in the Demantoid Memory Engine (DME), whereas C libraries allocate on `libc` (`malloc`/`free`) or custom heaps (`sqlite3_free`, `OPENSSL_free`). Mixing allocators or calling unchecked C code causes heap corruption, double-frees, and un-auditable security surfaces.",
            when: "Declare every external C function inside `extern_spec(\"lib\", link: \"...\", allocator: :libc | :dme | :custom(free: \"...\") | :none)` with explicit ownership annotations. Wrap non-`safe` C calls inside `trusted(reason: \"...\") do ... end`, and mark raw pointer APIs `pub trusted def` so callers must open a justified `trusted` block.",
            how: "`dm check` rejects calling any `extern_spec` function outside `trusted` unless it is marked `safe def` (verified to take/return no `RawPtr`/`CStr`) or declared with `sandbox: :process` / `:wasm`. `consumes` applies move semantics even to `RawPtr`, turning double-free into a compile-time error."
          },
          {
            type: "table",
            caption: "`extern_spec` allocator, sandbox, and ownership annotations",
            headers: ["Annotation", "Where", "Semantics & Compiler Enforcement"],
            rows: [
              ["`allocator: :libc \\| :dme \\| :custom(free: \"sym\") \\| :none`", "`extern_spec` header", "Declares which heap owns memory created or consumed by this C library; sealed into `specs.lock`."],
              ["`sandbox: :none \\| :wasm \\| :process`", "`extern_spec` header", "Selects in-process (Tier 0, requires `trusted`) vs isolated execution (no `trusted` needed for memory safety)."],
              ["`safe def`", "`extern_spec` method", "Opt-in callable without `trusted`; `dm check` rejects `safe def` if any parameter or return type contains `RawPtr` or `CStr`."],
              ["`borrows` / `borrows_mut`", "Parameter", "C reads (`const T*`) or mutates (`T*`) the buffer for the duration of the call without taking ownership."],
              ["`consumes` / `consumes(allocator: ...)`", "Parameter", "Transfers ownership to C (move semantics). Reusing the variable after the call is a compile-time use-after-move error."],
              ["`out_owned(non_null \\| on: ..., destructor: \"...\")`", "Parameter (`T**`)", "Declares an out-parameter that receives an owned C handle (even on error when `non_null`, e.g. `sqlite3_open_v2`)."],
              ["`returns_owned(allocator: ..., destructor: \"...\", nullable: true)`", "Return", "C allocates and transfers ownership to Demantoid; must be freed with the matching allocator/destructor."],
              ["`borrows_from(param)` / `borrows_static`", "Return", "Returned pointer is borrowed from `param` or immortal static memory—never pass to `free`."]
            ]
          },
          {
            type: "compare",
            leftTitle: "C11 header (`libc` & `sqlite3`)",
            leftLang: "c",
            leftCode: "int    abs(int x);\nsize_t strlen(const char *s);\nchar  *strdup(const char *s);\nvoid   free(void *ptr);\n\nint sqlite3_open_v2(const char *path, sqlite3 **db,\n                    int flags, const char *vfs);\nconst char *sqlite3_errmsg(sqlite3 *db);\nconst char *sqlite3_libversion(void);",
            rightTitle: "Demantoid `extern_spec` with allocator & ownership contracts",
            rightLang: "dm",
            rightCode: "extern_spec(\"libc\", allocator: :libc)\n  safe def c_abs(x: Int32) -> Int32 as \"abs\"\n  def c_strlen(borrows s: CStr) -> Size as \"strlen\"\n  def c_strdup(borrows s: CStr)\n    -> returns_owned(allocator: :libc, nullable: true) RawPtr as \"strdup\"\n  def c_free(consumes(allocator: :libc) p: RawPtr) as \"free\"\nend\n\nextern_spec(\"sqlite3\", link: \"sqlite3\",\n            allocator: :custom(free: \"sqlite3_free\"))\n  def open_v2(borrows path: CStr,\n              out_owned(non_null, destructor: \"sqlite3_close_v2\") mut db: RawPtr,\n              flags: Int32, borrows vfs: RawPtr) -> Int32 as \"sqlite3_open_v2\"\n  def errmsg(borrows db: RawPtr) -> borrows_from(db) CStr as \"sqlite3_errmsg\"\n  def libversion -> borrows_static CStr as \"sqlite3_libversion\"\nend"
          },
          {
            type: "p",
            text: "Notice the distinction between `trusted(reason: \"...\") def` and `pub trusted def`: a function with `trusted(reason: \"...\")` justifies and encapsulates its own TCB boundary (so callers invoke it safely), whereas a `pub trusted def` (without `reason:`) pushes the safety obligation to the caller, requiring every call site to live inside a justified `trusted(reason: \"...\") do ... end` block. Crucially, `trusted` **never disables type checking or MVS exclusivity**. Whenever a C function annotated `nullable: true` can return `NULL`, always check `ffi.null?(ptr)` before dereferencing (and wrap valid pointers immediately in `Option`/`Result`, `CAllocBuf`, or `ForeignHandle`); C errors reported via `errno` can be inspected through `std.os.ffi`/libc helpers and mapped to `IoError` or `Result`."
          }
        ]
      },
      {
        id: "std-os-ffi-and-raii-handles",
        title: "Allocator-Typed RAII Wrappers in `std.os.ffi` & Zero-Alloc `String.as_cstr`",
        blocks: [
          {
            type: "concept",
            why: "Exposing raw `RawPtr` values across APIs invites null dereferences, allocator mismatches, silent leaks on early `return`/`try`, and double-free vulnerabilities.",
            when: "Use `CAllocBuf` for `libc`-allocated buffers, `DmeRawBuf` for DME-allocated raw buffers, `CString.try_new` for NUL-validated strings, `ForeignHandle` for custom C destructors (`transfer_if!` for conditional C ownership transfer), and `OutSlot` for C `T**` out-parameters.",
            how: "All wrappers in `std.os.ffi` are move-only structs with deterministic `impl Drop` cleanup that nullify their internal pointer on `free!`, `close!`, or `into_raw!`. Because `CAllocBuf` and `DmeRawBuf` are distinct types, passing a DME buffer to `libc::free` is rejected at compile time (see [No-Alloc & DME](#guide/no-alloc-and-dme) for DME's slab/page architecture)."
          },
          {
            type: "table",
            caption: "Allocator-typed RAII wrappers in `std.os.ffi`",
            headers: ["Type in `std.os.ffi`", "Allocator / Role", "Key Operations"],
            rows: [
              ["`CAllocBuf`", "`:libc` heap (RAII `Drop` → `ffi.free`)", "`alloc`, `from_raw` (rejects DME pointers), `realloc!`, `as_ptr`, `into_raw!`, `free!`"],
              ["`DmeRawBuf`", "`:dme` heap (RAII `Drop` → `dm_rt_dme_free`)", "`alloc`, `from_raw` (requires `dme_owns_ptr?`), `realloc!`, `usable_size`, `as_ptr`, `into_raw!`"],
              ["`CString`", "Validated C string (0 interior `\\0` bytes)", "`try_new(s)` → `Result[CString, String]`, `as_cstr`, `as_str`, `len`"],
              ["`ForeignHandle`", "Opaque C handle with `Fn(RawPtr)` destructor", "`from_raw(ptr, dtor)`, `as_ptr`, `into_raw!`, `transfer_if!(ok)`, `close!`"],
              ["`OutSlot`", "`NULL`-initialized container for `T**` out-params", "`empty`, `null?`, `get`, `set!`, `take_raw!`"]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Safe FFI with `safe def`, `CAllocBuf`, `DmeRawBuf`, `CString`, `ForeignHandle` & `OutSlot`",
            doctest: true,
            code: "module SafeFfiRaiiDemo\n\nimport std.os.ffi\n\nextern_spec(\"libm\", link: \"m\", allocator: :none)\n  safe def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\ndef noop_dtor(p: RawPtr)\n  _ = p\nend\n\ndef main -> Int64\n  # 1. `safe def` (pointer-free C math) requires no `trusted` block\n  assert libm.c_hypot(3.0, 4.0) == 5.0\n\n  # 2. Disjoint allocator-typed RAII buffers (`libc` vs DME)\n  match CAllocBuf.alloc(64_u64)\n    when Some(cbuf)\n      assert !ffi.dme_owns_ptr?(cbuf.as_ptr)\n      assert cbuf.realloc!(128_u64)\n      trusted(reason: \"write within 128-byte CAllocBuf\") do\n        ffi.write_u64!(cbuf.as_ptr, 0_u64, 0x1234_5678_u64)\n        assert ffi.read_u64(cbuf.as_ptr, 0_u64) == 0x1234_5678_u64\n      end\n    when None then return 1\n  end\n\n  match DmeRawBuf.alloc(32_u64)\n    when Some(dbuf)\n      assert ffi.dme_owns_ptr?(dbuf.as_ptr)\n      assert dbuf.usable_size >= 32_u64\n    when None then return 1\n  end\n\n  # 3. Validated NUL-free CString & OutSlot / ForeignHandle (panic-free)\n  assert CString.try_new(\"bad\\0str\").err?\n  cs = CString.try_new(\"Demantoid\") or return 1\n  assert ffi.c_strlen(cs.as_str) == 9_u64\n\n  slot = OutSlot.empty\n  assert slot.null?\n\n  match CAllocBuf.alloc(16_u64)\n    when Some(tmp)\n      raw = trusted(reason: \"hand off CAllocBuf pointer to ForeignHandle\") { tmp.into_raw! }\n      fh_opt = trusted(reason: \"wrap non-null raw handle\") { ForeignHandle.from_raw(raw, noop_dtor) }\n      match fh_opt\n        when Some(fh)\n          assert fh.valid?\n          # Conditional transfer (e.g. SSL_CTX_add_extra_chain_cert): disarm Drop on success\n          assert fh.transfer_if!(true)\n          trusted(reason: \"release manually after transfer_if! disarmed Drop\") { ffi.free(raw) }\n        when None\n          trusted(reason: \"release raw pointer if handle creation failed\") { ffi.free(raw) }\n          return 1\n      end\n    when None then return 1\n  end\n  0\nend",
            caption: "Verified with `dm check` (panic-free). `CAllocBuf`, `DmeRawBuf`, `CString`, `OutSlot`, and `ForeignHandle` automatically clean up on every exit path with zero manual `free` boilerplate."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Never call `.as_cstr` on a borrowed `StrView`",
            text: "Every owned `String` maintains a native trailing `\\0` byte (exposing `CStr` in O(1)), whereas a `StrView` sub-slice may not be NUL-terminated. `dm check` rejects `view.as_cstr` at compile time—use `CString.try_new(view)` (which also rejects interior `\\0` bytes) or `view.to_string.as_cstr` (see [Strings & Views](#guide/strings-and-views)). Use `cs.as_str` (`StrView`) for safe `std.os.ffi` wrappers like `ffi.c_strlen(cs.as_str)` and `cs.as_cstr` / `owned.as_cstr` (NUL-terminated `CStr`) when calling raw `extern_spec` C symbols."
          },
          {
            type: "callout",
            kind: "info",
            title: "Leaks with raw `returns_owned` pointers & failure-safe `CAllocBuf.realloc!`",
            text: "A raw `RawPtr` returned by `returns_owned` does **not** auto-free on scope exit—pair it immediately with `defer { ... }` or wrap it in `CAllocBuf.from_raw` / `ForeignHandle.from_raw` (`impl Drop`). Moreover, unlike raw C `p = realloc(p, n)` (which leaks `p` on OOM), if `CAllocBuf.realloc!` returns `false` it preserves the original valid buffer intact so nothing leaks."
          }
        ]
      },
      {
        id: "callbacks-dme-hooks-and-sandbox",
        title: "Callbacks (`#[extern_c(no_unwind)]`), DME Hooks, Runtime Traps & `sandbox: :process`",
        blocks: [
          {
            type: "concept",
            why: "Real-world C libraries invoke callbacks back into Demantoid (`qsort`, `libexpat`, OpenSSL ALPN), accept custom allocator hooks (`zlib`, `sqlite3`, `libexpat`), and—when parsing untrusted inputs—can crash with `SIGSEGV` or hang indefinitely.",
            when: "Annotate C-callable Demantoid functions with `#[extern_c(no_unwind)]`; route C library allocations through DME hooks inside `DmeScopedCTracker` to verify zero leaks; run with `DM_ALLOC_DEBUG=1` in tests to catch double-frees and use-after-free; and isolate untrusted C parsers with `extern_spec(..., sandbox: :process)` and `run_process_sandbox`.",
            how: "`#[extern_c(no_unwind)]` guarantees LLVM `nounwind` across the C ABI boundary. At runtime, `dm_rt_ffi_free` runs an O(1) lock-free `dme_owns_ptr` check (even in `--release`) and aborts with `[DME FFI TRAP]` if a DME pointer is ever passed to `libc::free`. `run_process_sandbox` executes C code in an isolated child process with memory/CPU/timeout limits and copies output back as `TaintedBytes` (copy-on-verify)."
          },
          {
            type: "code",
            lang: "dm",
            title: "C callbacks (`#[extern_c(no_unwind)]`), `DmeScopedCTracker`, and `sandbox: :process`",
            doctest: true,
            code: "module FfiCallbacksAndSandboxDemo\n\nimport std.os.ffi\n\n# 1. C-ABI callback guaranteed `nounwind` (safe to pass to qsort / libexpat / OpenSSL)\n#[extern_c(no_unwind)]\npub trusted def cmp_i64(a: RawPtr, b: RawPtr) -> Int32\n  va = ffi.read_u64(a, 0_u64)\n  vb = ffi.read_u64(b, 0_u64)\n  if va < vb\n    -1_i32\n  elsif va > vb\n    1_i32\n  else\n    0_i32\n  end\nend\n\n# 2. Sandboxed extern_spec (Tier 2): callable without `trusted`\nextern_spec(\"untrusted_codec\", sandbox: :process)\n  def probe_header(version: Int32) -> Int32\nend\n\n# 3. Validate untrusted output copied from `run_process_sandbox` (copy-on-verify)\ndef handle_sandbox_result(res: SandboxResult) -> Result[Array[UInt8], String]\n  match res\n    when SandboxResult::Ok(tainted, rc)\n      return Err(\"worker failed with code #{rc}\") if rc != 0_i32\n      tainted.verify_non_empty(65536)\n    when SandboxResult::Crashed    then Err(\"sandboxed C worker crashed (SIGSEGV/SIGABRT)\")\n    when SandboxResult::Timeout    then Err(\"sandboxed C worker exceeded timeout\")\n    when SandboxResult::SpawnError then Err(\"failed to spawn sandbox worker\")\n  end\nend\n\ndef main -> Int64\n  # Track DME allocations made via `dm_rt_dme_{malloc,realloc,free,zalloc,zfree}` hooks\n  tracker = DmeScopedCTracker.begin\n  assert tracker.live_count == 0\n  assert tracker.finish! == 0\n  0\nend",
            caption: "Verified with `dm check`. `run_process_sandbox` isolates crashes (`SIGSEGV`) and infinite loops (`Timeout`) so the parent Demantoid process and its DME heap remain intact."
          },
          {
            type: "table",
            caption: "Runtime memory safety guards across DME and C",
            headers: ["Mechanism", "Activation", "What It Catches"],
            rows: [
              ["`[DME FFI TRAP]` (`dme_owns_ptr`)", "Always active (including `--release`)", "Calling `libc::free` / `ffi.free` on a DME-owned pointer (including interior pointers in `HugeSegment`) aborts deterministically before corrupting `libc`."],
              ["`DM_ALLOC_DEBUG=1` (`DmeProfile::Debug`)", "Opt-in via env var or profile", "Deterministic `[DME DEBUG TRAP] double-free`, `0xCD`/`0xDD` poisoning, and per-thread FIFO quarantine detecting write-after-free from C."],
              ["`DmeScopedCTracker` + `dm_rt_dme_*` hooks", "Per-scope in `std.os.ffi`", "Routes C libraries with allocator hooks (`zlib`, `libexpat`, `sqlite3`) into DME and verifies exact `0` live blocks / `0` live bytes on teardown."],
              ["`run_process_sandbox` (`sandbox: :process`)", "Per-call for untrusted C", "OS process isolation (`fork` + `RLIMIT_AS`/`RLIMIT_CPU` + `poll` timeout + `SIGKILL`) with copy-on-verify `TaintedBytes`."]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "`#[extern_c(no_unwind)]`, `DmeScopedCTracker.finish!` & `run_process_sandbox` arguments",
            text: "`#[extern_c(no_unwind)]` guarantees that any fatal trap inside a Demantoid callback aborts deterministically rather than unwinding across C stack frames (preventing UB). `DmeScopedCTracker.finish!` returns the exact count of leaked DME blocks (`0` when clean), ideal for test and CI leak assertions. In `ffi.run_process_sandbox(worker_fn, payload, max_out_bytes, timeout_ms, mem_limit_mb, cpu_limit_secs)`, the 4 numeric arguments configure: maximum output bytes, wall-clock timeout in milliseconds, virtual memory cap in MB (`RLIMIT_AS`), and CPU-time cap in seconds (`RLIMIT_CPU`); output returns wrapped in `TaintedBytes`—untrusted external bytes that must be validated via `verify_non_empty`/`verify_max_len` before use."
          }
        ]
      },
      {
        id: "linking-c-and-dm-audit",
        title: "Linking C Sources (`--c-src`, `-L`, `-l`) & Auditing the TCB (`dm audit --strict-ffi`)",
        blocks: [
          {
            type: "concept",
            why: "Security-critical teams need a single, deterministic way to compile bundled C sources alongside Demantoid modules and enforce in CI that no unreviewed `trusted` block, silent allocator change, or unsafe public `RawPtr` function enters a release.",
            when: "Pass `--c-src <file.c>` to compile and link C11 sources directly with `dm build` or `dm run`, `-L <dir>` and `-l <lib>` for prebuilt system/vendor libraries, and run `dm audit --strict-ffi <file.dm> [--json]` alongside `dm verify --check-lock specs/specs.lock` in CI.",
            how: "`dm audit` walks the entire transitive import graph, classifies `extern_spec` entries (`extern_spec` in-process vs `extern_spec_sandboxed`, with allocator metadata) alongside `trusted_fn` and `trusted_block` entries, and computes a deterministic SHA-256 `specs.lock` hash covering every FFI allocator, sandbox, and ownership annotation. `--strict-ffi` exits non-zero if any public non-`trusted` function exposes `RawPtr`."
          },
          {
            type: "code",
            lang: "bash",
            title: "Compiling C11 sources and running strict TCB audits",
            code: "# Compile & run Demantoid together with a C11 source file\ndm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm\n\n# Link against a prebuilt vendor library in /opt/vendor/lib\ndm build -O2 -L /opt/vendor/lib -l mycodec src/main.dm -o bin/app\n\n# Strict FFI TCB audit (fails if any non-trusted `pub def` exposes `RawPtr`)\ndm audit --strict-ffi std/os/ffi.dm\n\n# Machine-readable JSON report + specs.lock verification for CI\ndm audit --strict-ffi src/main.dm --json\ndm verify --check-lock specs/specs.lock src/main.dm"
          },
          {
            type: "code",
            lang: "text",
            title: "Sample output of `dm audit --strict-ffi std/os/ffi.dm`",
            code: "TCB Audit Report for std/os/ffi.dm (module=StdOsFfi)\n  verified functions: 8\n  total functions:    71\n  specs.lock hash:    sha256:...\n  trusted/extern TCB: 44 entries\n  FFI breakdown:      in_process=31 sandboxed=0 trusted_fn=10 trusted_block=3\n    - [extern_spec] libc::ffi_c_abs: external C/FFI contract from `libc` (alias `abs`), allocator: :libc, safe\n    - [extern_spec] libc::ffi_c_strlen: external C/FFI contract from `libc` (alias `strlen`), allocator: :libc\n    - [extern_spec] dm_rt::ffi_rt_dme_malloc: external C/FFI contract from `dm_rt` (alias `dm_rt_dme_malloc`), allocator: :dme"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why are `CAllocBuf` and `DmeRawBuf` distinct types in `std.os.ffi`, and what happens if a DME pointer is passed to `ffi.free` at runtime?",
        options: [
          "They are aliases for the same `RawPtr` type with no runtime checks",
          "`CAllocBuf` owns `libc` memory while `DmeRawBuf` owns DME memory, preventing mismatches at compile time; at runtime `dm_rt_ffi_free` runs an O(1) `dme_owns_ptr` check and aborts with `[DME FFI TRAP]`",
          "`DmeRawBuf` only works in `no_alloc` modules",
          "`CAllocBuf` is garbage-collected automatically"
        ],
        answerIndex: 1,
        explanation: "Type-level separation prevents cross-allocator frees at compile time, and the always-on O(1) `dme_owns_ptr` guard in `dm_rt_ffi_free` traps any raw DME pointer passed to `libc::free` before heap corruption can occur."
      },
      {
        question: "When can an `extern_spec` function be called without opening a `trusted(reason: \"...\")` block?",
        options: [
          "Whenever it takes fewer than three arguments",
          "Only when it is declared `safe def` (verified to have no `RawPtr`/`CStr` in its signature) or belongs to a sandboxed `extern_spec(..., sandbox: :process | :wasm)`",
          "Never—even pure integer C functions require `trusted`",
          "Whenever `import std.os.ffi` is present"
        ],
        answerIndex: 1,
        explanation: "`dm check` requires `trusted` for every in-process `extern_spec` call except pointer-free `safe def` functions and sandboxed `extern_spec` declarations."
      },
      {
        question: "How does `consumes` in an `extern_spec` parameter prevent double-free bugs?",
        options: [
          "It copies the pointed buffer before calling C",
          "It applies move semantics to the argument (even for `RawPtr`), so any subsequent use or second free is rejected by `dm check` as a use-after-move error",
          "It wraps the call in a mutex",
          "It zeroes the entire heap after the call"
        ],
        answerIndex: 1,
        explanation: "Marking a parameter `consumes` transfers ownership to C and marks the binding moved in `demantoid-typeck`, turning double-free into a compile-time error."
      },
      {
        question: "What does `dm audit --strict-ffi` check in addition to listing TCB entries and computing `specs.lock`?",
        options: [
          "It runs all C unit tests with `gcc`",
          "It classifies `in_process` vs `sandboxed` FFI entries with their allocators and fails with a non-zero exit code if any public non-`trusted` function exposes `RawPtr` in its signature",
          "It strips debug symbols from the compiled binary",
          "It disables `#[extern_c(no_unwind)]`"
        ],
        answerIndex: 1,
        explanation: "`dm audit --strict-ffi` ensures raw pointers cannot leak out of safe public APIs without being marked `pub trusted def` or wrapped in an owning RAII struct."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 4.5: DEMANTOID NATIVE DYNAMIC LIBRARIES (DLLD)
  // ===========================================================================
  {
    slug: "dlld-dynamic-libraries",
    part: "bloque-4",
    number: "4.5",
    title: "Demantoid Native Dynamic Libraries (DLLD)",
    shortTitle: "Dynamic Libraries (DLLD)",
    level: "Advanced",
    readMinutes: 18,
    cardSummary:
      "Ship closed-source `.so`, `.dylib`, and `.dll` libraries that preserve MVS ownership (`take`/`mut`/`borrow`), `linear view struct`, `no_alloc`, `verified` contracts, capabilities, and `specs_hash` via embedded `DMMETA v1`, `.dmh` headers, `dm inspect`, and `std.os.dynlib`.",
    summary:
      "Standard C shared libraries flatten your entire type system into untyped symbols. Demantoid Native Dynamic Libraries (DLLD) embed a bounds-checked `DMMETA v1` binary metadata section inside native OS shared libraries (ELF, Mach-O, PE), emit bodyless `.dmh` interface headers for closed-source compilation and formal verification, and provide `dm inspect` plus `std.os.dynlib` for policy-enforced runtime loading.",
    badges: ["DLLD", "DMMETA v1", ".dmh Headers", "dm inspect", "std.os.dynlib", "Linux/macOS/Windows"],
    sections: [
      {
        id: "dlld-what-and-why",
        title: "Why DLLD? Preserving Demantoid Semantics Across Binary Boundaries",
        blocks: [
          {
            type: "concept",
            why: "A plain C dynamic library (`--shared` with `#[export]`) works well when called from C, Python, or Rust, but it strips away everything that makes Demantoid safe: MVS ownership modes (`borrow`, `mut`, `take`), `linear view struct` linearity, `no_alloc` guarantees, formal `requires`/`ensures` contracts, capability bitmasks, and `specs.lock` hashes.",
            when: "Use DLLD (`dm build --shared --dm-abi`) whenever you distribute closed-source Demantoid libraries, load hot-swappable native plugins with security policies, or want callers to run `dm verify` and MVS/linear checks against a binary library without shipping `.dm` source code.",
            how: "When compiled with `--dm-abi` (or `#[export_dm]`), LLVM embeds a `DMMETA v1` binary blob into an OS-native section (`.demantoid.meta` on Linux/ELF, `__DATA,__dm_meta` on macOS/Mach-O, `.dmmeta` on Windows/PE), protects it with `@llvm.used`, exports a portable C-ABI entry point `ptr @__dm_abi_descriptor(ptr %out_len)`, isolates private symbols, and emits a companion `.dmh` interface header sealed with `abi_hash`, `specs_hash`, and `binary_sha256`."
          },
          {
            type: "table",
            caption: "Plain C Shared Library (`--shared`) vs. Demantoid Native Dynamic Library (`--shared --dm-abi`)",
            headers: ["Capability", "Plain C `--shared`", "DLLD `--shared --dm-abi`"],
            rows: [
              ["Callable from C / Python / Rust", "Yes (`#[export(\"name\")]`)", "Yes (canonical C-ABI `__dm_abi_*` or custom `#[export_dm(\"name\")]`)"],
              ["MVS modes (`borrow`/`mut`/`take`/`view`)", "Lost at binary boundary", "Embedded in `DMMETA v1` + enforced via `.dmh` & `std.os.dynlib`"],
              ["`linear view struct` linearity", "Cannot be checked", "Enforced at compile time via `.dmh` + inspectable at runtime"],
              ["`requires` / `ensures` & `dm verify`", "Lost without source", "Verified against bodyless `.dmh` without distributing `.dm` source"],
              ["`no_alloc` & capability policy", "Not recorded", "Verified statically (`dm inspect`) and at load time (`DynLibPolicy`)"],
              ["Tamper detection", "None", "Self-verified `abi_hash` + `specs_hash` + `binary_sha256`"]
            ]
          }
        ]
      },
      {
        id: "dlld-basic-example",
        title: "Level 1 (Basic): Building & Auditing Your First DLLD",
        blocks: [
          {
            type: "p",
            text: "Start with a simple `no_alloc` pricing library. Every `pub` non-generic function in the root module is automatically exported with a stable C-ABI symbol when built with `--shared --dm-abi` (or you can export selectively with `#[export_dm]` or `#[export_dm(\"custom_sym\")]`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "pricing.dm — A simple verified `no_alloc` DLLD library",
            doctest: true,
            code: "module Pricing\nno_alloc\n\npub verified total def apply_discount(cents: UInt64, pct: UInt64) -> res: UInt64\n  requires cents <= 1_000_000_000 && pct <= 100\n  ensures res <= cents\n  cents - (cents * pct) / 100\nend\n\n#[export_dm(\"pricing_tax_bps\")]\npub verified total def add_tax_bps(cents: UInt64, bps: UInt64) -> res: UInt64\n  requires cents <= 1_000_000_000 && bps <= 5_000\n  ensures res >= cents\n  cents + (cents * bps) / 10_000\nend",
            caption: "Both functions are formally proved at build time (`--verified`) and embedded into the `DMMETA v1` table."
          },
          {
            type: "code",
            lang: "bash",
            title: "Compile to `.so` + `.dmh` and audit statically with `dm inspect`",
            code: "# 1. Build the verified DLLD + companion interface header\ndm build --shared --dm-abi --verified \\\n  --emit-dmh pricing.dmh -o libpricing.so pricing.dm\n\n# 2. Inspect the binary statically (zero code execution!) and verify header integrity\ndm inspect libpricing.so --check-header pricing.dmh\n\n# 3. Machine-readable JSON output for CI pipelines\ndm inspect libpricing.so --json",
            caption: "`dm inspect` scans the binary without calling `dlopen` or executing library constructors, so it safely inspects untrusted or cross-compiled binaries."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Automatic `.dmh` Emission",
            text: "If you pass `--dm-abi` without `--emit-dmh`, `dm build` automatically writes `<output_dir>/<stem>.dmh` next to the compiled `.so` / `.dylib` / `.dll`."
          }
        ]
      },
      {
        id: "dlld-closed-source-dmh",
        title: "Level 2 (Intermediate): Closed-Source Consumption with `.dmh` Headers",
        blocks: [
          {
            type: "p",
            text: "Now consider a library that uses features **impossible to express in C or C++ headers**: a `no_alloc` module exporting a `linear view struct` (`VaultToken`) that callers *must* consume via `take`, paired with formally verified `requires`/`ensures` contracts:"
          },
          {
            type: "code",
            lang: "dm",
            title: "vault.dm — Closed-source library with `linear view struct`, `take`, and `verified total`",
            doctest: true,
            code: "module Vault\nno_alloc\n\n#[repr(C)]\npub linear view struct VaultToken\n  amount: UInt64\n  nonce: UInt64\nend\n\npub verified total def mint_token(amount: UInt64, nonce: UInt64) -> res: VaultToken\n  requires amount > 0 && amount <= 1_000_000\n  ensures res.amount == amount\n  VaultToken.new(amount: amount, nonce: nonce)\nend\n\npub verified total def redeem_token(take tok: VaultToken) -> res: UInt64\n  ensures res == tok.amount\n  { amount, nonce } = tok\n  amount\nend\n\npub verified total def safe_add_fee(base: UInt64, bps: UInt64) -> res: UInt64\n  requires base <= 1_000_000_000 && bps <= 10_000\n  ensures res >= base\n  base + (base * bps) / 10_000\nend",
            caption: "Compiled with `dm build --shared --dm-abi --verified --emit-dmh vault.dmh -o libvault.so vault.dm`."
          },
          {
            type: "code",
            lang: "dm",
            title: "Generated `vault.dmh` (shipped alongside `libvault.so`, zero `.dm` source needed)",
            code: "#!dmh abi=1 lib=libvault.so no_alloc=true verified_all=true target=x86_64-unknown-linux-gnu\n#!dmh abi_hash=<64-hex> specs_hash=<64-hex> binary_sha256=<64-hex>\nmodule Vault\nno_alloc\n\n#[repr(C)]\npub linear view struct VaultToken\n  amount: UInt64\n  nonce: UInt64\nend\n\n#[dm_sym(\"__dm_abi_Vault__mint_token\")]\npub verified total def mint_token(amount: UInt64, nonce: UInt64) -> res: VaultToken\n  requires ((amount > 0) && (amount <= 1_000_000))\n  ensures (res.amount == amount)\nend\n\n#[dm_sym(\"__dm_abi_Vault__redeem_token\")]\npub verified total def redeem_token(take tok: VaultToken) -> res: UInt64\n  ensures (res == tok.amount)\nend\n\n#[dm_sym(\"__dm_abi_Vault__safe_add_fee\")]\npub verified total def safe_add_fee(base: UInt64, bps: UInt64) -> res: UInt64\n  requires ((base <= 1_000_000_000) && (bps <= 10_000))\n  ensures (res >= base)\nend",
            caption: "Notice `#[dm_sym(\"...\")]` declarations have no bodies—only types, MVS ownership modes, linearity, and contracts."
          },
          {
            type: "p",
            text: "Delete `vault.dm` completely and ship only `libvault.so` + `vault.dmh`. When a client writes `import vault`, `demantoid-typeck` automatically resolves `vault.dmh`, `demantoid-verify` proves caller postconditions using the `.dmh` contracts, and `dm build` / `dm run` automatically links `libvault.so` with `-Wl,-rpath`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "client.dm — Verified & compiled against ONLY `vault.dmh` + `libvault.so`",
            code: "module Client\nimport vault\n\npub verified total def verified_fee(amount: UInt64) -> res: UInt64\n  requires amount >= 100 && amount <= 10_000\n  ensures res >= amount\n  vault.safe_add_fee(amount, 250)\nend\n\ndef main\n  tok = vault.mint_token(1000, 42)\n  raw = vault.redeem_token(take tok) # Must consume linear VaultToken!\n  total = verified_fee(raw)\n  puts(\"total=#{total}\")             # Prints: total=1025\nend",
            caption: "If `client.dm` calls `vault.mint_token(0, 1)`, `dm verify` rejects it (`V0005`). If `client.dm` forgets `redeem_token(take tok)`, `dm check` rejects it (`M0042`)—even with zero library source code!"
          }
        ]
      },
      {
        id: "dlld-runtime-dynlib",
        title: "Level 3 (Advanced): Dynamic Plugin Loading & Policy Enforcement (`std.os.dynlib`)",
        blocks: [
          {
            type: "p",
            text: "When you do not know which plugin `.so`/`.dylib`/`.dll` will be loaded until runtime (e.g., audio DSP filters, trading risk modules, or tenant extensions), use `std.os.dynlib`. Unlike raw `dlopen`, `DynLib.open` **rejects** any library missing `__dm_abi_descriptor` or a valid `DMMETA v1` payload, and `DynLib.open_with_policy` enforces `no_alloc`, `--verified`, capability ceilings, and exact `specs_hash` / `abi_hash` pinning before returning a handle:"
          },
          {
            type: "code",
            lang: "dm",
            title: "plugin_host.dm — Policy-enforced runtime loading, MVS introspection & `Ffi.call`",
            code: "module PluginHost\nimport std.os.dynlib\nimport std.os.ffi\n\ndef run_verified_plugin(lib_path: StrView, pinned_specs_hash: StrView)\n  # 1. Require: no_alloc + --verified + 0 capabilities (CAP_NONE) + exact specs_hash\n  policy = dynlib.DynLibPolicy.strict_pure(pinned_specs_hash)\n  lib = match dynlib.DynLib.open_with_policy(lib_path, policy)\n  when Ok(l)\n    l\n  when Err(msg)\n    puts(\"Plugin rejected by policy: #{msg}\")\n    return\n  end\n\n  puts(\"Loaded #{lib.module_name} (no_alloc=#{lib.no_alloc?}, caps=#{lib.capabilities})\")\n\n  # 2. Introspect MVS ownership & linearity from embedded DMMETA v1\n  ridx = lib.find_symbol(\"redeem_token\") ?? -1\n  if ridx >= 0\n    mode = lib.symbol_param_mode(ridx.to_size, 0_u64)\n    is_lin = lib.symbol_param_linear?(ridx.to_size, 0_u64)\n    is_take = match mode\n    when dynlib.ParamMode::Take\n      true\n    when _\n      false\n    end\n    puts(\"redeem_token param[0]: take=#{is_take}, linear=#{is_lin}\")\n  end\n\n  # 3. Resolve a verified symbol pointer and invoke dynamically via Ffi.call\n  fp = match lib.resolve_ptr(\"safe_add_fee\")\n  when Ok(p)\n    p\n  when Err(e)\n    puts(\"Symbol error: #{e}\")\n    return\n  end\n  total = trusted(reason: \"DMMETA-verified safe_add_fee with in-bounds UInt64 args\") do\n    Ffi.call[UInt64](fp, 1000_u64, 250_u64)\n  end\n  puts(\"Dynamic call result: #{total}\") # 1025\n  # `lib` is automatically closed via `impl Drop` when leaving scope\nend",
            caption: "`DynLib` wraps OS handles (`dlopen`/`LoadLibraryA`) with RAII `impl Drop` and rejects plain C `.so` files, tampered `specs_hash`, or plugins requesting forbidden capabilities."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Custom Capability Policies",
            text: "Use `DynLibPolicy.new(require_no_alloc: false, require_verified: true, allowed_caps: dynlib.CAP_FS | dynlib.CAP_NET, expected_specs_hash: \"\", expected_abi_hash: \"\")` when a plugin legitimately needs specific capabilities like filesystem or network access."
          }
        ]
      },
      {
        id: "dlld-binary-format-and-cross-os",
        title: "Cross-Platform Binary Layout (Linux, macOS & Windows)",
        blocks: [
          {
            type: "p",
            text: "DLLD is designed from day one to work identically on Linux (ELF), macOS (Mach-O), and Windows (PE/COFF). The entry point uses `ptr @__dm_abi_descriptor(ptr %out_len)` rather than returning a 16-byte struct by value, avoiding SysV vs. Windows x64 `sret` ABI divergence:"
          },
          {
            type: "table",
            caption: "Platform-specific LLVM sections, symbol visibility, and runtime loader APIs",
            headers: ["Platform", "Format", "LLVM Section", "Symbol Export", "Runtime Loader"],
            rows: [
              ["Linux / FreeBSD", "ELF (`.so`)", "`.demantoid.meta`", "`--version-script` + `-Wl,--exclude-libs,ALL`", "`dlopen` / `dlsym` / `dlclose`"],
              ["macOS", "Mach-O (`.dylib`)", "`__DATA,__dm_meta`", "`-exported_symbols_list`", "`dlopen` / `dlsym` / `dlclose`"],
              ["Windows", "PE/COFF (`.dll`)", "`.dmmeta`", "`dllexport` on descriptor & exported fns", "`LoadLibraryA` / `GetProcAddress` / `FreeLibrary`"]
            ]
          },
          {
            type: "tabs",
            title: "Build & Inspect Commands by OS",
            tabs: [
              {
                label: "Linux (.so)",
                lang: "bash",
                code: "dm build --shared --dm-abi --verified --emit-dmh vault.dmh -o libvault.so vault.dm\ndm inspect libvault.so --check-header vault.dmh\nreadelf -S libvault.so | grep demantoid.meta"
              },
              {
                label: "macOS (.dylib)",
                lang: "bash",
                code: "dm build --shared --dm-abi --verified --emit-dmh vault.dmh -o libvault.dylib vault.dm\ndm inspect libvault.dylib --check-header vault.dmh\notool -l libvault.dylib | grep __dm_meta"
              },
              {
                label: "Windows (.dll)",
                lang: "bash",
                code: "dm build --shared --dm-abi --verified --target x86_64 --os windows --emit-dmh vault.dmh -o vault.dll vault.dm\ndm inspect vault.dll --check-header vault.dmh"
              }
            ]
          }
        ]
      },
      {
        id: "dlld-security-and-ci",
        title: "Supply-Chain Integrity, CI Gates & Best Practices",
        blocks: [
          {
            type: "p",
            text: "Treat `.dmh` + `.so`/`.dylib`/`.dll` pairs as cryptographically coupled artifacts in CI:"
          },
          {
            type: "code",
            lang: "bash",
            title: "Recommended CI release & consumer verification gate",
            code: "# Publisher CI: verify contracts, audit TCB, build DLLD, verify header match\ndm verify --audit-specs src/vault.dm\ndm audit --strict-ffi --check-caps src/vault.dm\ndm build --shared --dm-abi --verified -O3 --emit-dmh dist/vault.dmh -o dist/libvault.so src/vault.dm\ndm inspect dist/libvault.so --check-header dist/vault.dmh\n\n# Consumer CI: reject any mismatched or tampered binary before building\ndm inspect vendor/libvault.so --check-header vendor/vault.dmh\ndm verify src/app.dm"
          },
          {
            type: "callout",
            kind: "info",
            title: "When to use `#[export]` vs. `#[export_dm]`",
            text: "Use `#[export(\"c_name\")]` when exposing a pure C API to Python, Go, Node.js, or C/C++. Use `--dm-abi` / `#[export_dm]` when Demantoid hosts or closed-source Demantoid consumers need full MVS, `linear view struct`, `no_alloc`, capability, and formal-contract guarantees."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why does `@__dm_abi_descriptor` take `ptr %out_len` and return `ptr` instead of returning a `{ ptr, i64 }` struct by value?",
        options: [
          "LLVM 23 does not support struct return types",
          "Because Windows x64 passes >8-byte struct returns via hidden `sret` in `RCX` while System V AMD64 returns them in `RAX:RDX`; taking `ptr %out_len` is 100% ABI-identical on Linux, macOS, and Windows",
          "To force heap allocation of the metadata blob",
          "Because `dlsym` cannot resolve functions with parameters"
        ],
        answerIndex: 1,
        explanation: "Using `ptr @__dm_abi_descriptor(ptr %out_len)` guarantees an identical C calling convention across System V AMD64, ARM64 AAPCS, and Windows x64 without `sret` mismatches."
      },
      {
        question: "How does `dm inspect libvault.so --check-header vault.dmh` audit an untrusted library safely?",
        options: [
          "It calls `dlopen` and runs every exported function in a loop",
          "It scans the binary file statically for `DMMETA v1`, validates the self-hash (`abi_hash`), and cross-checks `abi_hash`, `specs_hash`, `no_alloc`, `target`, and `binary_sha256` against `vault.dmh` without executing any code",
          "It decompiles the binary back into `.dm` source",
          "It only checks the filename extension"
        ],
        answerIndex: 1,
        explanation: "`dm inspect` performs purely static binary inspection—zero library constructors or `DllMain` routines are ever executed."
      },
      {
        question: "What happens if a Demantoid host calls `DynLib.open_with_policy` on a plain C `.so` library (compiled without `--dm-abi`) or a DLLD with a mismatched `specs_hash`?",
        options: [
          "It silently falls back to unverified C mode",
          "It panics and aborts the host process",
          "It closes the OS handle immediately and returns `Err(...)` explaining the missing `__dm_abi_descriptor` or `specs_hash` policy violation",
          "It recompiles the `.so` from scratch"
        ],
        answerIndex: 2,
        explanation: "`std.os.dynlib` is fail-closed: missing `DMMETA v1` or any policy mismatch closes the handle and returns a descriptive `Err(String)`."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 4.6: CROSS-COMPILATION (6 ARCHITECTURES, WASM/WASI & BARE-METAL)
  // ===========================================================================
  {
    slug: "cross-compilation",
    part: "bloque-4",
    number: "4.6",
    title: "Cross-Compilation (6 Architectures, WASM/WASI & Bare-Metal)",
    shortTitle: "Cross-Compilation",
    level: "Advanced",
    readMinutes: 14,
    cardSummary:
      "Target 6 CPU architectures (`x86_64`, `x86`, `arm64`, `arm32`, `riscv64`, `wasm32`) and 6 OS environments (`linux`, `macos`, `windows`, `freebsd`, `wasi`, `none`) with `--target`, `--os`, `--cpu`, `--features`, `#[cfg(...)]`, and `no_alloc`.",
    summary:
      "Because Demantoid compiles directly through LLVM 23 with a `no_alloc`-clean core library, cross-compiling for ARM64 servers, Cortex-M bare-metal firmware, RISC-V 64 boards, or WebAssembly/WASI sandboxes requires only CLI target flags and declarative `#[cfg(...)]` attributes.",
    badges: ["6 Architectures", "Wasm32-WASI", "Bare-Metal", "RISC-V 64", "#[cfg(...)]"],
    sections: [
      {
        id: "targets-and-triples",
        title: "Supported Architectures, OS Targets & Full Target Triples",
        blocks: [
          {
            type: "concept",
            why: "Modern infrastructure spans x86_64 cloud instances, ARM64 Graviton/Apple Silicon nodes, RISC-V edge boards, bare-metal microcontrollers, and Wasm32-WASI plugin sandboxes. Maintaining separate toolchains or CMake scripts for each platform slows releases and causes target drift.",
            when: "Pass `--target <arch|triple>` (and optionally `--os <os>`, `--cpu <cpu>`, `--features <+f1,+f2>`) to `dm check`, `dm verify`, `dm audit`, or `dm build` to validate and compile for any supported platform from a single host.",
            how: "Demantoid resolves short architecture names, OS flags, or full LLVM triples (`wasm32-wasi`, `aarch64-apple-darwin`, `x86_64-pc-windows-gnu`), configures pointer widths (`Size`/`USize` = 64-bit or 32-bit), evaluates `#[cfg(...)]` predicates before typechecking, and emits target-specific LLVM IR and object/binary output."
          },
          {
            type: "table",
            caption: "Supported CPU architectures and OS environments in `dm`",
            headers: ["Category", "Accepted Values", "Example Full Triples", "Notes"],
            rows: [
              ["64-bit CPUs", "`x86_64`, `arm64` (`aarch64`), `riscv64`", "`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `riscv64gc-unknown-linux-gnu`", "`Size`/`USize` = 8 bytes; native AVX2/NEON/RVV tuning via `--cpu`/`--features`."],
              ["32-bit CPUs", "`x86`, `arm32` (`arm`), `wasm32`", "`i686-unknown-linux-gnu`, `armv7a-none-eabi`, `wasm32-wasi`", "`Size`/`USize` = 4 bytes; ideal for embedded MCU and Wasm sandboxes."],
              ["OS Targets (`--os`)", "`linux`, `macos`, `windows`, `freebsd`, `wasi`, `none`", "`x86_64-pc-windows-gnu`, `wasm32-wasi`, `thumbv7em-none-eabihf`", "Use `--os none` with `no_alloc` for freestanding bare-metal targets."]
            ]
          },
          {
            type: "p",
            text: "Keep standard-library availability in mind on constrained targets: bare-metal `--os none` supports `no_alloc` code and `std.core.*` (no OS filesystem `std.os.fs`, sockets `std.net.*`, or pthreads `task_scope`), whereas `wasm32-wasi` supports WASI I/O, files, and clocks but not native POSIX `pthreads` or raw POSIX sockets."
          }
        ]
      },
      {
        id: "cfg-and-no-alloc-portability",
        title: "Combining `--target`, `--os`, `--cpu`, `--features` with `#[cfg(...)]` & `no_alloc`",
        blocks: [
          {
            type: "concept",
            why: "Platform-specific code (cache-line sizes, syscall wrappers, path separators, or bare-metal interrupt stubs) must be selected cleanly at compile time without `#ifdef` macro spaghetti or broken dead branches.",
            when: "Annotate target-specific items with `#[cfg(target_arch = \"...\")]`, `#[cfg(os = \"...\")]`, `#[cfg(unix)]`, `#[cfg(windows)]`, or boolean combinators (`not(...)`, `any(...)`, `all(...)`), and pair freestanding firmware modules with `no_alloc`.",
            how: "`#[cfg(...)]` filters AST declarations during compilation based on the active `--target` and `--os` flags, so `dm check --target wasm32 --os wasi` and `dm check --target arm64 --os linux` each verify the exact code active on that target."
          },
          {
            type: "code",
            lang: "dm",
            title: "Target-adaptive `no_alloc` module using `#[cfg(...)]`",
            doctest: true,
            code: "module CrossTargetDemo\nno_alloc\n\n#[cfg(target_arch = \"x86_64\")]\npub def cache_line_bytes -> UInt64 = 64_u64\n\n#[cfg(target_arch = \"aarch64\")]\npub def cache_line_bytes -> UInt64 = 128_u64\n\n#[cfg(not(any(target_arch = \"x86_64\", target_arch = \"aarch64\")))]\npub def cache_line_bytes -> UInt64 = 64_u64\n\n#[cfg(os = \"wasi\")]\npub def target_label -> StrView = \"wasm32-wasi\"\n\n#[cfg(not(os = \"wasi\"))]\npub def target_label -> StrView = \"native-host\"\n\ndef main -> Int64\n  assert cache_line_bytes >= 64_u64\n  assert target_label.size > 0_u64\n  0\nend",
            caption: "Verified with `dm check`. Adapts constants and bindings cleanly across architectures and OS targets with zero heap allocations."
          },
          {
            type: "p",
            text: "`#[cfg(...)]` applies to top-level declarations (`def`, `struct`, `enum`, `const`, `impl`). If two `#[cfg]` definitions match the same target simultaneously, `dm check` reports a duplicate-definition error; if none match, callers fail with an undefined-symbol error—so always provide a catch-all `#[cfg(not(...))]` fallback arm."
          }
        ]
      },
      {
        id: "cross-build-recipes",
        title: "Cross-Compilation Build Commands by Target",
        blocks: [
          {
            type: "p",
            text: "Use the tabs below to compare exact `dm check`, `dm verify`, and `dm build` invocations across Linux ARM64, Bare-Metal ARM32, RISC-V 64, and Wasm32-WASI:"
          },
          {
            type: "tabs",
            title: "Cross-Compilation Recipes (`dm check` & `dm build`)",
            tabs: [
              {
                label: "Linux ARM64",
                lang: "bash",
                intro: "Cross-check and compile an ARM64 Linux server binary tuned for Neoverse/Graviton CPUs with NEON + hardware CRC32 and full LTO:",
                code: "# 1. Typecheck & evaluate #[cfg(target_arch = \"aarch64\")]\ndm check --target arm64 --os linux src/main.dm\n\n# 2. Build verified ARM64 binary/object tuned for neoverse-n1\ndm build --target aarch64-unknown-linux-gnu \\\n  --cpu neoverse-n1 --features +neon,+crc,+dotprod \\\n  -O3 --lto full --verified src/main.dm -o dist/app-arm64"
              },
              {
                label: "Bare-Metal ARM32",
                lang: "bash",
                intro: "Compile a `no_alloc` freestanding ARM32 firmware module (`--os none`) optimized for flash footprint (`-Oz`) and inspect generated assembly:",
                code: "# 1. Verify no_alloc boundaries & contracts for 32-bit ARM bare-metal\ndm check --target arm32 --os none firmware/driver.dm\ndm verify --target arm32 --os none firmware/driver.dm\n\n# 2. Emit size-optimized freestanding object & assembly\ndm build --target arm32 --os none --cpu cortex-m4 \\\n  -Oz --lto none --emit-asm dist/driver.s \\\n  firmware/driver.dm -o dist/driver.o"
              },
              {
                label: "RISC-V 64",
                lang: "bash",
                intro: "Cross-compile a 64-bit RISC-V binary/object targeting Linux or embedded boards with standard compressed/bitmanip extensions:",
                code: "# 1. Validate types and #[cfg(target_arch = \"riscv64\")]\ndm check --target riscv64 --os linux src/main.dm\n\n# 2. Compile for RV64GC with bit-manipulation extensions\ndm build --target riscv64 --os linux \\\n  --features +m,+a,+f,+d,+c,+zba,+zbb \\\n  -O2 src/main.dm -o dist/app-riscv64.o"
              },
              {
                label: "Wasm32-WASI",
                lang: "bash",
                intro: "Build a portable WebAssembly/WASI module (`Size` = 4 bytes) with Wasm SIMD128 enabled for edge workers or plugin sandboxes:",
                code: "# 1. Check with #[cfg(os = \"wasi\")] and 32-bit Size/USize\ndm check --target wasm32-wasi src/plugin.dm\n\n# 2. Build size-optimized WASI module with SIMD128 enabled\ndm build --target wasm32-wasi --features +simd128 \\\n  -Os --lto none src/plugin.dm -o dist/plugin.wasm"
              }
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Cross-check & emit `.o` objects in CI without a target linker or sysroot",
            text: "On an x86_64 CI runner without ARM64 or RISC-V cross-linkers or sysroots installed, running `dm check --target <arch> --os <os>`, `dm verify --target <arch> --os <os>`, or emitting object/assembly output (`-o dist/app.o`, `--emit-asm`, `--emit-llvm`) requires **zero** cross-linker or sysroot, catching 32-bit vs 64-bit `Size` mismatches, broken `#[cfg]` arms, and `no_alloc` regressions in milliseconds. Only linking a final foreign executable requires the target cross-linker/sysroot (plus target C libraries if linking OpenSSL or SQLite)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "How many CPU architectures does Demantoid support as first-class compilation targets?",
        options: [
          "2 (`x86_64` and `arm64`)",
          "4 (`x86_64`, `arm64`, `riscv64`, `wasm32`)",
          "6 (`x86_64`, `x86`, `arm64`, `arm32`, `riscv64`, `wasm32`)",
          "Only the host architecture where `dm` was compiled"
        ],
        answerIndex: 2,
        explanation: "Demantoid targets 6 CPU architectures (`x86_64`, `x86`, `arm64`, `arm32`, `riscv64`, `wasm32`) across 6 OS environments (`linux`, `macos`, `windows`, `freebsd`, `wasi`, `none`)."
      },
      {
        question: "Which combination of CLI flags and module declaration is used for freestanding bare-metal firmware with zero heap allocations?",
        options: [
          "`--os none` together with a `no_alloc` module declaration",
          "`--os wasi` with `#[multiversion]`",
          "`--auto-parallel` with `task_scope`",
          "`--fast-math` with `std.net.http`"
        ],
        answerIndex: 0,
        explanation: "Declaring `no_alloc` enforces zero heap allocations at compile time, and `--os none` targets freestanding bare-metal environments without an OS runtime."
      },
      {
        question: "What changes automatically when you pass `--target wasm32-wasi` or `--target arm32` to `dm check`?",
        options: [
          "All `Int64` variables are truncated to 32 bits",
          "`Size` and `USize` become 4 bytes (32-bit) and `#[cfg(...)]` predicates evaluate against that target architecture and OS",
          "Formal verification (`dm verify`) is disabled",
          "All `#[repr(C)]` structs are converted to JSON"
        ],
        answerIndex: 1,
        explanation: "Fixed-width types (`Int64`, `UInt32`) stay exact everywhere, while pointer-sized types (`Size`/`USize`) adjust to 32-bit on `x86`/`arm32`/`wasm32` and `#[cfg(...)]` activates the matching platform code."
      },
      {
        question: "How do `--cpu` and `--features` interact with `--target` during `dm build`?",
        options: [
          "They replace `--target` so you cannot pass both",
          "They pass microarchitecture tuning (`--cpu neoverse-n1`) and explicit ISA feature toggles (`--features +simd128` or `+neon,+dotprod`) to the LLVM 23 backend for the chosen target",
          "They only affect `dm fmt` formatting",
          "They disable runtime `dispatch cpu`"
        ],
        answerIndex: 1,
        explanation: "`--target` selects the architecture/ABI triple, while `--cpu` and `--features` tune instruction scheduling and enable target-specific LLVM ISA extensions."
      }
    ]
  }
];
