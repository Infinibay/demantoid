# Programa 04: Colecciones estilo Ruby (`Array`, `map`, `select`, `count`, `sum`) + `StringBuf`
module CollectionsAndStats
import std.prelude
import std.array
import std.string
import std.io

def main -> Int64
  puts section_banner("COLECCIONES RUBY + STRINGBUF FUSIONADO")

  scores = [45, 82, 91, 67, 100, 58, 76, 88]
  puts "Puntajes:   [#{join_i64(scores, ", ")}]"

  # Bloques Ruby inlined (0 heap para closures, compilan a bucles LLVM directos)
  passing = scores.select { |s| s >= 70 }
  curved  = passing.map { |s| s + 5 }
  high_n  = scores.count { |s| s >= 80 }

  puts "Aprobados:  [#{join_i64(passing, ", ")}]"
  puts "Con curva:  [#{join_i64(curved, ", ")}]"
  print_kv("Min", "#{array_min_i64(scores)}")
  print_kv("Max", "#{array_max_i64(scores)}")
  print_kv("Suma", "#{scores.sum}")
  print_kv("Promedio", "#{array_avg_f64(scores)}")
  print_kv(">= 80", "#{high_n}")
  print_kv("Hay 100?", "#{scores.any? { |s| s == 100 }}")
  print_kv("Todos > 0?", "#{scores.all? { |s| s > 0 }}")

  assert array_min_i64(scores) == 45
  assert array_max_i64(scores) == 100
  assert scores.sum == 607
  assert high_n == 4
  assert passing.size == 5

  # StringBuf con fusión de interpolación en bucle caliente (0 Strings temporales)
  html = StringBuf.with_capacity(256)
  html << "<ul>"
  passing.each_with_index do |s, idx|
    html << "<li>##{idx + 1}: #{s} pts</li>"
  end
  html << "</ul>"
  puts "HTML generado: #{html.freeze}"

  0
end
