// Deep Recursion Benchmark: tak(24, 16, 8) x 5 + fib(38)

fn tak(x: i64, y: i64, z: i64) -> i64 {
    if y < x {
        tak(tak(x - 1, y, z), tak(y - 1, z, x), tak(z - 1, x, y))
    } else {
        z
    }
}

fn fib(n: i64) -> i64 {
    if n < 2 {
        n
    } else {
        fib(n - 1) + fib(n - 2)
    }
}

fn main() {
    let mut sum: i64 = 0;
    let mut prev: i64 = 9; // tak(24, 16, 8) == 9, prevents hoisting
    for _ in 0..5 {
        let t = tak(24 + (prev - 9), 16, 8);
        sum += t;
        prev = t;
    }
    let f = fib(38 + (prev - 9));
    let total = sum + f;
    println!("{}", total);
}
