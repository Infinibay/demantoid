# Programa 06 (MUY BAJO NIVEL): Módulo `no_alloc` con FixedRingBuf + `view struct` Zero-Copy
# CERO alocaciones en heap, CERO `<'a>`, verificable nativamente y cross-compilable a ARM32/ARM64/x86!
module LowLevelNoAlloc
  no_alloc

# Buffer circular de 256 bytes 100% en el stack (cero heap)
struct RingBuf256
  data: FixedArray[UInt8, 256]
  head: Size
  len: Size
end

impl RingBuf256
  def empty? -> Bool = @len == 0
  def full?  -> Bool = @len == 256
  def size   -> Size = @len

  def push!(byte: UInt8) -> Bool
    return false if @len == 256
    dist = 256 - @head
    tail = if @len < dist then @head + @len else @len - dist end
    @data[tail] = byte
    @len += 1
    true
  end

  def pop_or_zero! -> UInt8
    return 0_u8 if @len == 0
    val = @data[@head]
    @head = if @head + 1 == 256 then 0 else @head + 1 end
    @len -= 1
    val
  end
end

# Vista de 2ª clase zero-copy para un encabezado de paquete de protocolo binario
view struct MiniPacket
  magic: UInt16
  flags: UInt8
  payload_len: UInt8
  payload: Bytes
end

verified total def read_be_u16(b0: UInt64, b1: UInt64) -> res: UInt64
  requires b0 <= 255 && b1 <= 255
  ensures  res <= 65535

  b0 * 256 + b1
end

def parse_mini_packet(raw: Bytes) -> MiniPacket
  if raw.size < 4_u64
    return MiniPacket.new(magic: 0_u16, flags: 0_u8, payload_len: 0_u8, payload: raw[0...0])
  end
  magic = read_be_u16(raw[0].to_u64, raw[1].to_u64).to_u16
  flags = raw[2]
  plen  = raw[3]
  max_end = 4_u64 + plen.to_size
  clamped_end = if max_end > raw.size then raw.size else max_end end
  MiniPacket.new(
    magic: magic,
    flags: flags,
    payload_len: (clamped_end - 4_u64).to_u8,
    payload: raw[4...clamped_end]
  )
end

def main -> Int64
  puts "=== BAJO NIVEL [no_alloc]: RingBuf256 + MiniPacket view struct ==="

  rb = RingBuf256.new(data: FixedArray.filled(0_u8), head: 0, len: 0)
  assert rb.empty?

  assert rb.push!(65_u8)
  assert rb.push!(66_u8)
  assert rb.push!(67_u8)
  assert rb.size == 3

  a = rb.pop_or_zero!
  b = rb.pop_or_zero!
  c = rb.pop_or_zero!
  assert a == 65_u8 && b == 66_u8 && c == 67_u8
  assert rb.empty?
  puts "RingBuf256 OK (bytes leidos: A, B, C en 0 alocaciones heap)"

  # Parseo zero-copy sobre literal estático .rodata:
  # Bytes: 'D'(0x44), 'M'(0x4D) -> magic 0x444D = 17485, flags=0x01, len=5, payload="HELLO"
  raw_pkt = "DM\x01\x05HELLO"
  pkt = parse_mini_packet(raw_pkt.bytes)
  puts "MiniPacket parsed zero-copy:"
  puts pkt.magic.to_i64
  puts pkt.payload

  assert pkt.magic == 17485_u16
  assert pkt.payload == "HELLO"
  0
end
