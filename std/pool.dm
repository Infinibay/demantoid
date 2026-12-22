# Demantoid Standard Library — Pool & Generational Handles (Safe Graphs & Trees)

module StdPool

# Ejemplo de patrón estándar sobre Pool[T] + Handle[T]:
# - `Pool[T].new` crea un pool generacional contiguo en memoria.
# - `pool.insert!(val)` devuelve un `Handle[T]` de 8 bytes (idx: u32, gen: u32, Copy).
# - `pool.contains?(h)` valida en O(1) si el handle sigue vivo.
# - `pool.remove!(h)` borra en O(1) e incrementa la generación (invalida handles viejos).
# - `pool[h]` accede directamente al elemento en O(1) sin <'a> ni ciclos de RC.

pub struct GraphNode
  label: String
  weight: Int64
  parent_idx: Int64
  has_parent: Bool
end

impl GraphNode
  pub def root(label: String, weight: Int64) -> GraphNode
    GraphNode.new(label: take label, weight: weight, parent_idx: -1, has_parent: false)
  end

  pub def child(label: String, weight: Int64, parent_idx: Int64) -> GraphNode
    GraphNode.new(label: take label, weight: weight, parent_idx: parent_idx, has_parent: true)
  end
end

# Verified generational-pool slot & growth kernels (Lean 4)
pub verified total def pool_slot_valid?(idx: UInt64, cap: UInt64) -> res: Bool
  ensures res == (idx < cap)

  idx < cap
end

pub verified total def pool_next_gen(gen: UInt64) -> res: UInt64
  requires gen <= 4294967295
  ensures  res >= 1 && res <= 4294967295

  if gen >= 4294967295
    1
  else
    gen + 1
  end
end

pub verified total def pool_next_cap(cap: UInt64) -> res: UInt64
  requires cap <= 1073741824
  ensures  res >= 16 && res > cap

  if cap < 16
    16
  else
    cap * 2
  end
end

# Lightweight snapshot of generational pool utilization & churn
pub struct PoolStats
  active: Size
  capacity: Size
  free_slots: Size
  total_inserts: UInt64
  total_removes: UInt64
end

impl PoolStats
  pub def from_counts(active: Size, capacity: Size, total_inserts: UInt64, total_removes: UInt64) -> PoolStats
    free = if capacity >= active then capacity - active else 0_u64 end
    PoolStats.new(
      active: active,
      capacity: capacity,
      free_slots: free,
      total_inserts: total_inserts,
      total_removes: total_removes
    )
  end

  pub def utilization_pct -> Int64
    return 0 if @capacity == 0_u64
    ((@active * 100_u64) / @capacity).to_i64
  end

  pub def free_pct -> Int64
    return 0 if @capacity == 0_u64
    ((@free_slots * 100_u64) / @capacity).to_i64
  end
end
