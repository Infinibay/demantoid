# Programa 05: Grafos y Árboles Seguros con `Pool[T]` + `Handle[T]` (0 <'a>, 0 ciclos)
module GraphPoolHandles
import std.string
import std.io

struct TreeNode
  name: String
  value: Int64
  has_parent: Bool
  parent: Handle[TreeNode]
end

def main -> Int64
  puts section_banner("GRAFOS Y ARBOLES CON POOL + HANDLE GENERACIONAL")

  tree = Pool[TreeNode].new

  # Insertar raíz y dos hijos referenciando al padre mediante Handle (8 bytes, Copy, 0 <'a>)
  dummy = Handle[TreeNode].new
  root_h = tree.insert!(TreeNode.new(name: "Root", value: 100, has_parent: false, parent: dummy))
  left_h = tree.insert!(TreeNode.new(name: "Left", value: 40, has_parent: true, parent: root_h))
  right_h = tree.insert!(TreeNode.new(name: "Right", value: 60, has_parent: true, parent: root_h))

  puts "Nodos activos: #{tree.size}"
  puts "Root:  #{tree[root_h].name} = #{tree[root_h].value}"
  puts "Left:  #{tree[left_h].name} = #{tree[left_h].value} (padre = #{tree[tree[left_h].parent].name})"
  puts "Right: #{tree[right_h].name} = #{tree[right_h].value} (padre = #{tree[tree[right_h].parent].name})"

  # Mutación directa en O(1)
  tree[left_h].value += 15
  assert tree[left_h].value == 55

  # Borrado individual O(1): incrementa generación e invalida el Handle viejo automáticamente!
  removed = tree.remove!(left_h)
  assert removed
  assert !tree.contains?(left_h)
  assert tree.contains?(root_h)
  assert tree.contains?(right_h)

  # Reutilizar el slot físico con un nuevo nodo -> nueva generación, `left_h` sigue inválido!
  new_h = tree.insert!(TreeNode.new(name: "NewBranch", value: 99, has_parent: true, parent: root_h))
  puts "Slot reutilizado: idx=#{new_h.idx} gen=#{new_h.gen} (left_h viejo gen=#{left_h.gen}, vivo?=#{tree.contains?(left_h)})"

  assert !tree.contains?(left_h)
  assert tree.contains?(new_h)
  assert tree[new_h].value == 99
  assert tree.size == 3

  0
end
