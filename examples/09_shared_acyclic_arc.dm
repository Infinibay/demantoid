# Example 09: Immutable Acyclic Multi-Owner Sharing with `Shared[T]` (Layer 4 ARC)
# Demonstrates:
# - `Shared.new(val)` atomic reference counting (O(1) `.clone`, zero deep copy)
# - Zero-copy read-only field & method auto-deref (`cfg.host`, `cfg.port`, `cfg.endpoint`)
# - Strict immutability (`M0002` blocks any write through `Shared[T]` -> cycles impossible)
# - Multi-threaded sharing across `task_scope` workers with deterministic single `Drop`

module SharedAcyclicArc

struct ServerConfig
  host: String
  port: Int64
  max_conns: Int64
end

impl ServerConfig
  pub def endpoint -> String = "#{@host}:#{@port}"
end

struct SharedAudit
  name: String
end

impl Drop for SharedAudit
  def drop!
    puts "  [drop!] SharedAudit(#{@name}) freed once when last handle dropped"
  end
end

def read_budget(cfg: Shared[ServerConfig]) -> Int64
  # Direct zero-copy auto-deref on `Shared[ServerConfig]` (no struct clone!)
  cfg.port + cfg.max_conns
end

def main -> Int64
  puts "=== IMMUTABLE ACYCLIC SHARING WITH Shared[T] (O(1) ARC) ==="

  # 1. Create a read-only shared config snapshot on the heap (atomic strong_count = 1)
  cfg = Shared.new(ServerConfig.new(
    host: "api.demantoid.dev".to_string,
    port: 8443,
    max_conns: 512
  ))
  assert cfg.strong_count == 1
  assert cfg.port == 8443 && cfg.host == "api.demantoid.dev"
  assert cfg.endpoint == "api.demantoid.dev:8443"

  # 2. O(1) atomic clone: both handles point to the exact same allocation (0 deep copy)
  cfg2 = cfg.clone
  assert cfg.ptr_eq?(cfg2)
  assert cfg.strong_count == 2

  # 3. Share cleanly across parallel `task_scope` workers (0 data races, 0 deep copy)
  total = task_scope do |scope|
    w1 = scope.spawn { read_budget(cfg) }
    w2 = scope.spawn { cfg.port + cfg.host.size }
    w3 = scope.spawn { read_budget(cfg2) }
    w1.join + w2.join + w3.join
  end
  assert total == 8955 + 8460 + 8955
  puts "endpoint=#{cfg.endpoint}, strong_count=#{cfg.strong_count}, parallel_total=#{total}"

  # 4. Deterministic single `Drop`: runs exactly once when the LAST Shared handle drops
  if true
    a1 = Shared.new(SharedAudit.new(name: "route-table-v1".to_string))
    a2 = a1.clone
    assert a1.strong_count == 2 && a2.ptr_eq?(a1)
    puts "active handles before block exit: #{a1.strong_count}"
  end

  0
end
