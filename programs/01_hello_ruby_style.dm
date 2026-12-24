# Program 01: Ruby-Style Ergonomics — Strings, StrView, Interpolation, Blocks, and Defer
module HelloRuby
import std.prelude
import std.text.string
import std.text.fmt

def greet(name: StrView, role: StrView) -> String
  clean_name = name.trim
  "Hello #{clean_name} (#{role.upcase})! First word: '#{string.first_word(clean_name)}'"
end

def main -> Int64
  defer {
    puts "[defer] Deterministic cleanup executed on main exit (0 GC)"
  }

  puts "=== DEMANTOID — RUBY MEETS RUST + NATIVE FORMAL VERIFIER ==="

  # `.rodata` literals + 23B SSO with free '\0' terminator
  user = "  Andres Dev  "
  msg = greet(user, "architect")
  puts msg

  # Ruby-style methods on StrView / String
  assert !user.blank?
  assert user.trim.starts_with?("Andres")
  assert user.trim.ends_with?("Dev")
  assert user.contains?("Dev")
  puts "Safe UTF-8 slice (6 chars): '#{user.trim.take_chars(6)}'"
  puts "Left pad: '#{fmt.pad_left("42", 6, "0")}'"

  # Inlined Ruby blocks (0 heap allocations for closures, unrestricted local mutation)
  sum_evens = 0
  10.times do |i|
    next unless prelude.even?(i)
    sum_evens += i
  end
  puts "  Sum of evens 0..9: #{sum_evens}"
  assert sum_evens == 20

  0
end
