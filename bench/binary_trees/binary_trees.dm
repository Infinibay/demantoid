# Computer Language Benchmarks Game: binary-trees (arena-backed)
# Allocates, traverses, and frees complete binary trees up to depth 16.

module BenchBinaryTrees

struct Node
  left: Int32
  right: Int32
end

def make_tree!(mut arena: Array[Node], depth: Int64) -> Int32
  idx = arena.len.to_i32
  arena.push!(Node.new(left: -1_i32, right: -1_i32))
  if depth > 0
    l = make_tree!(mut arena, depth - 1)
    r = make_tree!(mut arena, depth - 1)
    arena[idx.to_i64].left = l
    arena[idx.to_i64].right = r
  end
  idx
end

def check_tree(arena: Array[Node], idx: Int32) -> Int64
  node = arena[idx.to_i64]
  if node.left < 0_i32
    1
  else
    1 + check_tree(arena, node.left) + check_tree(arena, node.right)
  end
end

def main
  min_depth = 4
  max_depth = 16
  stretch_depth = max_depth + 1

  mut stretch = Array[Node].with_capacity((1 << (stretch_depth + 1)).to_u64)
  stretch_root = make_tree!(mut stretch, stretch_depth)
  puts "stretch tree of depth #{stretch_depth}\t check: #{check_tree(stretch, stretch_root)}"

  mut long_lived = Array[Node].with_capacity((1 << (max_depth + 1)).to_u64)
  long_root = make_tree!(mut long_lived, max_depth)

  depth = min_depth
  while depth <= max_depth
    iterations = 1 << (max_depth - depth + min_depth)
    check = 0
    cap = (1 << (depth + 1)).to_u64
    i = 0
    while i < iterations
      mut arena = Array[Node].with_capacity(cap)
      root = make_tree!(mut arena, depth)
      check += check_tree(arena, root)
      i += 1
    end
    puts "#{iterations}\t trees of depth #{depth}\t check: #{check}"
    depth += 2
  end

  puts "long lived tree of depth #{max_depth}\t check: #{check_tree(long_lived, long_root)}"
end
