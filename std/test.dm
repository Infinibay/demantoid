# Demantoid Standard Library — Testing, RSpec-Style Spec DSL, Factories, Mocks & Micro-Benchmarking
# Features:
#   - Classic assertion helpers (`eq!`, `ne!`, `approx!`, `true!`, `false!`, `ok!`, `err!`, `some!`, `none!`)
#   - Ambient Ruby RSpec DSL (`describe "..." do`, `context "..." do`, `it "..." do`, `xit`, `pending`,
#     `before_all`, `after_all`, `before_each`, `after_each`, unified `expect(val)`)
#   - Explicit `SpecSuite` BDD DSL (`SpecSuite`, `run_specs!`, `describe!`, `context!`, `it!`, `DM_TEST_FILTER`)
#   - Native `#[cfg(test)]` Factories (`factory T do ... end`, `Factory.build`, `build_list`, `build_pair`, `T.factory`)
#   - Native `#[cfg(test)]` Stubs, Mocks, Spies & Trait Doubles (`allow`, `expect_call`, `expect_no_call`, `spy`, `mock(Trait)`, `with_mocks`, `in_order`)
#   - Extensible `trait Matcher[T]` with `expect_to_match` / `expect_not_to_match` and `to_satisfy`

module StdTest

import std.prelude
import std.os
import std.io.fs

#[cfg(test)]
extern_spec("dm_rt", allocator: :none)
  safe def dm_mock_scope_enter -> UInt64
  safe def dm_mock_scope_exit(scope_id: UInt64) -> Int32
  safe def dm_spec_is_active -> Int32
  safe def dm_spec_fail(msg: StrView)
end

# ============================================================
# Formally Verified Range & Assertion Bound Helpers
# ============================================================

pub verified total def in_closed_range?(val: Int64, lo: Int64, hi: Int64) -> res: Bool
  requires lo <= hi
  ensures  res == (val >= lo && val <= hi)

  val >= lo && val <= hi
end

pub verified total def clamp_bench_iters(iters: Int64) -> res: Int64
  ensures res >= 1 && (iters < 1 ==> res == 1) && (iters >= 1 ==> res == iters)

  if iters < 1
    1
  else
    iters
  end
end

# ============================================================
# 1. Classic Assertion Helpers (100% Backwards Compatible)
# ============================================================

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
  if actual.nan? || expected.nan? || eps.nan? || eps < 0.0 || diff.nan? || diff > eps
    eputs "FAIL test.approx!: expected #{expected} +/- #{eps}, got #{actual} (diff=#{diff})"
    assert(false)
  end
end

pub def true!(cond: Bool, label: StrView)
  if !cond
    eputs "FAIL test.true!: #{label}"
    assert(false)
  end
end

pub def false!(cond: Bool, label: StrView)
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
      while true
      end
  end
end

pub def err![T, E](res: Result[T, E]) -> E
  match res
    when Err(e) then e
    when Ok(_)
      eputs "FAIL test.err!: expected Err, got Ok"
      assert(false)
      while true
      end
  end
end

pub def some![T](opt: Option[T]) -> T
  match opt
    when Some(v) then v
    when None
      eputs "FAIL test.some!: expected Some, got None"
      assert(false)
      while true
      end
  end
end

pub def none![T](opt: Option[T])
  if opt.some?
    eputs "FAIL test.none!: expected None, got Some"
    assert(false)
  end
end

# ============================================================
# 2. Spec Failure Recording Bridge (Soft Failures inside `it!`)
# ============================================================

const SPEC_ACTIVE_KEY: StrView = "__DM_SPEC_ACTIVE"
const SPEC_FAILS_KEY: StrView = "__DM_SPEC_FAILS"

# Records an expectation failure: inside an active `SpecSuite` `it!` block, appends the
# failure so `after_each`/`after_all` and remaining examples still run; outside a suite,
# fails immediately with a diagnostic message.
pub def fail_expectation!(msg: StrView)
  if Env.has?(SPEC_ACTIVE_KEY)
    prev = if Env.has?(SPEC_FAILS_KEY) then Env.get(SPEC_FAILS_KEY) else "" end
    next_val = if prev.empty? then msg.to_string else "#{prev}\n#{msg}" end
    _ = os.set_env!(SPEC_FAILS_KEY, next_val)
  else
    #[cfg(test)]
    if dm_rt.dm_spec_is_active() != 0
      dm_rt.dm_spec_fail(msg)
      return
    end
    eputs "FAIL expectation: #{msg}"
    assert(false)
  end
end

# ============================================================
# 3. Extensible Custom Matcher Trait (`Matcher[T]`)
# ============================================================

pub trait Matcher[T]
  def matches?(actual: T) -> Bool
  def failure_message(actual: T) -> String
  def negated_failure_message(actual: T) -> String
end

# Built-in example matchers implementing `Matcher[T]`
pub struct BePositiveMatcher
  tag: Int64
end

impl Matcher[Int64] for BePositiveMatcher
  pub def matches?(actual: Int64) -> Bool = actual > 0
  pub def failure_message(actual: Int64) -> String = "expected #{actual} to be positive (> 0)"
  pub def negated_failure_message(actual: Int64) -> String = "expected #{actual} not to be positive"
end

pub def be_positive -> BePositiveMatcher
  BePositiveMatcher.new(tag: 0)
end

pub struct BeEvenMatcher
  tag: Int64
end

impl Matcher[Int64] for BeEvenMatcher
  pub def matches?(actual: Int64) -> Bool = (actual % 2) == 0
  pub def failure_message(actual: Int64) -> String = "expected #{actual} to be even"
  pub def negated_failure_message(actual: Int64) -> String = "expected #{actual} not to be even"
end

pub def be_even -> BeEvenMatcher
  BeEvenMatcher.new(tag: 0)
end

pub struct InRangeMatcher
  lo: Int64
  hi: Int64
end

impl Matcher[Int64] for InRangeMatcher
  pub def matches?(actual: Int64) -> Bool = actual >= @lo && actual <= @hi
  pub def failure_message(actual: Int64) -> String = "expected #{actual} to be in range [#{@lo}, #{@hi}]"
  pub def negated_failure_message(actual: Int64) -> String = "expected #{actual} not to be in range [#{@lo}, #{@hi}]"
end

pub def be_in_range(lo: Int64, hi: Int64) -> InRangeMatcher
  InRangeMatcher.new(lo: lo, hi: hi)
end

# Evaluates a custom `Matcher[T]` against `actual` (positive expectation).
pub def expect_to_match[T, M: Matcher[T]](actual: T, matcher: M)
  if !matcher.matches?(actual)
    fail_expectation!(matcher.failure_message(actual))
  end
end

# Evaluates a custom `Matcher[T]` against `actual` (negated expectation).
pub def expect_not_to_match[T, M: Matcher[T]](actual: T, matcher: M)
  if matcher.matches?(actual)
    fail_expectation!(matcher.negated_failure_message(actual))
  end
end

# ============================================================
# 4. Fluent Chainable Expectations (`expect`, `expect_*`)
# ============================================================

pub struct Expectation[T]
  actual: T
end

impl Expectation[T]
  pub def to_eq(expected: T) -> Expectation[T]
    if !@actual.equals?(expected)
      fail_expectation!("expected #{@actual.to_s} to equal #{expected.to_s}")
    end
    Expectation[T].new(actual: @actual)
  end

  pub def not_to_eq(unexpected: T) -> Expectation[T]
    if @actual.equals?(unexpected)
      fail_expectation!("expected #{@actual.to_s} not to equal #{unexpected.to_s}")
    end
    Expectation[T].new(actual: @actual)
  end

  pub def to_be_gt(other: T) -> Expectation[T]
    if @actual.compare(other) <= 0
      fail_expectation!("expected #{@actual.to_s} to be > #{other.to_s}")
    end
    Expectation[T].new(actual: @actual)
  end

  pub def to_be_ge(other: T) -> Expectation[T]
    if @actual.compare(other) < 0
      fail_expectation!("expected #{@actual.to_s} to be >= #{other.to_s}")
    end
    Expectation[T].new(actual: @actual)
  end

  pub def to_be_lt(other: T) -> Expectation[T]
    if @actual.compare(other) >= 0
      fail_expectation!("expected #{@actual.to_s} to be < #{other.to_s}")
    end
    Expectation[T].new(actual: @actual)
  end

  pub def to_be_le(other: T) -> Expectation[T]
    if @actual.compare(other) > 0
      fail_expectation!("expected #{@actual.to_s} to be <= #{other.to_s}")
    end
    Expectation[T].new(actual: @actual)
  end

  pub def to_be_between(lo: T, hi: T) -> Expectation[T]
    if @actual.compare(lo) < 0 || @actual.compare(hi) > 0
      fail_expectation!("expected #{@actual.to_s} to be between #{lo.to_s} and #{hi.to_s}")
    end
    Expectation[T].new(actual: @actual)
  end

  # Inline predicate matcher using first-class `Fn(T) -> Bool`
  pub def to_satisfy(desc: StrView, pred: Fn(T) -> Bool) -> Expectation[T]
    if !pred(@actual)
      fail_expectation!("expected value to satisfy: #{desc}")
    end
    Expectation[T].new(actual: @actual)
  end

  pub def not_to_satisfy(desc: StrView, pred: Fn(T) -> Bool) -> Expectation[T]
    if pred(@actual)
      fail_expectation!("expected value NOT to satisfy: #{desc}")
    end
    Expectation[T].new(actual: @actual)
  end
end

pub def expect[T](val: T) -> Expectation[T]
  Expectation[T].new(actual: val)
end

# --- BoolExpectation ---
pub struct BoolExpectation
  actual: Bool
end

impl BoolExpectation
  pub def to_be_true -> BoolExpectation
    if !@actual
      fail_expectation!("expected true, got false")
    end
    BoolExpectation.new(actual: @actual)
  end

  pub def to_be_false -> BoolExpectation
    if @actual
      fail_expectation!("expected false, got true")
    end
    BoolExpectation.new(actual: @actual)
  end

  pub def to_eq(expected: Bool) -> BoolExpectation
    if @actual != expected
      fail_expectation!("expected #{expected}, got #{@actual}")
    end
    BoolExpectation.new(actual: @actual)
  end
end

pub def expect_bool(val: Bool) -> BoolExpectation
  BoolExpectation.new(actual: val)
end

# --- FloatExpectation ---
pub struct FloatExpectation
  actual: Float64
end

impl FloatExpectation
  pub def to_approx(expected: Float64, eps: Float64) -> FloatExpectation
    diff = (@actual - expected).abs
    if @actual.nan? || expected.nan? || eps.nan? || eps < 0.0 || diff.nan? || diff > eps
      fail_expectation!("expected #{@actual} to be within #{eps} of #{expected} (diff=#{diff})")
    end
    FloatExpectation.new(actual: @actual)
  end

  pub def to_be_nan -> FloatExpectation
    if !@actual.nan?
      fail_expectation!("expected NaN, got #{@actual}")
    end
    FloatExpectation.new(actual: @actual)
  end

  pub def not_to_be_nan -> FloatExpectation
    if @actual.nan?
      fail_expectation!("expected non-NaN Float64, got NaN")
    end
    FloatExpectation.new(actual: @actual)
  end

  pub def to_be_gt(other: Float64) -> FloatExpectation
    if @actual.nan? || other.nan? || @actual <= other
      fail_expectation!("expected #{@actual} to be > #{other}")
    end
    FloatExpectation.new(actual: @actual)
  end

  pub def to_be_ge(other: Float64) -> FloatExpectation
    if @actual.nan? || other.nan? || @actual < other
      fail_expectation!("expected #{@actual} to be >= #{other}")
    end
    FloatExpectation.new(actual: @actual)
  end

  pub def to_be_lt(other: Float64) -> FloatExpectation
    if @actual.nan? || other.nan? || @actual >= other
      fail_expectation!("expected #{@actual} to be < #{other}")
    end
    FloatExpectation.new(actual: @actual)
  end

  pub def to_be_le(other: Float64) -> FloatExpectation
    if @actual.nan? || other.nan? || @actual > other
      fail_expectation!("expected #{@actual} to be <= #{other}")
    end
    FloatExpectation.new(actual: @actual)
  end
end

pub def expect_f64(val: Float64) -> FloatExpectation
  FloatExpectation.new(actual: val)
end

# --- StrExpectation ---
pub struct StrExpectation
  actual: String
end

impl StrExpectation
  pub def to_eq(expected: StrView) -> StrExpectation
    if @actual != expected
      fail_expectation!("expected \"#{@actual}\" to equal \"#{expected}\"")
    end
    StrExpectation.new(actual: @actual.clone)
  end

  pub def not_to_eq(unexpected: StrView) -> StrExpectation
    if @actual == unexpected
      fail_expectation!("expected \"#{@actual}\" not to equal \"#{unexpected}\"")
    end
    StrExpectation.new(actual: @actual.clone)
  end

  pub def to_contain(sub: StrView) -> StrExpectation
    if @actual.find(sub).none?
      fail_expectation!("expected \"#{@actual}\" to contain \"#{sub}\"")
    end
    StrExpectation.new(actual: @actual.clone)
  end

  pub def not_to_contain(sub: StrView) -> StrExpectation
    if @actual.find(sub).some?
      fail_expectation!("expected \"#{@actual}\" not to contain \"#{sub}\"")
    end
    StrExpectation.new(actual: @actual.clone)
  end

  pub def to_start_with(prefix: StrView) -> StrExpectation
    if !@actual.starts_with?(prefix)
      fail_expectation!("expected \"#{@actual}\" to start with \"#{prefix}\"")
    end
    StrExpectation.new(actual: @actual.clone)
  end

  pub def to_end_with(suffix: StrView) -> StrExpectation
    if !@actual.ends_with?(suffix)
      fail_expectation!("expected \"#{@actual}\" to end with \"#{suffix}\"")
    end
    StrExpectation.new(actual: @actual.clone)
  end

  pub def to_be_empty -> StrExpectation
    if !@actual.empty?
      fail_expectation!("expected \"#{@actual}\" to be empty")
    end
    StrExpectation.new(actual: @actual.clone)
  end

  pub def not_to_be_empty -> StrExpectation
    if @actual.empty?
      fail_expectation!("expected string not to be empty")
    end
    StrExpectation.new(actual: @actual.clone)
  end

  pub def to_have_len(expected_len: Int64) -> StrExpectation
    got = @actual.size
    if got != expected_len
      fail_expectation!("expected string \"#{@actual}\" to have length #{expected_len}, got #{got}")
    end
    StrExpectation.new(actual: @actual.clone)
  end
end

pub def expect_str(val: StrView) -> StrExpectation
  StrExpectation.new(actual: val.to_string)
end

# --- OptionExpectation[T] ---
pub struct OptionExpectation[T]
  actual: Option[T]
end

impl OptionExpectation[T]
  pub def to_be_some -> OptionExpectation[T]
    if @actual.none?
      fail_expectation!("expected Some(...), got None")
    end
    OptionExpectation[T].new(actual: @actual)
  end

  pub def to_be_none -> OptionExpectation[T]
    if @actual.some?
      fail_expectation!("expected None, got Some(...)")
    end
    OptionExpectation[T].new(actual: @actual)
  end

  pub def to_be_some_eq(expected: T) -> OptionExpectation[T]
    match @actual
      when Some(v)
        if !v.equals?(expected)
          fail_expectation!("expected Some(#{expected.to_s}), got Some(#{v.to_s})")
        end
      when None
        fail_expectation!("expected Some(#{expected.to_s}), got None")
    end
    OptionExpectation[T].new(actual: @actual)
  end
end

pub def expect_opt[T](val: Option[T]) -> OptionExpectation[T]
  OptionExpectation[T].new(actual: val)
end

# --- ResultExpectation[T, E] ---
pub struct ResultExpectation[T, E]
  actual: Result[T, E]
end

impl ResultExpectation[T, E]
  pub def to_be_ok -> ResultExpectation[T, E]
    if @actual.err?
      fail_expectation!("expected Ok(...), got Err(...)")
    end
    ResultExpectation[T, E].new(actual: @actual)
  end

  pub def to_be_err -> ResultExpectation[T, E]
    if @actual.ok?
      fail_expectation!("expected Err(...), got Ok(...)")
    end
    ResultExpectation[T, E].new(actual: @actual)
  end

  pub def to_be_ok_eq(expected: T) -> ResultExpectation[T, E]
    match @actual
      when Ok(v)
        if !v.equals?(expected)
          fail_expectation!("expected Ok(#{expected.to_s}), got Ok(#{v.to_s})")
        end
      when Err(_)
        fail_expectation!("expected Ok(#{expected.to_s}), got Err(...)")
    end
    ResultExpectation[T, E].new(actual: @actual)
  end
end

pub def expect_res[T, E](val: Result[T, E]) -> ResultExpectation[T, E]
  ResultExpectation[T, E].new(actual: val)
end

# ============================================================
# 5. RSpec-Style SpecSuite (Nested describe/context, Hooks, Filter, Report)
# ============================================================

pub struct SpecFailure
  full_name: String
  detail: String
end

def spec_indent(depth: Int64) -> String
  mut buf = String.with_capacity(depth * 2 + 2)
  i = 0
  while i < depth
    buf << "  "
    i += 1
  end
  buf
end

def print_prefixed_lines(text: StrView, prefix: StrView)
  len = text.size
  pos = 0
  while pos < len
    rest = text.slice(pos, len)
    match rest.find_char('\n')
      when Some(nl)
        puts "#{prefix}#{rest.slice(0, nl)}"
        pos = pos + nl + 1
      when None
        puts "#{prefix}#{rest}"
        break
    end
  end
end

def spec_use_color? -> Bool
  !Env.has?("NO_COLOR")
end

def spec_ansi(code: StrView, text: StrView) -> String
  return text.to_string if !spec_use_color?
  mut buf = String.with_capacity(code.size + text.size + 10)
  buf.push_byte!(27_u8)
  buf << "["
  buf << code
  buf << "m"
  buf << text
  buf.push_byte!(27_u8)
  buf << "[0m"
  buf
end

pub struct SpecSuite
  group_names: Array[String]
  group_ran_any: Array[Bool]
  before_all_hooks: Array[Fn()]
  before_all_depths: Array[Int64]
  before_all_ran: Array[Bool]
  after_all_hooks: Array[Fn()]
  after_all_depths: Array[Int64]
  before_each_hooks: Array[Fn()]
  before_each_depths: Array[Int64]
  after_each_hooks: Array[Fn()]
  after_each_depths: Array[Int64]
  failures: Array[SpecFailure]
  passed_count: Int64
  failed_count: Int64
  pending_count: Int64
  filtered_count: Int64
  filter: String
  start_ns: Int64
end

impl SpecSuite
  pub def new -> SpecSuite
    flt = if Env.has?("DM_TEST_FILTER") then Env.get("DM_TEST_FILTER") else "" end
    SpecSuite.new(
      group_names: Array[String].new,
      group_ran_any: Array[Bool].new,
      before_all_hooks: Array[Fn()].new,
      before_all_depths: Array[Int64].new,
      before_all_ran: Array[Bool].new,
      after_all_hooks: Array[Fn()].new,
      after_all_depths: Array[Int64].new,
      before_each_hooks: Array[Fn()].new,
      before_each_depths: Array[Int64].new,
      after_each_hooks: Array[Fn()].new,
      after_each_depths: Array[Int64].new,
      failures: Array[SpecFailure].new,
      passed_count: 0,
      failed_count: 0,
      pending_count: 0,
      filtered_count: 0,
      filter: flt,
      start_ns: Clock.monotonic_ns
    )
  end

  pub def with_filter!(substr: StrView)
    @filter = substr.to_string
  end

  pub def passed -> Int64 = @passed_count
  pub def failed -> Int64 = @failed_count
  pub def pending -> Int64 = @pending_count
  pub def filtered -> Int64 = @filtered_count
  pub def total -> Int64 = @passed_count + @failed_count + @pending_count
  pub def ok? -> Bool = @failed_count == 0

  def current_depth -> Int64
    @group_names.size.to_int
  end

  def full_example_name(example: StrView) -> String
    mut buf = String.with_capacity(64)
    n = @group_names.size.to_int
    i = 0
    while i < n
      buf << @group_names[i]
      buf << " > "
      i += 1
    end
    buf << example
    buf
  end

  def matches_filter?(full_name: StrView) -> Bool
    if Env.has?("DM_TEST_EXACT_FILTERS")
      exact = Env.get("DM_TEST_EXACT_FILTERS")
      if !exact.empty?
        wrapped = "\n#{exact}\n"
        needle = "\n#{full_name}\n"
        return false if wrapped.find(needle).none?
      end
    end
    return true if @filter.empty?
    full_name.find(@filter).some?
  end

  pub def before_all!(hook: Fn())
    @before_all_hooks.push!(hook)
    @before_all_depths.push!(current_depth)
    @before_all_ran.push!(false)
  end

  pub def after_all!(hook: Fn())
    @after_all_hooks.push!(hook)
    @after_all_depths.push!(current_depth)
  end

  pub def before_each!(hook: Fn())
    @before_each_hooks.push!(hook)
    @before_each_depths.push!(current_depth)
  end

  pub def after_each!(hook: Fn())
    @after_each_hooks.push!(hook)
    @after_each_depths.push!(current_depth)
  end

  def ensure_before_all_ran!
    n = @before_all_hooks.size.to_int
    i = 0
    while i < n
      if !@before_all_ran[i]
        @before_all_ran[i] = true
        @before_all_hooks[i]()
      end
      i += 1
    end
    gn = @group_ran_any.size.to_int
    g = 0
    while g < gn
      @group_ran_any[g] = true
      g += 1
    end
  end

  def run_before_each!
    # Parent -> child order
    n = @before_each_hooks.size.to_int
    i = 0
    while i < n
      @before_each_hooks[i]()
      i += 1
    end
  end

  def run_after_each!
    # Child -> parent order (reverse)
    i = @after_each_hooks.size.to_int - 1
    while i >= 0
      @after_each_hooks[i]()
      i -= 1
    end
  end

  def pop_scope!(depth: Int64)
    ran_here = if depth > 0 && depth <= @group_ran_any.size.to_int
      @group_ran_any[depth - 1]
    else
      false
    end

    # Execute after_all hooks registered at this depth (LIFO) if any example ran in this scope
    if ran_here
      i = @after_all_hooks.size.to_int - 1
      while i >= 0
        if @after_all_depths[i] == depth
          @after_all_hooks[i]()
        end
        i -= 1
      end
    end

    # Pop all hooks belonging to `depth`
    while !@before_all_depths.empty? && @before_all_depths[@before_all_depths.size.to_int - 1] == depth
      _ = @before_all_depths.pop!
      _ = @before_all_hooks.pop!
      _ = @before_all_ran.pop!
    end
    while !@after_all_depths.empty? && @after_all_depths[@after_all_depths.size.to_int - 1] == depth
      _ = @after_all_depths.pop!
      _ = @after_all_hooks.pop!
    end
    while !@before_each_depths.empty? && @before_each_depths[@before_each_depths.size.to_int - 1] == depth
      _ = @before_each_depths.pop!
      _ = @before_each_hooks.pop!
    end
    while !@after_each_depths.empty? && @after_each_depths[@after_each_depths.size.to_int - 1] == depth
      _ = @after_each_depths.pop!
      _ = @after_each_hooks.pop!
    end
    if !@group_names.empty?
      _ = @group_names.pop!
    end
    if !@group_ran_any.empty?
      _ = @group_ran_any.pop!
    end
  end

  pub def describe!(name: StrView, body: Fn(mut SpecSuite))
    depth = current_depth
    ind = spec_indent(depth)
    puts "#{ind}#{spec_ansi("1", name)}"
    @group_names.push!(name.to_string)
    @group_ran_any.push!(false)
    new_depth = current_depth
    body(mut self)
    pop_scope!(new_depth)
  end

  pub def context!(name: StrView, body: Fn(mut SpecSuite))
    describe!(name, body)
  end

  pub def it!(name: StrView, body: Fn())
    full = full_example_name(name)
    if !matches_filter?(full)
      @filtered_count += 1
      return
    end

    ensure_before_all_ran!()

    _ = os.set_env!(SPEC_ACTIVE_KEY, "1")
    _ = os.remove_env!(SPEC_FAILS_KEY)

    #[cfg(test)]
    mock_scope = dm_rt.dm_mock_scope_enter()

    run_before_each!()
    body()
    run_after_each!()

    #[cfg(test)]
    _ = dm_rt.dm_mock_scope_exit(mock_scope)

    fail_msg = if Env.has?(SPEC_FAILS_KEY) then Env.get(SPEC_FAILS_KEY) else "" end
    _ = os.remove_env!(SPEC_ACTIVE_KEY)
    _ = os.remove_env!(SPEC_FAILS_KEY)

    ind = spec_indent(current_depth)
    if fail_msg.empty?
      @passed_count += 1
      puts "#{ind}#{spec_ansi("32", "✓")} #{name}"
    else
      @failed_count += 1
      @failures.push!(SpecFailure.new(full_name: full, detail: fail_msg.clone))
      puts "#{ind}#{spec_ansi("31", "✗ #{name}")}"
      print_prefixed_lines(fail_msg, "#{ind}  -> ")
    end
  end

  pub def xit!(name: StrView, body: Fn())
    _ = body
    pending!(name)
  end

  pub def pending!(name: StrView)
    full = full_example_name(name)
    if !matches_filter?(full)
      @filtered_count += 1
      return
    end
    @pending_count += 1
    ind = spec_indent(current_depth)
    puts "#{ind}#{spec_ansi("33", "○ #{name} (PENDING)")}"
  end

  # Prints failures and summary line; returns true iff 0 examples failed.
  pub def summary! -> Bool
    elapsed_ms = (Clock.monotonic_ns - @start_ns).to_f64 / 1000000.0
    nfail = @failures.size.to_int
    if nfail > 0
      puts ""
      puts "Failures:"
      i = 0
      while i < nfail
        f = @failures[i]
        puts "  #{i + 1}) #{f.full_name}"
        print_prefixed_lines(f.detail, "     ")
        i += 1
      end
    end

    puts ""
    tot = total
    filt_note = if @filtered_count > 0 then ", #{@filtered_count} filtered" else "" end
    line = "#{tot} examples, #{@passed_count} passed, #{@failed_count} failed, #{@pending_count} pending#{filt_note} (#{Math.fmt_f64(elapsed_ms, 2_i32)} ms)"
    if @failed_count == 0
      puts spec_ansi("32", line)
    else
      puts spec_ansi("31", line)
    end
    @failed_count == 0
  end

  # Prints summary and aborts with non-zero exit code if any example failed.
  pub def finish!
    if !summary!()
      assert(false)
    end
  end
end

# Top-level ergonomic RSpec runners
pub def run_specs!(body: Fn(mut SpecSuite))
  suite = SpecSuite.new
  body(mut suite)
  suite.finish!
end

pub def describe(name: StrView, body: Fn(mut SpecSuite))
  suite = SpecSuite.new
  suite.describe!(name, body)
  suite.finish!
end

# ============================================================
# 6. Micro-Benchmarking Timer (`BenchTimer`)
# ============================================================

pub struct BenchTimer
  name: String
  iters: Int64
  start_ns: Int64
end

impl BenchTimer
  pub def start(name: StrView, iters: Int64) -> BenchTimer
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

# ============================================================
# 7. Snapshot Testing (`expect_snapshot!`)
# ============================================================

# Compares `actual` against `__snapshots__/<name>.snap`.
# Creates or overwrites the snapshot when `DM_UPDATE_SNAPSHOTS=1` (or `dm test --update-snapshots`)
# is set, or when the snapshot file does not exist yet.
pub def expect_snapshot!(name: StrView, actual: StrView)
  dir = "__snapshots__"
  snap_path = "#{dir}/#{name}.snap"
  updating = Env.has?("DM_UPDATE_SNAPSHOTS") && Env.get("DM_UPDATE_SNAPSHOTS") == "1"
  if updating || !File.exists?(snap_path)
    _ = fs.mkdir_all(dir, 493_i32)
    File.write(snap_path, actual)
    return
  end
  expected = File.read(snap_path)
  if expected != actual
    fail_expectation!(
      "snapshot mismatch for '#{name}' (#{snap_path}):\n  expected: #{expected}\n  actual:   #{actual}\n  help: run with `DM_UPDATE_SNAPSHOTS=1` (or `dm test --update-snapshots`) to update"
    )
  end
end
