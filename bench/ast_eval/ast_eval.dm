# Arena-based AST Expression Evaluator Benchmark (7-variant enum, 5,000,000 evals)

module BenchAstEval

enum Expr = Lit(Int64) | Neg(Int32) | Add(Int32, Int32) | Sub(Int32, Int32) | Mul(Int32, Int32) | Div(Int32, Int32) | IfZero(Int32, Int32, Int32)

def eval_expr(arena: Array[Expr], idx: Int32) -> Int64
  match arena[idx.to_i64]
    when Expr::Lit(v)
      v
    when Expr::Neg(a)
      -eval_expr(arena, a)
    when Expr::Add(a, b)
      eval_expr(arena, a) + eval_expr(arena, b)
    when Expr::Sub(a, b)
      eval_expr(arena, a) - eval_expr(arena, b)
    when Expr::Mul(a, b)
      eval_expr(arena, a) * eval_expr(arena, b)
    when Expr::Div(a, b)
      l = eval_expr(arena, a)
      r = eval_expr(arena, b)
      if r == 0
        l
      else
        l / r
      end
    when Expr::IfZero(a, b, c)
      cond = eval_expr(arena, a)
      if cond == 0
        eval_expr(arena, b)
      else
        eval_expr(arena, c)
      end
  end
end

def main
  mut arena = Array[Expr].with_capacity(20_u64)
  arena.push!(Expr::Lit(1))
  arena.push!(Expr::Lit(2))
  arena.push!(Expr::Lit(3))
  arena.push!(Expr::Lit(7))
  arena.push!(Expr::Lit(5))
  arena.push!(Expr::Lit(3))
  arena.push!(Expr::Add(0_i32, 3_i32))
  arena.push!(Expr::Sub(1_i32, 4_i32))
  arena.push!(Expr::Mul(6_i32, 7_i32))
  arena.push!(Expr::Neg(8_i32))
  arena.push!(Expr::Add(2_i32, 5_i32))
  arena.push!(Expr::Div(9_i32, 10_i32))
  arena.push!(Expr::Sub(0_i32, 1_i32))
  arena.push!(Expr::Mul(11_i32, 6_i32))
  arena.push!(Expr::Add(13_i32, 2_i32))
  arena.push!(Expr::Sub(10_i32, 7_i32))
  arena.push!(Expr::IfZero(12_i32, 14_i32, 15_i32))
  arena.push!(Expr::Add(16_i32, 11_i32))
  arena.push!(Expr::Mul(17_i32, 5_i32))
  arena.push!(Expr::Sub(18_i32, 9_i32))

  checksum = 0
  i = 0
  while i < 5_000_000
    x = (i & 63) - 32
    y = ((i >> 2) & 63) - 32
    z = ((i >> 4) & 31) + 1
    arena[0] = Expr::Lit(x)
    arena[1] = Expr::Lit(y)
    arena[2] = Expr::Lit(z)
    res = eval_expr(arena, 19_i32)
    checksum += res
    i += 1
  end

  puts "#{checksum}"
end
