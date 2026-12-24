# Benchmark: In-Memory CSV Parsing (500,000 synthetic rows)
# Generates 500,000 rows of "id,price_cents,qty,cat_code,flag\n" in memory,
# then parses the byte buffer without regex into integer totals and checksums.

module BenchCsvParse

def push_u64_ascii!(mut buf: Array[UInt8], mut tmp: Array[UInt8], v_in: UInt64)
  if v_in == 0_u64
    buf.push!(48_u8)
    return
  end
  v = v_in
  n = 0
  while v > 0_u64
    tmp[n] = (48_u64 + (v % 10_u64)).to_u8
    n += 1
    v = v / 10_u64
  end
  while n > 0
    n -= 1
    buf.push!(tmp[n])
  end
end

def main
  num_rows = 500_000
  mut buf = Array[UInt8].with_capacity((num_rows * 32).to_u64)
  mut tmp = Array[UInt8].with_capacity(24_u64)
  k = 0
  while k < 24
    tmp.push!(0_u8)
    k += 1
  end

  state: UInt64 = 0x9E3779B97F4A7C15_u64
  i = 0
  while i < num_rows
    state = state * 6364136223846793005_u64 + 1442695040888963407_u64
    id = (i + 1).to_u64
    price = ((state >> 16_u64) % 100_000_u64) + 1_u64
    qty = ((state >> 33_u64) % 50_u64) + 1_u64
    cat = (state >> 40_u64) % 20_u64
    flag = (state >> 48_u64) & 1_u64

    push_u64_ascii!(mut buf, mut tmp, id)
    buf.push!(44_u8)
    push_u64_ascii!(mut buf, mut tmp, price)
    buf.push!(44_u8)
    push_u64_ascii!(mut buf, mut tmp, qty)
    buf.push!(44_u8)
    push_u64_ascii!(mut buf, mut tmp, cat)
    buf.push!(44_u8)
    push_u64_ascii!(mut buf, mut tmp, flag)
    buf.push!(10_u8)
    i += 1
  end

  len = buf.len
  total_rows = 0
  revenue = 0
  checksum: UInt64 = 0_u64
  mut cat_totals = Array[Int64].with_capacity(20_u64)
  c = 0
  while c < 20
    cat_totals.push!(0)
    c += 1
  end

  rep = 0
  while rep < 3
    p = 0
    while p < len
      id = 0
      while p < len && buf[p] != 44_u8
        id = id * 10 + (buf[p] - 48_u8).to_i64
        p += 1
      end
      p += 1

      price = 0
      while p < len && buf[p] != 44_u8
        price = price * 10 + (buf[p] - 48_u8).to_i64
        p += 1
      end
      p += 1

      qty = 0
      while p < len && buf[p] != 44_u8
        qty = qty * 10 + (buf[p] - 48_u8).to_i64
        p += 1
      end
      p += 1

      cat = 0
      while p < len && buf[p] != 44_u8
        cat = cat * 10 + (buf[p] - 48_u8).to_i64
        p += 1
      end
      p += 1

      flag = 0
      while p < len && buf[p] != 10_u8
        flag = flag * 10 + (buf[p] - 48_u8).to_i64
        p += 1
      end
      p += 1

      total_rows += 1
      if flag == 1
        revenue += price * qty
      end
      cat_totals[cat] = cat_totals[cat] + qty
      checksum = checksum * 131_u64 + (id + price * 3 + qty * 7 + cat * 11 + flag).to_u64
    end
    rep += 1
  end

  cat_weighted = 0
  c = 0
  while c < 20
    cat_weighted += cat_totals[c] * (c + 1)
    c += 1
  end

  puts "#{total_rows} #{revenue} #{cat_weighted} #{checksum}"
end
