# Demantoid Standard Library — RFC 8949 CBOR Binary Encoder & Decoder (+ Lean 4 Verified Packing)
# Supports: uint (major 0), nint (major 1), bytes (major 2), text (major 3),
# array (major 4), map (major 5), bool/null/f64 (major 7).

module StdCbor

# ---------------------------------------------------------------------------
# Lean 4 Verified Major-Type / Additional-Info Packing & Nint Kernels
# ---------------------------------------------------------------------------

pub verified total def cbor_pack_head(major: Int64, ai: Int64) -> res: Int64
  requires major >= 0 && major <= 7 && ai >= 0 && ai <= 31
  ensures  res >= 0 && res <= 255 && (res / 32) == major && (res % 32) == ai

  major * 32 + ai
end

pub verified total def cbor_head_major(b: Int64) -> res: Int64
  requires b >= 0 && b <= 255
  ensures  res >= 0 && res <= 7

  b / 32
end

pub verified total def cbor_head_ai(b: Int64) -> res: Int64
  requires b >= 0 && b <= 255
  ensures  res >= 0 && res <= 31

  b % 32
end

pub verified total def cbor_nint_encode_arg(v: Int64) -> res: Int64
  requires v < 0 && v >= -1000000000000000
  ensures  res >= 0 && (-1 - res) == v

  -1 - v
end

pub verified total def cbor_nint_decode(arg: Int64) -> res: Int64
  requires arg >= 0 && arg <= 1000000000000000
  ensures  res < 0 && (-1 - res) == arg

  -1 - arg
end

# ---------------------------------------------------------------------------
# Pure IEEE-754 Binary64 Bit Conversion Helpers (No FFI required)
# ---------------------------------------------------------------------------

pub def cbor_f64_to_u64(v: Float64) -> UInt64
  if Math.nan?(v)
    return 0x7FF8000000000000_u64
  end
  if !Math.finite?(v)
    if v < 0.0
      return 0xFFF0000000000000_u64
    else
      return 0x7FF0000000000000_u64
    end
  end
  if v == 0.0
    # Detect -0.0 via 1.0 / v < 0.0
    if (1.0 / v) < 0.0
      return 0x8000000000000000_u64
    else
      return 0_u64
    end
  end
  sign: UInt64 = if v < 0.0 then 1_u64 else 0_u64 end
  x = if v < 0.0 then -v else v end

  exp = 1023
  # Normalize x into [1.0, 2.0)
  while x >= 2.0
    if x >= 4294967296.0
      x = x / 4294967296.0
      exp += 32
    else
      x = x / 2.0
      exp += 1
    end
  end
  while x < 1.0 && exp > 0
    if x < 0.00000000023283064365386963 && exp >= 32
      x = x * 4294967296.0
      exp -= 32
    else
      x = x * 2.0
      exp -= 1
    end
  end

  if exp <= 0
    # Subnormal
    frac_f = x * 2251799813685248.0
    mant = frac_f.to_u64 & 0x000FFFFFFFFFFFFF_u64
    return (sign << 63_u64) | mant
  end

  # Remove implicit leading 1 bit, scale remaining 52 bits
  frac_f = (x - 1.0) * 4503599627370496.0
  mant = frac_f.to_u64 & 0x000FFFFFFFFFFFFF_u64
  (sign << 63_u64) | (exp.to_u64 << 52_u64) | mant
end

pub def cbor_u64_to_f64(bits: UInt64) -> Float64
  sign_bit = (bits >> 63_u64) & 1_u64
  exp_bits = ((bits >> 52_u64) & 0x7FF_u64).to_i64
  mant_bits = bits & 0x000FFFFFFFFFFFFF_u64

  if exp_bits == 2047
    if mant_bits != 0_u64
      return 0.0 / 0.0
    else
      inf = 1.0 / 0.0
      if sign_bit == 1_u64
        return -inf
      else
        return inf
      end
    end
  end

  if exp_bits == 0 && mant_bits == 0_u64
    if sign_bit == 1_u64
      return -0.0
    else
      return 0.0
    end
  end

  # Build mantissa value
  val = if exp_bits == 0
    mant_bits.to_f64 / 4503599627370496.0
  else
    1.0 + (mant_bits.to_f64 / 4503599627370496.0)
  end

  e = if exp_bits == 0 then -1022 else exp_bits - 1023 end
  while e > 0
    if e >= 32
      val = val * 4294967296.0
      e -= 32
    else
      val = val * 2.0
      e -= 1
    end
  end
  while e < 0
    if e <= -32
      val = val / 4294967296.0
      e += 32
    else
      val = val / 2.0
      e += 1
    end
  end

  if sign_bit == 1_u64 then -val else val end
end

# ---------------------------------------------------------------------------
# CBOR Encoder (RFC 8949)
# ---------------------------------------------------------------------------

pub struct CborEncoder
  buf: Array[UInt8]
end

impl CborEncoder
  pub def new -> CborEncoder
    CborEncoder.new(buf: Array[UInt8].with_capacity(64))
  end

  pub def size -> Int64
    @buf.size.to_int
  end

  def write_type_arg!(major: Int64, arg: UInt64)
    if arg <= 23_u64
      @buf.push!(cbor_pack_head(major, arg.to_i64).to_u8)
    elsif arg <= 255_u64
      @buf.push!(cbor_pack_head(major, 24).to_u8)
      @buf.push!(arg.to_u8)
    elsif arg <= 65535_u64
      @buf.push!(cbor_pack_head(major, 25).to_u8)
      @buf.push!(((arg >> 8_u64) & 255_u64).to_u8)
      @buf.push!((arg & 255_u64).to_u8)
    elsif arg <= 4294967295_u64
      @buf.push!(cbor_pack_head(major, 26).to_u8)
      @buf.push!(((arg >> 24_u64) & 255_u64).to_u8)
      @buf.push!(((arg >> 16_u64) & 255_u64).to_u8)
      @buf.push!(((arg >> 8_u64) & 255_u64).to_u8)
      @buf.push!((arg & 255_u64).to_u8)
    else
      @buf.push!(cbor_pack_head(major, 27).to_u8)
      @buf.push!(((arg >> 56_u64) & 255_u64).to_u8)
      @buf.push!(((arg >> 48_u64) & 255_u64).to_u8)
      @buf.push!(((arg >> 40_u64) & 255_u64).to_u8)
      @buf.push!(((arg >> 32_u64) & 255_u64).to_u8)
      @buf.push!(((arg >> 24_u64) & 255_u64).to_u8)
      @buf.push!(((arg >> 16_u64) & 255_u64).to_u8)
      @buf.push!(((arg >> 8_u64) & 255_u64).to_u8)
      @buf.push!((arg & 255_u64).to_u8)
    end
  end

  pub def write_uint!(val: UInt64)
    write_type_arg!(0, val)
  end

  pub def write_int!(val: Int64)
    if val >= 0
      write_type_arg!(0, val.to_u64)
    else
      # Negative integer -1 - n
      n = (-1 - val).to_u64
      write_type_arg!(1, n)
    end
  end

  pub def write_bytes!(data: Array[UInt8])
    n = data.size
    write_type_arg!(2, n)
    i = 0
    lim = n.to_int
    while i < lim
      @buf.push!(data[i])
      i += 1
    end
  end

  pub def write_text!(s: Str)
    n = s.size
    write_type_arg!(3, n)
    i = 0
    lim = n.to_int
    while i < lim
      @buf.push!(s.byte_at(i))
      i += 1
    end
  end

  pub def write_array_len!(count: UInt64)
    write_type_arg!(4, count)
  end

  pub def write_map_len!(pairs: UInt64)
    write_type_arg!(5, pairs)
  end

  pub def write_bool!(val: Bool)
    @buf.push!(cbor_pack_head(7, if val then 21 else 20 end).to_u8)
  end

  pub def write_null!
    @buf.push!(cbor_pack_head(7, 22).to_u8)
  end

  pub def write_f64!(val: Float64)
    bits = cbor_f64_to_u64(val)
    @buf.push!(cbor_pack_head(7, 27).to_u8)
    @buf.push!(((bits >> 56_u64) & 255_u64).to_u8)
    @buf.push!(((bits >> 48_u64) & 255_u64).to_u8)
    @buf.push!(((bits >> 40_u64) & 255_u64).to_u8)
    @buf.push!(((bits >> 32_u64) & 255_u64).to_u8)
    @buf.push!(((bits >> 24_u64) & 255_u64).to_u8)
    @buf.push!(((bits >> 16_u64) & 255_u64).to_u8)
    @buf.push!(((bits >> 8_u64) & 255_u64).to_u8)
    @buf.push!((bits & 255_u64).to_u8)
  end

  pub def finish! -> Array[UInt8]
    n = @buf.size.to_int
    out = Array[UInt8].with_capacity(n)
    i = 0
    while i < n
      out.push!(@buf[i])
      i += 1
    end
    out
  end
end

# ---------------------------------------------------------------------------
# CBOR Decoder (RFC 8949)
# ---------------------------------------------------------------------------

pub struct CborDecoder
  data: Array[UInt8]
  pos: Int64
end

impl CborDecoder
  pub def from_bytes(data: Array[UInt8]) -> CborDecoder
    n = data.size.to_int
    copy = Array[UInt8].with_capacity(n)
    i = 0
    while i < n
      copy.push!(data[i])
      i += 1
    end
    CborDecoder.new(data: take copy, pos: 0)
  end

  pub def remaining -> Int64
    @data.size.to_int - @pos
  end

  pub def eof? -> Bool
    @pos >= @data.size.to_int
  end

  pub def peek_major -> Result[Int64, String]
    return Err("unexpected EOF in CBOR stream") if @pos >= @data.size.to_int
    Ok(cbor_head_major(@data[@pos].to_i64))
  end

  def read_arg!(ai: Int64) -> Result[UInt64, String]
    dlen = @data.size.to_int
    if ai <= 23
      Ok(ai.to_u64)
    elsif ai == 24
      return Err("truncated CBOR 1-byte arg") if @pos + 1 > dlen
      v = @data[@pos].to_u64
      @pos += 1
      Ok(v)
    elsif ai == 25
      return Err("truncated CBOR 2-byte arg") if @pos + 2 > dlen
      v = (@data[@pos].to_u64 << 8_u64) | @data[@pos + 1].to_u64
      @pos += 2
      Ok(v)
    elsif ai == 26
      return Err("truncated CBOR 4-byte arg") if @pos + 4 > dlen
      v = (@data[@pos].to_u64 << 24_u64) | (@data[@pos + 1].to_u64 << 16_u64) |
      (@data[@pos + 2].to_u64 << 8_u64) | @data[@pos + 3].to_u64
      @pos += 4
      Ok(v)
    elsif ai == 27
      return Err("truncated CBOR 8-byte arg") if @pos + 8 > dlen
      v = (@data[@pos].to_u64 << 56_u64) | (@data[@pos + 1].to_u64 << 48_u64) |
      (@data[@pos + 2].to_u64 << 40_u64) | (@data[@pos + 3].to_u64 << 32_u64) |
      (@data[@pos + 4].to_u64 << 24_u64) | (@data[@pos + 5].to_u64 << 16_u64) |
      (@data[@pos + 6].to_u64 << 8_u64) | @data[@pos + 7].to_u64
      @pos += 8
      Ok(v)
    else
      Err("unsupported CBOR additional info #{ai}")
    end
  end

  pub def read_uint! -> Result[UInt64, String]
    return Err("unexpected EOF reading CBOR uint") if @pos >= @data.size.to_int
    head = @data[@pos].to_i64
    major = cbor_head_major(head)
    return Err("expected CBOR uint (major 0), got major #{major}") if major != 0
    @pos += 1
    read_arg!(cbor_head_ai(head))
  end

  pub def read_int! -> Result[Int64, String]
    return Err("unexpected EOF reading CBOR int") if @pos >= @data.size.to_int
    head = @data[@pos].to_i64
    major = cbor_head_major(head)
    ai = cbor_head_ai(head)
    if major == 0
      @pos += 1
      u = try read_arg!(ai)
      Ok(u.to_i64)
    elsif major == 1
      @pos += 1
      u = try read_arg!(ai)
      Ok(-1 - u.to_i64)
    else
      Err("expected CBOR int (major 0 or 1), got major #{major}")
    end
  end

  pub def read_bytes! -> Result[Array[UInt8], String]
    return Err("unexpected EOF reading CBOR bytes") if @pos >= @data.size.to_int
    head = @data[@pos].to_i64
    major = cbor_head_major(head)
    return Err("expected CBOR bytes (major 2), got major #{major}") if major != 2
    @pos += 1
    blen = (try read_arg!(cbor_head_ai(head))).to_i64
    return Err("truncated CBOR byte string") if @pos + blen > @data.size.to_int
    out = Array[UInt8].with_capacity(blen)
    i = 0
    while i < blen
      out.push!(@data[@pos + i])
      i += 1
    end
    @pos += blen
    Ok(out)
  end

  pub def read_text! -> Result[String, String]
    return Err("unexpected EOF reading CBOR text") if @pos >= @data.size.to_int
    head = @data[@pos].to_i64
    major = cbor_head_major(head)
    return Err("expected CBOR text (major 3), got major #{major}") if major != 3
    @pos += 1
    tlen = (try read_arg!(cbor_head_ai(head))).to_i64
    return Err("truncated CBOR text string") if @pos + tlen > @data.size.to_int
    buf = StringBuf.with_capacity(tlen.to_size)
    i = 0
    while i < tlen
      buf.push_byte!(@data[@pos + i])
      i += 1
    end
    @pos += tlen
    Ok(buf.freeze)
  end

  pub def read_array_len! -> Result[UInt64, String]
    return Err("unexpected EOF reading CBOR array") if @pos >= @data.size.to_int
    head = @data[@pos].to_i64
    major = cbor_head_major(head)
    return Err("expected CBOR array (major 4), got major #{major}") if major != 4
    @pos += 1
    read_arg!(cbor_head_ai(head))
  end

  pub def read_map_len! -> Result[UInt64, String]
    return Err("unexpected EOF reading CBOR map") if @pos >= @data.size.to_int
    head = @data[@pos].to_i64
    major = cbor_head_major(head)
    return Err("expected CBOR map (major 5), got major #{major}") if major != 5
    @pos += 1
    read_arg!(cbor_head_ai(head))
  end

  pub def read_bool! -> Result[Bool, String]
    return Err("unexpected EOF reading CBOR bool") if @pos >= @data.size.to_int
    head = @data[@pos].to_i64
    major = cbor_head_major(head)
    ai = cbor_head_ai(head)
    if major == 7 && ai == 20
      @pos += 1
      Ok(false)
    elsif major == 7 && ai == 21
      @pos += 1
      Ok(true)
    else
      Err("expected CBOR bool")
    end
  end

  pub def read_null! -> Result[Bool, String]
    return Err("unexpected EOF reading CBOR null") if @pos >= @data.size.to_int
    head = @data[@pos].to_i64
    if cbor_head_major(head) == 7 && cbor_head_ai(head) == 22
      @pos += 1
      Ok(true)
    else
      Err("expected CBOR null")
    end
  end

  pub def read_f64! -> Result[Float64, String]
    return Err("unexpected EOF reading CBOR f64") if @pos >= @data.size.to_int
    head = @data[@pos].to_i64
    if cbor_head_major(head) != 7 || cbor_head_ai(head) != 27
      return Err("expected CBOR float64 (0xFB)")
    end
    @pos += 1
    bits = try read_arg!(27)
    Ok(cbor_u64_to_f64(bits))
  end
end
