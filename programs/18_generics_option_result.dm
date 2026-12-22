# Program 18: Demantoid v0.2 Generics, Option[T], Result[T, E], and Payload Enums
#
# Showcases:
#   1. Generic structs (`Box[T]`, `Pair[A, B]`), generic `impl[T]`, and generic
#      functions (`identity[T]`, `swap![T]`) with zero-cost monomorphization
#   2. Real `Option[T]` / `T?` (`Some`, `None`/`nil`, `.some?`, `.none?`,
#      `.unwrap_or`, lazy `??`, `if v = opt`, `or return`/`or next`/`or break`/`or`,
#      safe navigation `?.`, and `match`)
#   3. Real `Result[T, E]` (`Ok`, `Err`, `.ok?`, `.err?`, multi-step `try`
#      propagation, `or return`, `or fallback`, and `match`)
#   4. Algebraic payload enums (`enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty`)
#
# Compile & run:
#   ./target/debug/dm run programs/18_generics_option_result.dm

module GenericsOptionResultDemo

# ---------------------------------------------------------------------------
# 1. Generic Structs, Generic Impl, and Generic Functions
# ---------------------------------------------------------------------------

struct Box[T]
  val: T
end

impl[T] Box[T]
  def get -> T
    @val
  end

  def set!(v: T)
    @val = v
  end
end

struct Pair[A, B]
  first: A
  second: B
end

def identity[T](x: T) -> T
  x
end

def swap![T](mut a: T, mut b: T)
  tmp = a
  a = b
  b = tmp
end

def test_generics
  # Explicit and inferred monomorphization for Box[T]
  bi = Box[Int64].new(val: 10)
  assert bi.get == 10
  bi.set!(42)
  assert bi.get == 42

  bs = Box[String].new(val: "emerald")
  assert bs.get == "emerald"
  bs.set!("demantoid")
  assert bs.get == "demantoid"

  inferred = Box.new(val: 3.5)
  assert inferred.get == 3.5

  # Multi-parameter generic struct Pair[A, B]
  p1: Pair[Int64, String] = Pair[Int64, String].new(first: 2026, second: "v0.2")
  assert p1.first == 2026
  assert p1.second == "v0.2"

  p2: Pair[String, Bool] = Pair[String, Bool].new(first: "zero_gc", second: true)
  assert p2.first == "zero_gc"
  assert p2.second

  # Generic functions: explicit type args + type inference
  assert identity[Int64](123) == 123
  assert identity("ruby-clean") == "ruby-clean"

  x = 11
  y = 99
  swap![Int64](mut x, mut y)
  assert x == 99 && y == 11

  s1 = "alpha"
  s2 = "omega"
  swap!(mut s1, mut s2)
  assert s1 == "omega" && s2 == "alpha"

  puts "  [OK] Generics: Box[Int64]=#{bi.get}, Box[String]=#{bs.get}, Pair=(#{p1.first}, #{p1.second}), swap=(#{s1}, #{s2})"
end

# ---------------------------------------------------------------------------
# 2. Option[T] / T? — Some, None/nil, ??, if-let, or, ?., and match
# ---------------------------------------------------------------------------

struct Account
  balance: Int64
end

def lookup_even(n: Int64) -> Int64?
  if n % 2 == 0
    Some(n * 10)
  else
    None
  end
end

def lookup_account(active: Bool) -> Account?
  if active
    Some(Account.new(balance: 250))
  else
    nil
  end
end

def expensive_default(mut calls: Int64) -> Int64
  calls += 1
  999
end

def double_even_or_neg(n: Int64) -> Int64
  v = lookup_even(n) or return -1
  v * 2
end

def test_option
  present = lookup_even(4)
  missing = lookup_even(3)

  assert present.some?
  assert !present.none?
  assert present.unwrap == 40
  assert present.unwrap_or(0) == 40

  assert missing.none?
  assert !missing.some?
  assert missing.unwrap_or(77) == 77

  # Lazy `??`: RHS must only run when LHS is None
  fallback_calls = 0
  r1 = present ?? expensive_default(mut fallback_calls)
  assert r1 == 40
  assert fallback_calls == 0

  r2 = missing ?? expensive_default(mut fallback_calls)
  assert r2 == 999
  assert fallback_calls == 1

  # `if v = opt` conditional unwrapping
  unwrapped_a = if v = present
    v + 2
  else
    0
  end
  assert unwrapped_a == 42

  unwrapped_b = if v = missing
    v + 2
  else
    -7
  end
  assert unwrapped_b == -7

  # `match` on Option[T]
  m1 = match present
    when Some(v) then v * 3
    when None then -1
  end
  m2 = match missing
    when Some(v) then v * 3
    when None then -9
  end
  assert m1 == 120
  assert m2 == -9

  # `or return`, `or next`, `or break`, `or fallback`, and safe nav `?.`
  assert double_even_or_neg(6) == 120
  assert double_even_or_neg(5) == -1
  assert((missing or 55) == 55)

  even_sum = 0
  i = 0
  while i < 6
    i += 1
    ev = lookup_even(i) or next
    even_sum += ev
  end
  assert even_sum == 120

  acc_on = lookup_account(true)
  acc_off = lookup_account(false)
  assert((acc_on?.balance ?? 0) == 250)
  assert((acc_off?.balance ?? -1) == -1)

  puts "  [OK] Option[T]/T?: unwrap=#{r1}, lazy ?? calls=#{fallback_calls}, if-let=#{unwrapped_a}, even_sum=#{even_sum}"
end

# ---------------------------------------------------------------------------
# 3. Result[T, E] — Ok, Err, multi-step `try`, `or return`, `or`, `match`
# ---------------------------------------------------------------------------

enum CalcErr = DivByZero | NegativeInput | Overflow

def safe_div(a: Int64, b: Int64) -> Result[Int64, CalcErr]
  if b == 0
    Err(CalcErr::DivByZero)
  elsif a < 0
    Err(CalcErr::NegativeInput)
  else
    Ok(a / b)
  end
end

def bounded_mul(a: Int64, b: Int64) -> Result[Int64, CalcErr]
  if a > 1000000 || b > 1000000
    Err(CalcErr::Overflow)
  else
    Ok(a * b)
  end
end

def compute_pipeline(a: Int64, b: Int64, c: Int64, scale: Int64) -> Result[Int64, CalcErr]
  step1 = try safe_div(a, b)
  step2 = try safe_div(step1, c)
  step3 = try bounded_mul(step2, scale)
  Ok(step3 + 1)
end

def pipeline_or_default(a: Int64, b: Int64) -> Int64
  q = safe_div(a, b) or return -100
  q * 10
end

def err_code(r: Result[Int64, CalcErr]) -> Int64
  match r
    when Ok(v) then v
    when Err(e)
      match e
        when CalcErr::DivByZero then -1
        when CalcErr::NegativeInput then -2
        when CalcErr::Overflow then -3
      end
  end
end

def test_result
  ok_res = safe_div(100, 4)
  err_res = safe_div(100, 0)

  assert ok_res.ok?
  assert !ok_res.err?
  assert ok_res.unwrap == 25

  assert err_res.err?
  assert !err_res.ok?
  assert err_res.unwrap_or(88) == 88

  # Multi-step `try` propagation: success & each error path
  p_ok = compute_pipeline(120, 3, 4, 5)
  assert p_ok.ok?
  assert p_ok.unwrap == 51

  p_div0 = compute_pipeline(120, 0, 4, 5)
  p_neg = compute_pipeline(-12, 3, 4, 5)
  p_ovf = compute_pipeline(120, 3, 4, 2000000)
  assert err_code(p_ok) == 51
  assert err_code(p_div0) == -1
  assert err_code(p_neg) == -2
  assert err_code(p_ovf) == -3

  # `or return` and `or fallback`
  assert pipeline_or_default(42, 6) == 70
  assert pipeline_or_default(42, 0) == -100
  fallback_val = safe_div(-8, 2) or 404
  assert fallback_val == 404

  puts "  [OK] Result[T, E]: try pipeline=#{p_ok.unwrap}, err codes=(#{err_code(p_div0)}, #{err_code(p_neg)}, #{err_code(p_ovf)}), fallback=#{fallback_val}"
end

# ---------------------------------------------------------------------------
# 4. Payload Enums + Exhaustive Pattern Matching
# ---------------------------------------------------------------------------

enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty

def shape_area(s: Shape) -> Float64
  match s
    when Shape::Circle(r) then 3.141592653589793 * r * r
    when Shape::Rect(w, h) then w * h
    when Shape::Empty then 0.0
  end
end

def shape_label(s: Shape) -> String
  match s
    when Shape::Circle(r) then "Circle(r=#{r})"
    when Shape::Rect(w, h) then "Rect(#{w}x#{h})"
    when Shape::Empty then "Empty"
  end
end

def test_payload_enums
  c = Shape::Circle(2.0)
  r = Shape::Rect(4.5, 6.0)
  e = Shape::Empty

  ac = shape_area(c)
  ar = shape_area(r)
  ae = shape_area(e)

  assert ac > 12.56 && ac < 12.57
  assert ar == 27.0
  assert ae == 0.0

  assert shape_label(e) == "Empty"
  puts "  [OK] Payload Enums: #{shape_label(c)} area=#{ac}, #{shape_label(r)} area=#{ar}, #{shape_label(e)} area=#{ae}"
end

def main -> Int64
  puts "=== Program 18: Demantoid v0.2 Generics, Option, Result & Payload Enums ==="
  test_generics
  test_option
  test_result
  test_payload_enums
  puts "ALL V0.2 TYPE SYSTEM SHOWCASE TESTS PASSED!"
  0
end
