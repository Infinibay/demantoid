# Program 05: Safe Graphs and Trees with `Pool[T]` + `Handle[T]` (0 <'a>, 0 cycles)
module GraphPoolHandles

struct TreeNode
  name: String
  value: Int64
  has_parent: Bool
  parent: Handle[TreeNode]
end

def main -> Int64
  puts "=== GRAPHS AND TREES WITH POOL + GENERATIONAL HANDLE ==="

  tree = Pool[TreeNode].new

  # Insert root and two children referencing their parent via Handle (8 bytes, Copy, 0 <'a>)
  dummy = Handle[TreeNode].new
  root_h = tree.insert!(TreeNode.new(name: "Root", value: 100, has_parent: false, parent: dummy))
  left_h = tree.insert!(TreeNode.new(name: "Left", value: 40, has_parent: true, parent: root_h))
  right_h = tree.insert!(TreeNode.new(name: "Right", value: 60, has_parent: true, parent: root_h))

  puts "Active nodes: #{tree.size}"
  puts "Root:  #{tree[root_h].name} = #{tree[root_h].value}"
  puts "Left:  #{tree[left_h].name} = #{tree[left_h].value} (parent = #{tree[tree[left_h].parent].name})"
  puts "Right: #{tree[right_h].name} = #{tree[right_h].value} (parent = #{tree[tree[right_h].parent].name})"

  # Direct O(1) mutation
  tree[left_h].value += 15
  assert tree[left_h].value == 55

  # Single-element O(1) removal: bumps generation and automatically invalidates the old Handle!
  removed = tree.remove!(left_h)
  assert removed
  assert !tree.contains?(left_h)
  assert tree.contains?(root_h)
  assert tree.contains?(right_h)

  # Reuse the physical slot with a new node -> new generation, `left_h` remains invalid!
  new_h = tree.insert!(TreeNode.new(name: "NewBranch", value: 99, has_parent: true, parent: root_h))
  puts "Reused slot: idx=#{new_h.idx} gen=#{new_h.gen} (old left_h gen=#{left_h.gen}, alive?=#{tree.contains?(left_h)})"

  assert !tree.contains?(left_h)
  assert tree.contains?(new_h)
  assert tree[new_h].value == 99
  assert tree.size == 3

  0
end
