# Program 04: Ruby-Style Collections (`Array`, `map`, `select`, `count`, `sum`) + `mut String`
module CollectionsAndStats
import std.prelude
import std.col.array
import std.math

def main -> Int64
  puts "=== RUBY COLLECTIONS + FUSED MUT STRING ==="

  scores = [45, 82, 91, 67, 100, 58, 76, 88]
  puts "Scores:    [#{array.join(scores, ", ")}]"

  # Inlined Ruby blocks (0 heap for closures; compiles to direct LLVM loops)
  passing = scores.select { |s| s >= 70 }
  curved  = passing.map { |s| s + 5 }
  high_n  = scores.count { |s| s >= 80 }

  min_v = array.min(scores) or return 1
  max_v = array.max(scores) or return 1
  avg_v = scores.sum.to_f64 / scores.size.to_f64

  puts "Passing:   [#{array.join(passing, ", ")}]"
  puts "Curved:    [#{array.join(curved, ", ")}]"
  puts "  Min:      #{min_v}"
  puts "  Max:      #{max_v}"
  puts "  Sum:      #{scores.sum}"
  puts "  Average:  #{math.fmt_f64(avg_v, 3)}"
  puts "  >= 80:    #{high_n}"
  puts "  Has 100?: #{scores.any? { |s| s == 100 }}"
  puts "  All > 0?: #{scores.all? { |s| s > 0 }}"

  assert min_v == 45
  assert max_v == 100
  assert scores.sum == 607
  assert high_n == 4
  assert passing.size == 5

  # mut String with fused interpolation in a hot loop (0 temporary Strings)
  mut html = String.with_capacity(256)
  html << "<ul>"
  passing.each_with_index do |s, idx|
    html << "<li>##{idx + 1}: #{s} pts</li>"
  end
  html << "</ul>"
  puts "Generated HTML: #{html}"

  0
end
