// Computer Language Benchmarks Game: binary-trees (arena-backed)
// Allocates, traverses, and frees complete binary trees up to depth 16.

#[derive(Clone, Copy)]
struct Node {
    left: i32,
    right: i32,
}

fn make_tree(arena: &mut Vec<Node>, depth: i32) -> i32 {
    let idx = arena.len() as i32;
    arena.push(Node { left: -1, right: -1 });
    if depth > 0 {
        let l = make_tree(arena, depth - 1);
        let r = make_tree(arena, depth - 1);
        arena[idx as usize].left = l;
        arena[idx as usize].right = r;
    }
    idx
}

fn check_tree(arena: &[Node], idx: i32) -> i64 {
    let node = arena[idx as usize];
    if node.left < 0 {
        1
    } else {
        1 + check_tree(arena, node.left) + check_tree(arena, node.right)
    }
}

fn main() {
    let min_depth = 4;
    let max_depth = 16;
    let stretch_depth = max_depth + 1;

    {
        let mut stretch = Vec::with_capacity(1 << (stretch_depth + 1));
        let root = make_tree(&mut stretch, stretch_depth);
        println!(
            "stretch tree of depth {}\t check: {}",
            stretch_depth,
            check_tree(&stretch, root)
        );
    }

    let mut long_lived = Vec::with_capacity(1 << (max_depth + 1));
    let long_root = make_tree(&mut long_lived, max_depth);

    let mut depth = min_depth;
    while depth <= max_depth {
        let iterations = 1 << (max_depth - depth + min_depth);
        let mut check: i64 = 0;
        let cap = 1 << (depth + 1);
        for _ in 0..iterations {
            let mut arena = Vec::with_capacity(cap);
            let root = make_tree(&mut arena, depth);
            check += check_tree(&arena, root);
        }
        println!("{}\t trees of depth {}\t check: {}", iterations, depth, check);
        depth += 2;
    }

    println!(
        "long lived tree of depth {}\t check: {}",
        max_depth,
        check_tree(&long_lived, long_root)
    );
}
