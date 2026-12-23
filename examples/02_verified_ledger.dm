# Ejemplo 02: Motor Financiero Verificado — Contratos Formales Nativos + MVS
# Demuestra:
# - Tipos de refinamiento (`type PositiveU64`, `type BasisPoints`)
# - `verified total def` con `requires` / `ensures` / `old(...)` sin sintaxis `do` extra
# - Sinergia MVS: `mut from, mut to` son disjuntos por compilación (sin `requires from != to`)
# - `spec def` (código matemático borrado en runtime) + `proof { ... }` para lemas inductivos
# - Frontera segura "Parse, Don't Validate" desde entrada externa sin abusar de `trusted`

module VerifiedLedger

type PositiveU64 = UInt64 where self > 0
type BasisPoints = UInt64 where self <= 10_000 # 0.00% .. 100.00%
type NonZeroI64  = Int64  where self != 0

struct Account
  id: UInt64
  balance: UInt64
  frozen: Bool
end

enum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow

# Bug clásico de x86-64/ARM corregido: `Int64::MIN / -1` causa trap de hardware (#DE / SIGFPE).
# El verificador nativo exige descartar ese caso explícitamente para aceptar `total`.
verified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  res.to_int == a.to_int.trunc_div(b.to_int)

  a / b
end

# Transferencia atómica entre dos cuentas.
# Gracias a MVS, el compilador PROHÍBE llamar `transfer!(mut a, mut a, 10)`.
# Por eso el verificador nativo demuestra la conservación del dinero en < 5 ms sin `requires from != to`!
verified total def transfer!(
  mut from: Account,
  mut to: Account,
  amount: PositiveU64
) -> res: Result[Unit, TransferError]
  ensures match res
    when Ok(_)
      !old(from.frozen) && !old(to.frozen) &&
      from.balance == old(from.balance) - amount &&
      to.balance   == old(to.balance) + amount &&
      from.balance.to_int + to.balance.to_int ==
        old(from.balance).to_int + old(to.balance).to_int
    when Err(_)
      from == old(from) && to == old(to)
  end

  return Err(TransferError::AccountFrozen) if from.frozen || to.frozen
  return Err(TransferError::InsufficientFunds) if from.balance < amount

  new_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)

  from.balance -= amount
  to.balance    = new_to
  Ok(Unit)
end

# Cálculo de comisión sin overflow intermedio (en `UInt128`) y probado <= amount.
# Aquí `amount * bps / 10_000` usa aritmética no lineal, resuelta por el verificador formal nativo
# de Demantoid (`demantoid-verify` en Rust puro, sin dependencias externas).
verified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64
  ensures fee <= amount
  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000

  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128
  wide.to_u64_exact # Seguro sin truncamiento: `bps <= 10_000` garantiza `wide <= amount <= UInt64::MAX`
end

# --- Conservación GLOBAL en un Ledger completo ---

struct Ledger
  accounts: Array[Account]
end

impl Ledger
  # Modelo matemático borrado al compilar (0 costo en runtime)
  spec def total_supply -> Int
    @accounts.view.map(|a| a.balance.to_int).sum
  end

  # Aquí los índices `i` y `j` SÍ pueden coincidir, así que el contrato exige `i != j`.
  # El bloque `proof { ... }` invoca un lema inductivo (verificado nativamente) sin ensuciar el código.
  verified total def transfer_by_index!(
    i: Size,
    j: Size,
    amount: PositiveU64
  ) -> res: Result[Unit, TransferError]
    requires i < @accounts.size && j < @accounts.size
    requires i != j
    ensures  total_supply == old(total_supply)

    from_acc = @accounts[i]
    to_acc   = @accounts[j]

    return Err(TransferError::AccountFrozen) if from_acc.frozen || to_acc.frozen
    return Err(TransferError::InsufficientFunds) if from_acc.balance < amount
    new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)

    @accounts[i].balance = from_acc.balance - amount
    @accounts[j].balance = new_to

    proof {
      # Borrado en compilación; cierra la obligación inductiva sobre `Seq.sum`
      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)
    }

    Ok(Unit)
  end
end

# Frontera "Parse, Don't Validate": convierte entrada sucia (red/CLI) en tipos refinados
# SIN usar `trusted` ni `assume`. El `if` en runtime construye la prueba estática.
verified def parse_positive_amount(raw_text: Str) -> Result[PositiveU64, Str]
  val = try raw_text.trim.parse_u64.map_err(|_| "no es un entero válido")
  if val > 0
    Ok(PositiveU64.from(val)) # El verificador ve la guarda `val > 0` y promueve el tipo
  else
    Err("el monto debe ser mayor a cero")
  end
end
