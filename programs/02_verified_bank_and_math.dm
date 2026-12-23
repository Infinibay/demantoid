# Programa 02: Verificación Matemática Real (Verificador Nativo) + Ejecución Nativa (LLVM)
# Probá:
#   dm verify programs/02_verified_bank_and_math.dm
#   dm run --verified programs/02_verified_bank_and_math.dm
module VerifiedBankAndMath
import std.math

type PositiveU64 = UInt64 where self > 0

struct Account
  id: UInt64
  balance: UInt64
end

# El verificador formal nativo prueba matemáticamente que la suma total de dinero SE CONSERVA
# y gracias a MVS no existe aliasing mutable entre `from` y `to`!
verified total def transfer!(mut from: Account, mut to: Account, amount: PositiveU64)
  requires from.balance >= amount
  requires to.balance + amount <= UInt64::MAX
  ensures  from.balance + to.balance == old(from.balance) + old(to.balance)
  ensures  from.balance == old(from.balance) - amount
  ensures  to.balance   == old(to.balance) + amount

  from.balance -= amount
  to.balance   += amount
end

verified total def apply_discount(price: Int64, discount: Int64) -> res: Int64
  requires price >= 0 && discount >= 0
  ensures  res >= 0 && res <= price

  if discount >= price then 0 else price - discount end
end

def main -> Int64
  puts "=== VERIFICACION FORMAL NATIVA + EJECUCION NATIVA ==="

  alice = Account.new(id: 1, balance: 1_000)
  bob   = Account.new(id: 2, balance: 250)

  puts "Antes:   Alice=$#{alice.balance}, Bob=$#{bob.balance} (Total=$#{alice.balance + bob.balance})"
  transfer!(mut alice, mut bob, 350)
  puts "Despues: Alice=$#{alice.balance}, Bob=$#{bob.balance} (Total=$#{alice.balance + bob.balance})"

  assert alice.balance == 650
  assert bob.balance == 600

  # Funciones verificadas de std.math
  puts "safe_div(100, 7)       = #{math.safe_div(100, 7)}"
  puts "clamp_i64(150, 0, 100) = #{math.clamp_i64(150, 0, 100)}"
  puts "abs_i64(-42)           = #{math.abs_i64(-42)}"
  puts "apply_discount(80, 25) = #{apply_discount(80, 25)}"
  puts "gcd(48, 18) = #{math.gcd(48, 18)}, lcm(12, 18) = #{math.lcm(12, 18)}, isqrt(144) = #{math.isqrt(144)}"

  assert math.safe_div(100, 7) == 14
  assert math.clamp_i64(150, 0, 100) == 100
  assert math.abs_i64(-42) == 42
  assert apply_discount(80, 25) == 55
  assert math.gcd(48, 18) == 6
  assert math.lcm(12, 18) == 36
  assert math.isqrt(144) == 12

  0
end
