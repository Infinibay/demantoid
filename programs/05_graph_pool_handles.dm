# Program 05: Safe Graphs & Parent-Linked Trees with `Pool[T]`, `Handle[T]?`, and `PoolCursor[T]`
# Demonstrates:
# - 8-byte niche `Handle[TreeNode]?` (`nil` = no parent; no dummy handles or `has_parent` flags!)
# - O(1) generation-checked `get`, `take!`, `remove!`, and cross-pool `pool_id` safety
# - Ergonomic traversal with `for (h, node) in tree`, `tree.each_mut`, and `tree.with_pair!`
# - 2nd-class `PoolCursor[T]` (`tree.at(h)`) with automatic `?.` handle-field chaining

module GraphPoolHandles

struct TreeNode
  name: String
  value: Int64
  parent: Handle[TreeNode]?    # 8-byte niche Handle (gen == 0 encodes None)
end

def main -> Int64
  puts "=== GRAPHS & PARENT-LINKED TREES WITH POOL + HANDLE? + POOLCURSOR ==="

  tree = Pool[TreeNode].new

  # Insert root and descendants using `Handle[TreeNode]?` (0 <'a>, 0 cycles, 0 dummy flags)
  root_h  = tree.insert!(TreeNode.new(name: "Root".to_string,  value: 100, parent: nil))
  left_h  = tree.insert!(TreeNode.new(name: "Left".to_string,  value: 40,  parent: root_h))
  right_h = tree.insert!(TreeNode.new(name: "Right".to_string, value: 60,  parent: root_h))
  leaf_h  = tree.insert!(TreeNode.new(name: "Leaf".to_string,  value: 25,  parent: left_h))

  puts "Active nodes: #{tree.size}"

  # 1. Ergonomic multi-hop navigation with `tree.at(h)` (2nd-class `PoolCursor[TreeNode]`)
  if cur = tree.at(leaf_h)
    parent_name = cur.parent?.name ?? "none"
    grand_name  = cur.parent?.parent?.name ?? "none"
    puts "Leaf -> parent=#{parent_name} -> grandparent=#{grand_name}"
    assert parent_name == "Left"
    assert grand_name == "Root"
  end

  # 2. Safe non-trapping lookup with `tree.get(h) -> TreeNode?`
  if n = tree.get(left_h)
    assert n.name == "Left" && n.value == 40
  end

  # 3. Direct O(1) mutation + disjoint dual-node mutation with `with_pair!`
  tree[left_h].value += 15
  assert tree[left_h].value == 55

  transferred = tree.with_pair!(left_h, right_h) do |mut a, mut b|
    a.value -= 5
    b.value += 5
  end
  assert transferred && tree[left_h].value == 50 && tree[right_h].value == 65
  # Same-handle aliasing is safely rejected (returns false without running the block)
  assert !tree.with_pair!(left_h, left_h) do |mut a, mut _b|
    a.value = 0
  end

  # 4. Iteration: `for (h, node) in tree` and in-place `tree.each_mut`
  total = 0
  for (_h, node) in tree
    total += node.value
  end
  assert total == 240

  tree.each_mut do |_h, mut node|
    node.value += 1
  end
  assert tree[root_h].value == 101

  # 5. Extract owned value on removal with `take!` (bumping slot generation)
  if taken = tree.take!(leaf_h)
    puts "Extracted node via take!: #{taken.name} (value=#{taken.value})"
    assert taken.name == "Leaf" && taken.value == 26
  end
  assert !tree.contains?(leaf_h)
  assert tree.get(leaf_h) == nil
  assert tree.at(leaf_h) == nil

  # 6. Slot reuse bumps generation: old `leaf_h` stays permanently invalid (no ABA bug!)
  new_h = tree.insert!(TreeNode.new(name: "NewBranch".to_string, value: 99, parent: root_h))
  puts "Reused slot: idx=#{new_h.idx} gen=#{new_h.gen} (old leaf_h gen=#{leaf_h.gen}, alive?=#{tree.contains?(leaf_h)})"
  assert new_h.idx == leaf_h.idx && new_h.gen != leaf_h.gen
  assert !tree.contains?(leaf_h)
  assert tree.contains?(new_h)

  # 7. Cross-pool safety: a handle from another pool is rejected via embedded `pool_id`
  other = Pool[TreeNode].new
  other_h = other.insert!(TreeNode.new(name: "Foreign".to_string, value: 1, parent: nil))
  assert !tree.contains?(other_h)
  assert tree.get(other_h) == nil

  0
end
