# Programa 01: Ergonomía estilo Ruby — Strings, Str, Interpolación, Bloques y Defer
module HelloRuby
import std.prelude
import std.string
import std.io

def greet(name: Str, role: Str) -> String
  clean_name = name.trim
  "Hola #{clean_name} (#{role.upcase})! Primera palabra: '#{first_word(clean_name)}'"
end

def main -> Int64
  defer {
    puts "[defer] Limpieza determinista ejecutada al salir de main (0 GC)"
  }

  puts section_banner("DEMANTOID — RUBY MEETS RUST + LEAN 4")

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
  puts "Pad izquierdo: '#{pad_left_str("42", 6, "0")}'"

  # Bloques Ruby inlined (0 alocaciones en heap, mutación libre de locales)
  sum_evens = 0
  10.times do |i|
    next unless even?(i)
    sum_evens += i
  end
  print_kv("Suma de pares 0..9", "#{sum_evens}")
  assert sum_evens == 20

  0
end
