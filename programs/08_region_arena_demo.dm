# Programa 08: Regiones Léxicas (`region do |arena|`) — Alocación por Fase sin GC
module RegionArenaDemo
import std.string
import std.region
import std.io

def main -> Int64
  puts section_banner("REGIONES LEXICAS (ARENA DETERMINISTA SIN GC)")

  total_processed = 0

  # Simulamos 3 requests HTTP: cada iteración abre su propia arena léxica
  # y libera el 100% de sus objetos temporales de golpe al cerrar `region`!
  3.times do |req_id|
    region do |arena|
      temp_path = arena.alloc_string("/api/v1/orders/#{req_id + 100}")
      temp_hdr  = arena.alloc_string("Authorization: Bearer token_secret_#{req_id}")
      temp_body = arena.alloc_string("payload_temporal_en_arena_sin_heap_individual")

      puts "Request ##{req_id + 1}: #{temp_path} | #{before_char(temp_hdr, ':')} | len=#{temp_body.size}"
      puts "  #{region_report("http_request", arena.used)}"

      assert arena.used > 0
      total_processed += 1
    end
  end

  print_divider(52)
  print_kv("Requests procesados", "#{total_processed}")
  assert total_processed == 3
  0
end
