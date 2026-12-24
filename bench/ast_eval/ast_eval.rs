// Arena-based AST Expression Evaluator Benchmark (7-variant enum, 5,000,000 evals)

#[derive(Clone, Copy)]
enum Expr {
    Lit(i64),
    Neg(i32),
    Add(i32, i32),
    Sub(i32, i32),
    Mul(i32, i32),
    Div(i32, i32),
    IfZero(i32, i32, i32),
}

fn eval_expr(arena: &[Expr], idx: i32) -> i64 {
    match arena[idx as usize] {
        Expr::Lit(v) => v,
        Expr::Neg(a) => -eval_expr(arena, a),
        Expr::Add(a, b) => eval_expr(arena, a) + eval_expr(arena, b),
        Expr::Sub(a, b) => eval_expr(arena, a) - eval_expr(arena, b),
        Expr::Mul(a, b) => eval_expr(arena, a) * eval_expr(arena, b),
        Expr::Div(a, b) => {
            let l = eval_expr(arena, a);
            let r = eval_expr(arena, b);
            if r == 0 { l } else { l / r }
        }
        Expr::IfZero(a, b, c) => {
            let cond = eval_expr(arena, a);
            if cond == 0 {
                eval_expr(arena, b)
            } else {
                eval_expr(arena, c)
            }
        }
    }
}

fn main() {
    let mut arena = Vec::with_capacity(20);
    arena.push(Expr::Lit(1));
    arena.push(Expr::Lit(2));
    arena.push(Expr::Lit(3));
    arena.push(Expr::Lit(7));
    arena.push(Expr::Lit(5));
    arena.push(Expr::Lit(3));
    arena.push(Expr::Add(0, 3));
    arena.push(Expr::Sub(1, 4));
    arena.push(Expr::Mul(6, 7));
    arena.push(Expr::Neg(8));
    arena.push(Expr::Add(2, 5));
    arena.push(Expr::Div(9, 10));
    arena.push(Expr::Sub(0, 1));
    arena.push(Expr::Mul(11, 6));
    arena.push(Expr::Add(13, 2));
    arena.push(Expr::Sub(10, 7));
    arena.push(Expr::IfZero(12, 14, 15));
    arena.push(Expr::Add(16, 11));
    arena.push(Expr::Mul(17, 5));
    arena.push(Expr::Sub(18, 9));

    let mut checksum: i64 = 0;
    for i in 0_i64..5_000_000 {
        let x = (i & 63) - 32;
        let y = ((i >> 2) & 63) - 32;
        let z = ((i >> 4) & 31) + 1;
        arena[0] = Expr::Lit(x);
        arena[1] = Expr::Lit(y);
        arena[2] = Expr::Lit(z);
        let res = eval_expr(&arena, 19);
        checksum += res;
    }

    println!("{}", checksum);
}
