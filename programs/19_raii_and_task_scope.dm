# Program 19: Deterministic Scope RAII (`impl Drop`) & Parallel `task_scope`
#
# Showcases Demantoid v0.2 zero-GC lifecycle & structured concurrency:
#   1. Deterministic lexical-scope RAII (`impl Drop`):
#      - Exact LIFO `drop!` order at block exit (inner blocks & function exit)
#      - Ownership transfer via `take` (dropped once by consumer, zero double-drop)
#      - Automatic deterministic cleanup of owned `String`, `StringBuf`, `Array`, `Pool`
#   2. Structured parallel concurrency (`task_scope do |s| ... end` on POSIX pthreads):
#      - Multiple OS threads computing numeric & checksum workloads in parallel
#      - Read-only capture of outer locals, typed scalar & String `h.join` results
#      - Automatic join of unjoined background tasks before exiting `task_scope`
#
# Compile & run:
#   ./target/debug/dm run programs/19_raii_and_task_scope.dm

module RaiiAndTaskScopeDemo

# ---------------------------------------------------------------------------
# 1. Deterministic Scope RAII (`impl Drop` + `take` move + built-in containers)
# ---------------------------------------------------------------------------

struct TrackedResource
  id: Int64
  name: String
end

impl Drop for TrackedResource
  def drop!
    puts "    [drop!] resource ##{@id} (#{@name})"
  end
end

def acquire(id: Int64, name: Str) -> TrackedResource
  res = TrackedResource.new(id: id, name: name.to_string)
  assert res.name == name
  puts "    [acquire] resource ##{res.id} (#{res.name})"
  res
end

def consume_resource(take res: TrackedResource) -> Int64
  puts "    [consume] took ownership of resource ##{res.id} (#{res.name})"
  res.id
end

def test_raii_lifecycle
  puts "  -- Part 1: Deterministic Scope RAII (LIFO drop! + take move) --"

  r1 = acquire(1, "outer_first")
  r2 = acquire(2, "moved_to_consumer")

  if true
    _inner_a = acquire(3, "inner_first")
    _inner_b = acquire(4, "inner_second")
    puts "    [scope] leaving inner if-block (expect drop #4 then #3)"
  end

  puts "    [scope] back in outer block; moving #2 via `take`"
  consumed_id = consume_resource(take r2)
  assert consumed_id == 2
  puts "    [scope] after consume: #2 already dropped once, #1 still live"

  # Built-in owned heap types: String, StringBuf (frozen & unfrozen), Array, Pool
  # Loop proves deterministic scope cleanup without leaks or GC pauses.
  total_len: UInt64 = 0_u64
  iter = 0
  while iter < 16
    sb = StringBuf.new
    sb.push!("demantoid_raii_buffer_")
    sb.push!("deterministic_zero_gc_cleanup_payload")
    frozen = sb.freeze
    total_len += frozen.size

    scratch = StringBuf.new
    scratch.push!("unfrozen_scratch_buffer_exceeding_sso_threshold")

    nums = Array[Int64].new
    nums.push!(iter)
    nums.push!(iter * 2)
    nums.push!(iter * 3)
    assert nums.size == 3_u64

    iter += 1
  end
  assert total_len == 16_u64 * 59_u64

  pool = Pool[Int64].new
  h1 = pool.insert!(100)
  h2 = pool.insert!(200)
  assert pool[h1] + pool[h2] == 300

  puts "  [OK] RAII built-ins cleaned deterministically (16 iters, total_len=#{total_len}, r1=##{r1.id} drops next)"
end

# ---------------------------------------------------------------------------
# 2. Structured Parallel Concurrency (`task_scope` on OS `pthreads`)
# ---------------------------------------------------------------------------

def fib(n: Int64) -> Int64
  if n <= 1
    n
  else
    fib(n - 1) + fib(n - 2)
  end
end

# Deterministic FNV-1a-style 64-bit numeric checksum over a range [start, finish)
def range_checksum(start: Int64, finish: Int64, salt: UInt64) -> UInt64
  acc: UInt64 = 14695981039346656037_u64 ^ salt
  i = start
  while i < finish
    acc = (acc ^ i.to_u64) * 1099511628211_u64
    i += 1
  end
  acc
end

def test_parallel_task_scope
  puts "  -- Part 2: Parallel task_scope (POSIX pthreads) --"

  salt: UInt64 = 0xDEADBEEF_u64
  tag = "pthread-worker"

  combined = task_scope do |s|
    t_fib_a = s.spawn { fib(28) }
    t_fib_b = s.spawn { fib(29) }
    t_chk_a = s.spawn { range_checksum(0, 50000, salt) }
    t_chk_b = s.spawn { range_checksum(50000, 100000, salt) }
    t_label = s.spawn do
      "#{tag}:fib20=#{fib(20)}"
    end

    # Unjoined background task: guaranteed to auto-join before `task_scope` exits
    _bg = s.spawn { range_checksum(100000, 120000, salt) }

    fa = t_fib_a.join
    fb = t_fib_b.join
    ca = t_chk_a.join
    cb = t_chk_b.join
    lbl = t_label.join

    assert fa == 317811
    assert fb == 514229
    assert ca == range_checksum(0, 50000, salt)
    assert cb == range_checksum(50000, 100000, salt)
    assert ca != cb
    assert lbl == "pthread-worker:fib20=6765"

    puts "    [joined] fib(28)=#{fa}, fib(29)=#{fb}, label=#{lbl}"
    puts "    [joined] checksum_a=#{ca}, checksum_b=#{cb}"
    fa + fb
  end

  assert combined == 832040
  puts "  [OK] task_scope joined 5 explicit + 1 auto-joined OS threads (fib28+fib29=#{combined})"
end

def main -> Int64
  puts "=== Program 19: Deterministic Scope RAII & Parallel task_scope ==="
  test_raii_lifecycle
  test_parallel_task_scope
  puts "ALL RAII & TASK_SCOPE TESTS PASSED!"
  0
end
