# Example 08: Owned Recursive Trees & ASTs with `indirect` & `Box[T]` (Layer 1, Zero Pool, Zero `<'a>`)
# Demonstrates:
# - `indirect enum Expr` for recursive ASTs with zero Pool/Handle boilerplate
# - `indirect` field (`tail: indirect ListNode?`, 8-byte niche Option[Box[T]]) for singly-linked lists
# - Explicit `Box[T]` ownership, auto-deref field access, deep clone, and deterministic RAII Drop
# - Formal verification (`verified total def`) over an `indirect enum` with `dm verify`

module RecursiveAstBox

# 1. Recursive AST: `indirect enum` automatically boxes recursive payloads on the heap.
#    Every node has a single owner and is freed recursively on scope exit (0 GC, 0 <'a>).
pub indirect enum Expr =
  | Lit(Int64)
  | Add(Expr, Expr)
  | Mul(Expr, Expr)
  | Neg(Expr)

pub def eval(e: Expr) -> Int64
  match e
  when Expr::Lit(n)    then n
  when Expr::Add(a, b) then eval(a) + eval(b)
  when Expr::Mul(a, b) then eval(a) * eval(b)
  when Expr::Neg(x)    then -eval(x)
  end
end

# 2. Formal verification works seamlessly over `indirect enum` and `Box[T]` (transparent in VIR):
pub indirect enum BoundedExpr =
  | Const(Int64)
  | Plus(BoundedExpr, BoundedExpr)

pub verified total def eval_leaf_or_clamp(e: BoundedExpr, fallback: Int64) -> r: Int64
  requires fallback >= 0 && fallback <= 1_000
  ensures  r >= 0 && r <= 1_000

  match e
  when BoundedExpr::Const(n)
    if n < 0
      0
    elsif n > 1_000
      1_000
    else
      n
    end
  when _
    fallback
  end
end

pub verified total def boxed_clamp(b: Box[Int64], lo: Int64, hi: Int64) -> r: Int64
  requires lo <= hi
  ensures  r >= lo && r <= hi
  v = b.value
  if v < lo
    lo
  elsif v > hi
    hi
  else
    v
  end
end

# 3. Recursive owned struct: `tail: indirect ListNode?` compiles to an 8-byte niche pointer
#    (null = None, non-null = Some(Box[ListNode])) — zero tag overhead!
pub struct ListNode
  head: Int64
  tail: indirect ListNode?
end

pub def sum_list(node: ListNode) -> Int64
  rest = if t = node.tail then sum_list(t) else 0 end
  node.head + rest
end

def main -> Int64
  puts "=== OWNED RECURSIVE TREES & ASTS (`indirect` + `Box[T]`) ==="

  # Build AST: -(2 + 3 * 4) = -14
  ast = Expr::Neg(Expr::Add(Expr::Lit(2), Expr::Mul(Expr::Lit(3), Expr::Lit(4))))
  result = eval(ast)
  assert result == -14
  puts "eval(-(2 + 3 * 4)) = #{result}"

  # Independent MVS value semantics: deep-cloning `ast` produces a separate tree
  ast_copy = ast
  assert eval(ast_copy) == -14

  # Verified `indirect enum` and `Box[T]` evaluation (proved natively by `dm verify`)
  b = BoundedExpr::Const(1_500)
  bv = eval_leaf_or_clamp(b, 500)
  assert bv == 1_000
  cv = boxed_clamp(Box.new(250), 0, 100)
  assert cv == 100
  puts "verified eval_leaf_or_clamp(1500) = #{bv}, boxed_clamp(250, 0, 100) = #{cv}"

  # Recursive struct with 8-byte niche `indirect ListNode?` + safe-navigation `?.`
  n3 = ListNode.new(head: 30, tail: nil)
  n2 = ListNode.new(head: 20, tail: n3)
  n1 = ListNode.new(head: 10, tail: n2)
  assert sum_list(n1) == 60
  third = n1.tail?.tail?.head ?? -1
  assert third == 30
  puts "list sum = #{sum_list(n1)}, third = #{third}"

  # Explicit `Box[T]` with auto-deref field access & mutation
  boxed = Box.new(ListNode.new(head: 7, tail: nil))
  assert boxed.head == 7
  boxed.head = 99
  assert boxed.head == 99
  puts "explicit Box[ListNode].head = #{boxed.head}"
  0
end
