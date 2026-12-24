# Example 02: Verified Financial Engine — Native Formal Contracts + MVS
# Demonstrates:
# - Refinement types (`type PositiveU64`, `type BasisPoints`)
# - `verified total def` with `requires` / `ensures` / `old(...)` without extra `do` syntax
# - MVS synergy: `mut from, mut to` are disjoint at compile time (no `requires from != to`)
# - `spec def` (mathematical code erased at runtime) + `proof { ... }` for inductive lemmas
# - Safe "Parse, Don't Validate" boundary from external input without abusing `trusted`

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

# Classic x86-64/ARM trap prevented: `Int64::MIN / -1` triggers a hardware trap (#DE / SIGFPE).
# The native verifier requires explicitly ruling out that case to accept `total`.
verified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  res.to_int == a.to_int.trunc_div(b.to_int)

  a / b
end

# Atomic transfer between two accounts.
# Thanks to MVS, the compiler FORBIDS calling `transfer!(mut a, mut a, 10)`.
# That lets the native verifier prove money conservation in < 5 ms without `requires from != to`!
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

# Fee calculation without intermediate overflow (in `UInt128`) and proven <= amount.
# Here `amount * bps / 10_000` uses nonlinear arithmetic, solved by Demantoid's native
# formal verifier (`demantoid-verify` in pure Rust, with zero external dependencies).
verified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64
  ensures fee <= amount
  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000

  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128
  wide.to_u64_exact # Safe without truncation: `bps <= 10_000` guarantees `wide <= amount <= UInt64::MAX`
end

# --- GLOBAL conservation across a full Ledger ---

struct Ledger
  accounts: Array[Account]
end

impl Ledger
  # Mathematical model erased at compile time (0 runtime cost)
  spec def total_supply -> Int
    @accounts.view.map(|a| a.balance.to_int).sum
  end

  # Here indices `i` and `j` CAN coincide, so the contract requires `i != j`.
  # The `proof { ... }` block invokes an inductive lemma (natively verified) without cluttering the code.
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
      # Erased at compile time; discharges the inductive obligation on `Seq.sum`
      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)
    }

    Ok(Unit)
  end
end

# "Parse, Don't Validate" boundary: converts untrusted input (network/CLI) into refined types
# WITHOUT `trusted` or `assume`. The runtime `if` builds the static proof.
verified def parse_positive_amount(raw_text: StrView) -> Result[PositiveU64, StrView]
  val = try raw_text.trim.parse_u64.map_err(|_| "not a valid integer")
  if val > 0
    Ok(PositiveU64.from(val)) # The verifier sees the `val > 0` guard and promotes the type
  else
    Err("amount must be greater than zero")
  end
end
