# Programa 04: Colecciones estilo Ruby (`Array`, `map`, `select`, `count`, `sum`) + `StringBuf`
module CollectionsAndStats
import std.prelude
import std.col.array
import std.math

def main -> Int64
  puts "=== COLECCIONES RUBY + STRINGBUF FUSIONADO ==="

  scores = [45, 82, 91, 67, 100, 58, 76, 88]
  puts "Puntajes:   [#{array.join(scores, ", ")}]"

  # Bloques Ruby inlined (0 heap para closures, compilan a bucles LLVM directos)
  passing = scores.select { |s| s >= 70 }
  curved  = passing.map { |s| s + 5 }
  high_n  = scores.count { |s| s >= 80 }

  min_v = array.min(scores).unwrap
  max_v = array.max(scores).unwrap
  avg_v = scores.sum.to_f64 / scores.size.to_f64

  puts "Aprobados:  [#{array.join(passing, ", ")}]"
  puts "Con curva:  [#{array.join(curved, ", ")}]"
  puts "  Min:      #{min_v}"
  puts "  Max:      #{max_v}"
  puts "  Suma:     #{scores.sum}"
  puts "  Promedio: #{math.fmt_f64(avg_v, 3)}"
  puts "  >= 80:    #{high_n}"
  puts "  Hay 100?: #{scores.any? { |s| s == 100 }}"
  puts "  Todos>0?: #{scores.all? { |s| s > 0 }}"

  assert min_v == 45
  assert max_v == 100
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
