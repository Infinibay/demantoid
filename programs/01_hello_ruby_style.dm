# Programa 01: Ergonomía estilo Ruby — Strings, Str, Interpolación, Bloques y Defer
module HelloRuby
import std.prelude
import std.text.string
import std.text.fmt

def greet(name: Str, role: Str) -> String
  clean_name = name.trim
  "Hola #{clean_name} (#{role.upcase})! Primera palabra: '#{string.first_word(clean_name)}'"
end

def main -> Int64
  defer {
    puts "[defer] Limpieza determinista ejecutada al salir de main (0 GC)"
  }

  puts "=== DEMANTOID — RUBY MEETS RUST + NATIVE FORMAL VERIFIER ==="

  # Literales `.rodata` + SSO 23B con terminador '\0' gratis
  user = "  Andres Dev  "
  msg = greet(user, "arquitecto")
  puts msg

  # Métodos estilo Ruby sobre Str / String
  assert !user.blank?
  assert user.trim.starts_with?("Andres")
  assert user.trim.ends_with?("Dev")
  assert user.contains?("Dev")
  puts "Recorte UTF-8 seguro (6 chars): '#{user.trim.take_chars(6)}'"
  puts "Pad izquierdo: '#{fmt.pad_left("42", 6, "0")}'"

  # Bloques Ruby inlined (0 alocaciones en heap, mutación libre de locales)
  sum_evens = 0
  10.times do |i|
    next unless prelude.even?(i)
    sum_evens += i
  end
  puts "  Suma de pares 0..9: #{sum_evens}"
  assert sum_evens == 20

  0
end
