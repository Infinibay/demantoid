# Program 12: Memory, Bytes, Scoped Regions & Generational Pool Stdlib Suite
# Tests std.io.bytes, std.core.mem, and std.text.fmt.

module StdLowLevelMem

import std.io.bytes
import std.core.mem
import std.text.fmt

def test_bytes
  a = "Demantoid".bytes
  b = "Demantoid".bytes
  c = "Demantoie".bytes

  assert bytes.slice_len(9_u64, 2_u64, 7_u64) == 5_u64
  assert bytes.slice_len(9_u64, 5_u64, 99_u64) == 4_u64
  assert bytes.slice_len(9_u64, 12_u64, 20_u64) == 0_u64

  assert bytes.eq?(a, b)
  assert !bytes.eq?(a, c)
  assert bytes.starts_with?(a, "Dem".bytes)
  assert !bytes.starts_with?(a, "dem".bytes)
  assert bytes.ends_with?(a, "toid".bytes)
  assert !bytes.ends_with?(a, "xyz".bytes)

  assert bytes.index_of(a, 109_u8).unwrap_or(-1) == 2   # 'm'
  assert bytes.index_of(a, 122_u8).none?          # 'z'
  assert bytes.count("banana".bytes, 97_u8) == 3  # 'a'

  assert bytes.compare(a, b) == 0
  assert bytes.compare(a, c) == -1
  assert bytes.compare(c, a) == 1
  assert bytes.compare("ab".bytes, "abc".bytes) == -1

  dump = bytes.hexdump("Hi!\x00".bytes, 4)
  puts "Hexdump:\n#{dump}"
  assert dump == "0000: 48 69 21 00  |Hi!.|"

  # ByteBuf read/write round-trip
  bb = ByteBuf.new
  bb.push_be_u16!(0x444D_u16)
  bb.push_le_u32!(123456_u32)
  bb.push_varint!(300_u64)
  assert bb.read_be_u16!.unwrap_or(0_u16) == 0x444D_u16
  assert bb.read_le_u32!.unwrap_or(0_u32) == 123456_u32
  assert bb.read_varint!.unwrap_or(0_u64) == 300_u64
  assert bb.eof?
end

def test_region
  assert mem.align_down(100_u64, 16_u64) == 96_u64
  assert mem.align_up(100_u64, 16_u64) == 112_u64
  assert mem.align_up(64_u64, 16_u64) == 64_u64
  assert mem.pad_bytes(100_u64, 16_u64) == 12_u64
  assert mem.pad_bytes(64_u64, 16_u64) == 0_u64
  assert mem.align16_up(13_u64) == 16_u64
  assert mem.align_page_up(5000_u64) == 8192_u64
  assert mem.kb(4_u64) == 4096_u64
  assert mem.mb(2_u64) == 2097152_u64

  assert fmt.bytes_human(512_u64) == "512 B"
  assert fmt.bytes_human(1536_u64) == "1.50 KiB"
  assert fmt.bytes_human(2621440_u64) == "2.50 MiB"

  region do |arena|
    s1 = arena.alloc_string("arena_packet_header")
    s2 = arena.alloc_string("arena_payload_bytes")
    used = arena.used
    aligned = mem.align16_up(used)
    puts "  [region:mem_suite] used=#{fmt.bytes_human(used)} -> aligned16=#{fmt.bytes_human(aligned)}"
    assert s1.size > 0
    assert s2.size > 0
    assert aligned >= used
  end
end

def test_pool
  assert mem.pool_next_gen(1_u64) == 2_u64
  assert mem.pool_next_gen(4294967295_u64) == 1_u64
  assert mem.pool_next_cap(0_u64) == 16_u64
  assert mem.pool_next_cap(16_u64) == 32_u64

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
  puts "  [OK] std.io.bytes"
  test_region
  puts "  [OK] std.core.mem + region"
  test_pool
  puts "  [OK] std.core.mem + Pool[GraphNode]"
  puts "ALL LOW-LEVEL MEMORY TESTS PASSED!"
  0
end
