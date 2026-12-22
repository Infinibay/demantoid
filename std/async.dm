# Demantoid Standard Library — Cooperative Cancellation & Event/Timer Reactor
# Wraps `dm_sys_poll_fd` + deadline timer wheel + thread-safe `CancellationToken`.

module StdAsync

import std.atomic
import std.thread

extern_spec("dm_rt")
  def dm_sys_poll_fd(fd: Int32, events: Int32, timeout_ms: Int32) -> Int32 as "dm_sys_poll_fd"
end

pub const ASYNC_POLL_IN: Int32  = 1_i32
pub const ASYNC_POLL_OUT: Int32 = 4_i32
pub const ASYNC_POLL_ERR: Int32 = 8_i32
pub const ASYNC_POLL_HUP: Int32 = 16_i32

# ============================================================================
# Lean 4 Verified Timeout & Deadline Clamping Kernels
# ============================================================================

pub verified total def async_clamp_timeout_ms(ms: Int64) -> res: Int64
  ensures res >= -1 && res <= 2147483647

  if ms < -1
    -1
  else
    if ms > 2147483647
      2147483647
    else
      ms
    end
  end
end

pub verified total def async_min_timeout_ms(a: Int64, b: Int64) -> res: Int64
  requires a >= 0 && b >= 0
  ensures  res >= 0 && res <= a && res <= b

  if a <= b
    a
  else
    b
  end
end

# ============================================================================
# CancellationToken (Thread-Safe Cooperative Shutdown Token with `impl Drop`)
# ============================================================================

pub struct CancellationToken
  cancelled: AtomicBool
end

impl Drop for CancellationToken
  def drop!
    @cancelled.close!
  end
end

impl CancellationToken
  pub def new -> CancellationToken
    CancellationToken.new(cancelled: AtomicBool.new(false))
  end

  pub def cancel!
    @cancelled.store!(true)
  end

  pub def is_cancelled? -> Bool
    @cancelled.load
  end

  pub def reset!
    @cancelled.store!(false)
  end

  pub def close!
    @cancelled.close!
  end
end

# ============================================================================
# Low-Level Poll Wrapper
# ============================================================================

pub def async_poll_fd(fd: Int32, events: Int32, timeout_ms: Int64) -> Int32
  t = async_clamp_timeout_ms(timeout_ms).to_i32
  trusted(reason: "dm_sys_poll_fd invokes POSIX poll(2) on a single fd with clamped i32 timeout") do
    dm_rt.dm_sys_poll_fd(fd, events, t)
  end
end

# ============================================================================
# Event & Deadline Timer Reactor
# ============================================================================

pub struct ReactorTimer
  id: Int64
  deadline_ns: Int64
  active: Bool
end

pub struct Reactor
  timers: Array[ReactorTimer]
  next_id: Int64
end

impl Reactor
  pub def new -> Reactor
    Reactor.new(timers: Array[ReactorTimer].new, next_id: 1)
  end

  pub def schedule_after_ms!(delay_ms: Int64) -> Int64
    now = Clock.monotonic_ns
    d = if delay_ms <= 0 then 0 else delay_ms * 1000000 end
    tid = @next_id
    @next_id += 1
    @timers.push!(ReactorTimer.new(id: tid, deadline_ns: now + d, active: true))
    tid
  end

  pub def cancel_timer!(id: Int64) -> Bool
    n = @timers.size.to_int
    i = 0
    while i < n
      t = @timers[i]
      if t.active && t.id == id
        @timers[i] = ReactorTimer.new(id: t.id, deadline_ns: t.deadline_ns, active: false)
        return true
      end
      i += 1
    end
    false
  end

  pub def active_timer_count -> Int64
    n = @timers.size.to_int
    c = 0
    i = 0
    while i < n
      if @timers[i].active
        c += 1
      end
      i += 1
    end
    c
  end

  # Milliseconds remaining until the earliest active timer, or -1 if no timers are active
  pub def next_deadline_ms -> Int64
    now = Clock.monotonic_ns
    n = @timers.size.to_int
    found = false
    best_ns = 0
    i = 0
    while i < n
      t = @timers[i]
      if t.active
        rem = if now >= t.deadline_ns then 0 else t.deadline_ns - now end
        if !found || rem < best_ns
          best_ns = rem
          found = true
        end
      end
      i += 1
    end
    if !found
      -1
    else
      (best_ns + 999999) / 1000000
    end
  end

  # Collects and deactivates all timers whose deadlines have passed
  pub def poll_ready_timers! -> Array[Int64]
    now = Clock.monotonic_ns
    ready = Array[Int64].new
    n = @timers.size.to_int
    i = 0
    while i < n
      t = @timers[i]
      if t.active && now >= t.deadline_ns
        @timers[i] = ReactorTimer.new(id: t.id, deadline_ns: t.deadline_ns, active: false)
        ready.push!(t.id)
      end
      i += 1
    end
    ready
  end

  # Polls a file descriptor while respecting the earliest scheduled Reactor timer
  pub def poll_fd(fd: Int32, events: Int32, max_timeout_ms: Int64) -> Int32
    next_t = next_deadline_ms
    eff = max_timeout_ms
    if next_t >= 0
      if eff < 0
        eff = next_t
      else
        eff = async_min_timeout_ms(eff, next_t)
      end
    end
    async_poll_fd(fd, events, eff)
  end

  # Sleeps until the next active timer fires and returns its ID (or None if no active timers)
  pub def wait_next_timer! -> Option[Int64]
    ready = poll_ready_timers!
    if ready.size.to_int > 0
      return Some(ready[0])
    end
    wait_ms = next_deadline_ms
    return None if wait_ms < 0
    if wait_ms > 0
      thread_sleep_ms(wait_ms)
    end
    ready2 = poll_ready_timers!
    if ready2.size.to_int > 0
      Some(ready2[0])
    else
      None
    end
  end
end
