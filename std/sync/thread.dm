# Demantoid Standard Library — Thread Sleep, Yield, Identity, Parallelism & Deadlines

module StdSyncThread
no_alloc

extern_spec("dm_rt")
  def dm_rt_sleep_ns(ns: Int64) as "dm_rt_sleep_ns"
  def dm_rt_par_num_threads -> res: Int64 as "dm_rt_par_num_threads"
    ensures res >= 1
  end
  def dm_thread_yield as "dm_thread_yield"
  def dm_thread_current_id -> UInt64 as "dm_thread_current_id"
end

# ============================================================================
# Formally Verified Sleep & Deadline Arithmetic
# ============================================================================

pub verified total def ms_to_ns_safe(ms: Int64) -> res: Int64
  requires ms >= 0 && ms <= 1000000000000
  ensures  res >= 0 && res == ms * 1000000 && res / 1000000 == ms

  ms * 1000000
end

pub verified total def remaining_ns(deadline_ns: Int64, now_ns: Int64) -> res: Int64
  requires deadline_ns >= 0 && now_ns >= 0
  ensures  res >= 0
  ensures  (now_ns >= deadline_ns ==> res == 0)
  ensures  (now_ns < deadline_ns ==> res + now_ns == deadline_ns)

  if now_ns >= deadline_ns
    0
  else
    deadline_ns - now_ns
  end
end

# ============================================================================
# Thread Control & Hardware Parallelism
# ============================================================================

pub def sleep_ns(ns: Int64)
  return if ns <= 0
  trusted(reason: "dm_rt_sleep_ns delegates to POSIX nanosleep on positive nanosecond duration") do
    dm_rt.dm_rt_sleep_ns(ns)
  end
end

pub def sleep_ms(ms: Int64)
  return if ms <= 0
  ns = if ms > 1000000000000 then 1000000000000 * 1000000 else ms_to_ns_safe(ms) end
  trusted(reason: "dm_rt_sleep_ns delegates to POSIX nanosleep with overflow-safe nanosecond conversion") do
    dm_rt.dm_rt_sleep_ns(ns)
  end
end

pub def yield_now!
  trusted(reason: "dm_thread_yield invokes POSIX sched_yield with no pointers or state mutation") do
    dm_rt.dm_thread_yield
  end
end

pub def current_id -> UInt64
  trusted(reason: "dm_thread_current_id returns a read-only identifier of the calling OS thread") do
    dm_rt.dm_thread_current_id
  end
end

pub def available_parallelism -> Int64
  n = trusted(reason: "dm_rt_par_num_threads queries runtime thread pool concurrency count") do
    dm_rt.dm_rt_par_num_threads
  end
  if n < 1 then 1 else n end
end

# ============================================================================
# Monotonic Deadline Helper
# ============================================================================

pub struct Deadline
  deadline_ns: Int64
end

impl Deadline
  pub def after_ns(ns: Int64) -> Deadline
    now = Clock.monotonic_ns
    delta = if ns <= 0 then 0 else ns end
    Deadline.new(deadline_ns: now + delta)
  end

  pub def after_ms(ms: Int64) -> Deadline
    now = Clock.monotonic_ns
    delta = if ms <= 0
      0
    elsif ms > 1000000000000
      1000000000000 * 1000000
    else
      ms_to_ns_safe(ms)
    end
    Deadline.new(deadline_ns: now + delta)
  end

  pub def expired? -> Bool
    Clock.monotonic_ns >= @deadline_ns
  end

  pub def remaining_ns -> Int64
    now = Clock.monotonic_ns
    if now >= @deadline_ns || @deadline_ns < 0 || now < 0
      0
    else
      remaining_ns(@deadline_ns, now)
    end
  end

  pub def remaining_ms -> Int64
    now = Clock.monotonic_ns
    if now >= @deadline_ns
      0
    else
      (@deadline_ns - now) / 1000000
    end
  end
end
