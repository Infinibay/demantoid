# Program 08: Lexical Regions (`region do |arena|`) — Phase-Based Allocation without GC
module RegionArenaDemo
import std.text.string
import std.text.fmt
import std.core.mem

def main -> Int64
  puts "=== LEXICAL REGIONS (DETERMINISTIC ARENA WITHOUT GC) ==="

  total_processed = 0

  # Simulate 3 HTTP requests: each iteration opens its own lexical arena
  # and frees 100% of its temporary objects at once when `region` exits!
  3.times do |req_id|
    region do |arena|
      temp_path = arena.alloc_string("/api/v1/orders/#{req_id + 100}")
      temp_hdr  = arena.alloc_string("Authorization: Bearer token_secret_#{req_id}")
      temp_body = arena.alloc_string("temporary_payload_in_arena_without_individual_heap")

      used = arena.used
      aligned = mem.align16_up(used)
      puts "Request ##{req_id + 1}: #{temp_path} | #{string.before_char(temp_hdr, ':')} | len=#{temp_body.size}"
      puts "  [region:http_request] used=#{fmt.bytes_human(used)} aligned16=#{fmt.bytes_human(aligned)}"

      assert used > 0_u64
      assert aligned >= used
      total_processed += 1
    end
  end

  puts "----------------------------------------------------"
  puts "  Processed requests: #{total_processed}"
  assert total_processed == 3
  0
end
