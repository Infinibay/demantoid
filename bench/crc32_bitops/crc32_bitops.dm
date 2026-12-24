# Bitwise & Checksum Benchmark: Table-driven IEEE CRC32 + 64-bit bit-mixing (32 MiB)

module BenchCrc32Bitops

def main
  buf_len = 32 * 1024 * 1024
  mut buf = Array[UInt8].with_capacity(buf_len.to_u64)
  i = 0
  while i < buf_len
    buf.push!(((i * 131 + 17) & 255).to_u8)
    i += 1
  end

  mut table = Array[UInt32].with_capacity(256_u64)
  ti = 0
  while ti < 256
    c = ti.to_u32
    k = 0
    while k < 8
      if (c & 1_u32) != 0_u32
        c = (c >> 1_u32) ^ 0xEDB88320_u32
      else
        c = c >> 1_u32
      end
      k += 1
    end
    table.push!(c)
    ti += 1
  end

  crc = 0xFFFFFFFF_u32
  i = 0
  while i < buf_len
    idx = ((crc ^ buf[i].to_u32) & 0xFF_u32).to_i64
    crc = table[idx] ^ (crc >> 8_u32)
    i += 1
  end
  crc = crc ^ 0xFFFFFFFF_u32

  mix = 0x9E3779B97F4A7C15_u64
  pop_acc = 0_u64
  i = 0
  while i < buf_len
    w = buf[i].to_u64 |
        (buf[i + 1].to_u64 << 8_u64) |
        (buf[i + 2].to_u64 << 16_u64) |
        (buf[i + 3].to_u64 << 24_u64) |
        (buf[i + 4].to_u64 << 32_u64) |
        (buf[i + 5].to_u64 << 40_u64) |
        (buf[i + 6].to_u64 << 48_u64) |
        (buf[i + 7].to_u64 << 56_u64)
    mix = mix ^ w
    mix = mix.rotl(13_u64) ^ mix.rotr(7_u64)
    mix = mix * 0xBF58476D1CE4E5B9_u64
    pop_acc = pop_acc + Bits.popcount(mix)
    mix = mix ^ (mix >> 31_u64)
    i += 8
  end
  mix = mix ^ pop_acc

  puts "#{crc} #{mix}"
end
