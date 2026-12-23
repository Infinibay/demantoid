# Demantoid Standard Library — Core Traits, Primitive Impls & Verified Predicates

module StdPrelude

# ============================================================
# Core Behavioral Traits (Composition without Inheritance)
# ============================================================

pub trait Equatable
  def equals?(other: Self) -> Bool
end

pub trait Comparable
  def compare(other: Self) -> Int64
end

pub trait Hashable
  def hash64 -> UInt64
end

pub trait Printable
  def to_s -> String
end

pub trait Default
  def default -> Self
end

pub trait Clone
  def clone -> Self
end

pub trait Error
  def message -> Str
  def code -> Int64
end

# ============================================================
# Trait Implementations for Primitive & Builtin Types
# ============================================================

# --- Int64 ---
impl Equatable for Int64
  pub def equals?(other: Self) -> Bool
    self == other
  end
end

impl Comparable for Int64
  pub def compare(other: Self) -> Int64
    if self < other
      -1
    elsif self > other
      1
    else
      0
    end
  end
end

impl Hashable for Int64
  pub def hash64 -> UInt64
    x = self.to_u64
    z = (x ^ (x >> 30_u64)) * 0xbf58476d1ce4e5b9_u64
    z = (z ^ (z >> 27_u64)) * 0x94d049bb133111eb_u64
    z ^ (z >> 31_u64)
  end
end

impl Printable for Int64
  pub def to_s -> String
    "#{self}"
  end
end

impl Default for Int64
  pub def default -> Self
    0
  end
end

impl Clone for Int64
  pub def clone -> Self
    self
  end
end

# --- Int32 ---
impl Equatable for Int32
  pub def equals?(other: Self) -> Bool
    self == other
  end
end

impl Comparable for Int32
  pub def compare(other: Self) -> Int64
    if self < other
      -1
    elsif self > other
      1
    else
      0
    end
  end
end

impl Hashable for Int32
  pub def hash64 -> UInt64
    self.to_i64.hash64
  end
end

impl Printable for Int32
  pub def to_s -> String
    "#{self}"
  end
end

impl Default for Int32
  pub def default -> Self
    0_i32
  end
end

impl Clone for Int32
  pub def clone -> Self
    self
  end
end

# --- UInt64 ---
impl Equatable for UInt64
  pub def equals?(other: Self) -> Bool
    self == other
  end
end

impl Comparable for UInt64
  pub def compare(other: Self) -> Int64
    if self < other
      -1
    elsif self > other
      1
    else
      0
    end
  end
end

impl Hashable for UInt64
  pub def hash64 -> UInt64
    z = (self ^ (self >> 30_u64)) * 0xbf58476d1ce4e5b9_u64
    z = (z ^ (z >> 27_u64)) * 0x94d049bb133111eb_u64
    z ^ (z >> 31_u64)
  end
end

impl Printable for UInt64
  pub def to_s -> String
    "#{self}"
  end
end

impl Default for UInt64
  pub def default -> Self
    0_u64
  end
end

impl Clone for UInt64
  pub def clone -> Self
    self
  end
end

# --- UInt32 ---
impl Equatable for UInt32
  pub def equals?(other: Self) -> Bool
    self == other
  end
end

impl Comparable for UInt32
  pub def compare(other: Self) -> Int64
    if self < other
      -1
    elsif self > other
      1
    else
      0
    end
  end
end

impl Hashable for UInt32
  pub def hash64 -> UInt64
    self.to_u64.hash64
  end
end

impl Printable for UInt32
  pub def to_s -> String
    "#{self}"
  end
end

impl Default for UInt32
  pub def default -> Self
    0_u32
  end
end

impl Clone for UInt32
  pub def clone -> Self
    self
  end
end

# --- UInt8 ---
impl Equatable for UInt8
  pub def equals?(other: Self) -> Bool
    self == other
  end
end

impl Comparable for UInt8
  pub def compare(other: Self) -> Int64
    if self < other
      -1
    elsif self > other
      1
    else
      0
    end
  end
end

impl Hashable for UInt8
  pub def hash64 -> UInt64
    self.to_u64.hash64
  end
end

impl Printable for UInt8
  pub def to_s -> String
    "#{self}"
  end
end

impl Default for UInt8
  pub def default -> Self
    0_u8
  end
end

impl Clone for UInt8
  pub def clone -> Self
    self
  end
end

# --- Float64 ---
impl Equatable for Float64
  pub def equals?(other: Self) -> Bool
    self == other
  end
end

impl Comparable for Float64
  pub def compare(other: Self) -> Int64
    a_nan = self.nan?
    b_nan = other.nan?
    if a_nan && b_nan
      0
    elsif a_nan
      1
    elsif b_nan
      -1
    elsif self < other
      -1
    elsif self > other
      1
    else
      0
    end
  end
end

impl Printable for Float64
  pub def to_s -> String
    Math.fmt_f64(self, 6_i32)
  end
end

impl Default for Float64
  pub def default -> Self
    0.0
  end
end

impl Clone for Float64
  pub def clone -> Self
    self
  end
end

# --- Bool ---
impl Equatable for Bool
  pub def equals?(other: Self) -> Bool
    self == other
  end
end

impl Comparable for Bool
  pub def compare(other: Self) -> Int64
    if self == other
      0
    elsif self
      1
    else
      -1
    end
  end
end

impl Hashable for Bool
  pub def hash64 -> UInt64
    if self then 0x9e3779b97f4a7c15_u64 else 0x517cc1b727220a95_u64 end
  end
end

impl Printable for Bool
  pub def to_s -> String
    if self then "true".to_string else "false".to_string end
  end
end

impl Default for Bool
  pub def default -> Self
    false
  end
end

impl Clone for Bool
  pub def clone -> Self
    self
  end
end

# --- String ---
impl Equatable for String
  pub def equals?(other: Self) -> Bool
    self == other
  end
end

impl Comparable for String
  pub def compare(other: Self) -> Int64
    na = self.size.to_int
    nb = other.size.to_int
    lim = if na < nb then na else nb end
    i = 0
    while i < lim
      ba = self.byte_at(i)
      bb = other.byte_at(i)
      return -1 if ba < bb
      return 1 if ba > bb
      i += 1
    end
    if na < nb then -1 elsif na > nb then 1 else 0 end
  end
end

impl Hashable for String
  pub def hash64 -> UInt64
    h = 0xcbf29ce484222325_u64
    n = self.size.to_int
    i = 0
    while i < n
      h = (h ^ self.byte_at(i).to_u64) * 0x100000001b3_u64
      i += 1
    end
    h
  end
end

impl Printable for String
  pub def to_s -> String
    self.to_string
  end
end

impl Default for String
  pub def default -> Self
    "".to_string
  end
end

impl Clone for String
  pub def clone -> Self
    self.to_string
  end
end

# --- Str ---
impl Equatable for Str
  pub def equals?(other: Self) -> Bool
    self == other
  end
end

impl Comparable for Str
  pub def compare(other: Self) -> Int64
    na = self.size.to_int
    nb = other.size.to_int
    lim = if na < nb then na else nb end
    i = 0
    while i < lim
      ba = self.byte_at(i)
      bb = other.byte_at(i)
      return -1 if ba < bb
      return 1 if ba > bb
      i += 1
    end
    if na < nb then -1 elsif na > nb then 1 else 0 end
  end
end

impl Hashable for Str
  pub def hash64 -> UInt64
    h = 0xcbf29ce484222325_u64
    n = self.size.to_int
    i = 0
    while i < n
      h = (h ^ self.byte_at(i).to_u64) * 0x100000001b3_u64
      i += 1
    end
    h
  end
end

impl Printable for Str
  pub def to_s -> String
    self.to_string
  end
end

# --- Bytes ---
impl Equatable for Bytes
  pub def equals?(other: Self) -> Bool
    na = self.size.to_int
    return false if na != other.size.to_int
    i = 0
    while i < na
      return false if self.byte_at(i) != other.byte_at(i)
      i += 1
    end
    true
  end
end

impl Hashable for Bytes
  pub def hash64 -> UInt64
    h = 0xcbf29ce484222325_u64
    n = self.size.to_int
    i = 0
    while i < n
      h = (h ^ self.byte_at(i).to_u64) * 0x100000001b3_u64
      i += 1
    end
    h
  end
end

# ============================================================
# Core Numeric Predicates & Polymorphic Helpers
# ============================================================

pub def even?(n: Int64) -> Bool
  (n % 2) == 0
end

pub def odd?(n: Int64) -> Bool
  (n % 2) != 0
end

pub def positive?(n: Int64) -> Bool
  n > 0
end

pub def negative?(n: Int64) -> Bool
  n < 0
end

pub def zero?(n: Int64) -> Bool
  n == 0
end

pub def nonzero?(n: Int64) -> Bool
  n != 0
end

pub def between?(x: Int64, lo: Int64, hi: Int64) -> Bool
  x >= lo && x <= hi
end

pub def in_range?(x: Int64, lo: Int64, hi: Int64) -> Bool
  x >= lo && x < hi
end

# Verified safe divisibility check (proves division-by-zero & INT64_MIN/-1 safety by native verifier)
pub verified total def divisible_by?(n: Int64, d: Int64) -> res: Bool
  requires d != 0
  requires !(n == Int64::MIN && d == -1)
  ensures  res == ((n % d) == 0)

  (n % d) == 0
end

pub def print_printable(item: Printable)
  puts item.to_s
end
