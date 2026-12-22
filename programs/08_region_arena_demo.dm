# Programa 08: Regiones Léxicas (`region do |arena|`) — Alocación por Fase sin GC
module RegionArenaDemo
import std.text.string
import std.text.fmt
import std.core.mem

def main -> Int64
  puts "=== REGIONES LEXICAS (ARENA DETERMINISTA SIN GC) ==="

  total_processed = 0

  # Simulamos 3 requests HTTP: cada iteración abre su propia arena léxica
  # y libera el 100% de sus objetos temporales de golpe al cerrar `region`!
  3.times do |req_id|
    region do |arena|
      temp_path = arena.alloc_string("/api/v1/orders/#{req_id + 100}")
      temp_hdr  = arena.alloc_string("Authorization: Bearer token_secret_#{req_id}")
      temp_body = arena.alloc_string("payload_temporal_en_arena_sin_heap_individual")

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
  puts "  Requests procesados: #{total_processed}"
  assert total_processed == 3
  0
end
