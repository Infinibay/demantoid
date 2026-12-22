# Demantoid Standard Library — Testing & Micro-Benchmarking Harness

module StdTest

import std.prelude

pub def eq![T: Equatable + Printable](actual: T, expected: T)
  if !actual.equals?(expected)
    eputs "FAIL test.eq!: expected #{expected.to_s}, got #{actual.to_s}"
    assert(false)
  end
end

pub def ne![T: Equatable + Printable](actual: T, unexpected: T)
  if actual.equals?(unexpected)
    eputs "FAIL test.ne!: expected value different from #{unexpected.to_s}"
    assert(false)
  end
end

pub def approx!(actual: Float64, expected: Float64, eps: Float64)
  diff = (actual - expected).abs
  if diff > eps || actual.nan?
    eputs "FAIL test.approx!: expected #{expected} +/- #{eps}, got #{actual} (diff=#{diff})"
    assert(false)
  end
end

pub def true!(cond: Bool, label: Str)
  if !cond
    eputs "FAIL test.true!: #{label}"
    assert(false)
  end
end

pub def false!(cond: Bool, label: Str)
  if cond
    eputs "FAIL test.false!: #{label}"
    assert(false)
  end
end

pub def ok![T, E: Printable](res: Result[T, E]) -> T
  match res
    when Ok(v) then v
    when Err(e)
      eputs "FAIL test.ok!: unexpected Err(#{e.to_s})"
      assert(false)
      res.unwrap
  end
end

pub def err![T, E](res: Result[T, E]) -> E
  if res.ok?
    eputs "FAIL test.err!: expected Err, got Ok"
    assert(false)
  end
  res.unwrap_err
end

pub def some![T](opt: Option[T]) -> T
  if opt.none?
    eputs "FAIL test.some!: expected Some, got None"
    assert(false)
  end
  opt.unwrap
end

pub def none![T](opt: Option[T])
  if opt.some?
    eputs "FAIL test.none!: expected None, got Some"
    assert(false)
  end
end

pub struct BenchTimer
  name: String
  iters: Int64
  start_ns: Int64
end

impl BenchTimer
  pub def start(name: Str, iters: Int64) -> BenchTimer
    BenchTimer.new(name: name.to_string, iters: iters, start_ns: Clock.monotonic_ns)
  end

  pub def elapsed_ns -> Int64
    Clock.monotonic_ns - @start_ns
  end

  pub def elapsed_ms -> Float64
    (Clock.monotonic_ns - @start_ns).to_f64 / 1000000.0
  end

  pub def ns_per_op -> Float64
    n = if @iters <= 0 then 1 else @iters end
    (Clock.monotonic_ns - @start_ns).to_f64 / n.to_f64
  end

  pub def report
    ms = elapsed_ms
    npo = ns_per_op
    puts "  [BENCH] #{@name}: #{Math.fmt_f64(ms, 3_i32)} ms (#{@iters} iters, #{Math.fmt_f64(npo, 1_i32)} ns/op)"
  end
end
