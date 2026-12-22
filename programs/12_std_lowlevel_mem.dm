# Program 12: Memory, Bytes, Scoped Regions & Generational Pool Stdlib Suite
# Tests std.bytes, std.region, std.pool.

module StdLowLevelMem

import std.bytes
import std.region
import std.pool

def test_bytes
  a = "Demantoid".bytes
  b = "Demantoid".bytes
  c = "Demantoie".bytes

  assert bytes_in_bounds?(a.size, 0_u64)
  assert bytes_in_bounds?(a.size, 8_u64)
  assert !bytes_in_bounds?(a.size, 9_u64)
  assert bytes_slice_len(9_u64, 2_u64, 7_u64) == 5_u64
  assert bytes_slice_len(9_u64, 5_u64, 99_u64) == 4_u64
  assert bytes_slice_len(9_u64, 12_u64, 20_u64) == 0_u64

  assert bytes_eq?(a, b)
  assert !bytes_eq?(a, c)
  assert bytes_starts_with?(a, "Dem".bytes)
  assert !bytes_starts_with?(a, "dem".bytes)
  assert bytes_ends_with?(a, "toid".bytes)
  assert !bytes_ends_with?(a, "xyz".bytes)

  assert bytes_index_of(a, 109_u8) == 2   # 'm'
  assert bytes_index_of(a, 122_u8) == -1  # 'z'
  assert bytes_count("banana".bytes, 97_u8) == 3  # 'a'

  assert bytes_compare(a, b) == 0
  assert bytes_compare(a, c) == -1
  assert bytes_compare(c, a) == 1
  assert bytes_compare("ab".bytes, "abc".bytes) == -1

  dump = bytes_hexdump("Hi!\x00".bytes, 4)
  puts "Hexdump:\n#{dump}"
  assert dump == "0000: 48 69 21 00  |Hi!.|"
end

def test_region
  assert region_align_down(100_u64, 16_u64) == 96_u64
  assert region_align_up(100_u64, 16_u64) == 112_u64
  assert region_align_up(64_u64, 16_u64) == 64_u64
  assert region_pad_bytes(100_u64, 16_u64) == 12_u64
  assert region_pad_bytes(64_u64, 16_u64) == 0_u64
  assert region_align8_up(13_u64) == 16_u64
  assert region_align_page_up(5000_u64) == 8192_u64
  assert region_kb(4_u64) == 4096_u64
  assert region_mb(2_u64) == 2097152_u64

  assert region_format_bytes(512_u64) == "512 B"
  assert region_format_bytes(1536_u64) == "1.5 KB"
  assert region_format_bytes(2621440_u64) == "2.5 MB"

  region do |arena|
    s1 = arena.alloc_string("arena_packet_header")
    s2 = arena.alloc_string("arena_payload_bytes")
    used = arena.used
    aligned = region_align8_up(used)
    puts "  #{region_report("mem_suite", used)} -> aligned8=#{region_format_bytes(aligned)}"
    assert s1.size > 0
    assert s2.size > 0
    assert aligned >= used
  end
end

def test_pool
  assert pool_slot_valid?(0_u64, 16_u64)
  assert !pool_slot_valid?(16_u64, 16_u64)
  assert pool_next_gen(1_u64) == 2_u64
  assert pool_next_gen(4294967295_u64) == 1_u64
  assert pool_next_cap(0_u64) == 16_u64
  assert pool_next_cap(16_u64) == 32_u64

  pool = Pool[GraphNode].new
  h_root = pool.insert!(GraphNode.root("root", 10))
  h_a = pool.insert!(GraphNode.child("node_a", 20, 0))
  h_b = pool.insert!(GraphNode.child("node_b", 30, 0))
  assert pool.size == 3
  assert pool[h_root].label == "root"
  assert pool[h_a].weight == 20

  assert pool.remove!(h_a)
  assert !pool.contains?(h_a)
  assert pool.contains?(h_root)
  assert pool.contains?(h_b)

  stats = PoolStats.from_counts(pool.size, 8_u64, 3_u64, 1_u64)
  assert stats.active == 2_u64
  assert stats.free_slots == 6_u64
  assert stats.utilization_pct == 25
  puts "  PoolStats: active=#{stats.active}/#{stats.capacity} (#{stats.utilization_pct}%)"
end

def main -> Int64
  puts "=== Program 12: Low-Level Memory Stdlib Verification ==="
  test_bytes
  puts "  [OK] std.bytes"
  test_region
  puts "  [OK] std.region"
  test_pool
  puts "  [OK] std.pool"
  puts "ALL LOW-LEVEL MEMORY TESTS PASSED!"
  0
end
