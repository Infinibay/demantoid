# Demantoid Standard Library — Prelude (Core Traits & Verified Ruby-like Predicates)

module StdPrelude

# Core behavioral traits ("se comporta como", composición sin herencia)
pub trait Printable
  def to_s -> String
end

pub trait Describable
  def describe -> String
end

pub trait Resettable
  def reset!
end

pub trait Equatable
  def equals?(other: Self) -> Bool
end

pub trait Comparable
  def compare(other: Self) -> Int64
end

pub trait Hashable
  def hash64 -> UInt64
end

pub trait Default
  def default -> Self
end

# Predicados numéricos verificados en Lean 4 (estilo Ruby, 0 heap allocs)
pub verified total def even?(n: Int64) -> res: Bool
  ensures res == ((n % 2) == 0)

  (n % 2) == 0
end

pub verified total def odd?(n: Int64) -> res: Bool
  ensures res == ((n % 2) != 0)

  (n % 2) != 0
end

pub verified total def positive?(n: Int64) -> res: Bool
  ensures res == (n > 0)

  n > 0
end

pub verified total def negative?(n: Int64) -> res: Bool
  ensures res == (n < 0)

  n < 0
end

pub verified total def zero?(n: Int64) -> res: Bool
  ensures res == (n == 0)

  n == 0
end

pub verified total def nonzero?(n: Int64) -> res: Bool
  ensures res == (n != 0)

  n != 0
end

pub verified total def between?(x: Int64, lo: Int64, hi: Int64) -> res: Bool
  requires lo <= hi
  ensures  res == (x >= lo && x <= hi)

  x >= lo && x <= hi
end

pub verified total def in_range?(x: Int64, lo: Int64, hi: Int64) -> res: Bool
  requires lo <= hi
  ensures  res == (x >= lo && x < hi)

  x >= lo && x < hi
end

pub verified total def divisible_by?(n: Int64, d: Int64) -> res: Bool
  requires d != 0
  requires !(n == Int64::MIN && d == -1)
  ensures  res == ((n % d) == 0)

  (n % d) == 0
end

pub def print_printable(item: Printable)
  puts item.to_s
end
