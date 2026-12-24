# Example 04 (LOW-LEVEL #1): Bare-Metal UART Driver for ARM32 / x86
# Demonstrates:
# - `no_alloc`: compile-time guarantee of ZERO heap allocations (kernel/embedded ready)
# - `#[repr(C)]` and typed MMIO access with volatile semantics (`MmioReg`)
# - `FixedRingBuf[UInt8, 256]`: static-memory circular buffer, formally verified,
#   ZERO runtime bounds checks, ZERO `<'a>`, ZERO GC
# - Tiny, auditable `trusted` boundary limited strictly to physical register access

module BareMetalUart
  no_alloc # The compiler REJECTS any heap use or dynamic `String` in this module

# --- 1. Fixed-size Ring Buffer (100% safe, 0 unsafe, 0 heap, verified @total) ---
struct FixedRingBuf[T: Copy, const N: Size]
  data: FixedArray[T, N]
  head: Size
  len: Size

  # Invariants verified on entry and exit of every public method
  invariant N > 0 && N <= 65_536
  invariant @head < N
  invariant @len <= N
end

impl[T: Copy, const N: Size] FixedRingBuf[T, N]
  def new(zero: T) -> FixedRingBuf[T, N]
    FixedRingBuf(data: FixedArray.filled(zero), head: 0, len: 0)
  end

  verified total def empty? -> Bool = @len == 0
  verified total def full?  -> Bool = @len == N
  verified total def size   -> Size = @len

  verified total def push!(byte: T) -> pushed: Bool
    ensures pushed  ==> (@len == old(@len) + 1)
    ensures !pushed ==> (@len == old(@len))

    return false if @len == N

    # Linear arithmetic (no nonlinear `%`): the native verifier proves `tail < N` in ~2 ms
    # and LLVM eliminates the bounds check on `@data[tail]`.
    dist = N - @head
    tail = if @len < dist then @head + @len else @len - dist end

    @data[tail] = byte
    @len += 1
    true
  end

  verified total def pop! -> res: T?
    ensures old(@len) == 0 ==> (res == nil && @len == 0)
    ensures old(@len) > 0  ==> (res != nil && @len == old(@len) - 1)

    return nil if @len == 0

    val = @data[@head]
    @head = if @head + 1 == N then 0 else @head + 1 end
    @len -= 1
    val
  end
end

# --- 2. MMIO Registers of a UART peripheral (e.g. ARM PL011) ---
#[repr(C)]
struct Pl011Regs
  dr: MmioReg[UInt32]       # 0x00 Data Register
  _pad: FixedArray[UInt32, 5]
  fr: MmioReadReg[UInt32]   # 0x18 Flag Register (read-only!)
end

const UART_FR_TXFF: UInt32 = 1 << 5 # TX FIFO full
const UART_FR_RXFE: UInt32 = 1 << 4 # RX FIFO empty

struct UartDriver
  base_addr: USize
  rx_buf: FixedRingBuf[UInt8, 256]
  tx_buf: FixedRingBuf[UInt8, 256]
end

impl UartDriver
  # Only `trusted` blocks in the file: converting a physical hardware address into `Mmio`
  trusted(reason: "PL011 UART MMIO base address fixed by SoC memory map")
  def regs_write_dr(byte: UInt8)
    ptr = Ptr[Pl011Regs].from_addr(@base_addr)
    ptr.dr.write_volatile(byte.to_u32)
  end

  trusted(reason: "PL011 UART MMIO flag/data read")
  def regs_read_fr -> UInt32
    Ptr[Pl011Regs].from_addr(@base_addr).fr.read_volatile
  end

  trusted(reason: "PL011 UART MMIO data read")
  def regs_read_dr -> UInt8
    (Ptr[Pl011Regs].from_addr(@base_addr).dr.read_volatile & 0xFF).to_u8
  end

  # From here on, the ENTIRE driver is 100% safe, clean, and `unsafe`-free:
  def new(base_addr: USize) -> UartDriver
    UartDriver(
      base_addr: base_addr,
      rx_buf: FixedRingBuf.new(0_u8),
      tx_buf: FixedRingBuf.new(0_u8)
    )
  end

  # Routine invoked from the hardware interrupt (IRQ): O(1), 0 allocs, panic-free
  verified total def on_rx_irq!
    # Bounded to 32 reads per IRQ to guarantee termination (`total`) and bounded latency
    32.times do
      break if (regs_read_fr & UART_FR_RXFE) != 0
      byte = regs_read_dr
      @rx_buf.push!(byte) # If the ring buffer is full, drops cleanly without panicking
    end
  end

  # Sends a byte slice (`StrView` or `Bytes`) without allocating or copying anything
  def write_str!(msg: StrView) -> Size
    sent: Size = 0
    msg.bytes.each do |b|
      break unless @tx_buf.push!(b)
      sent += 1
    end
    flush_tx!
    sent
  end

  def flush_tx!
    while !@tx_buf.empty?
      break if (regs_read_fr & UART_FR_TXFF) != 0
      if b = @tx_buf.pop!
        regs_write_dr(b)
      end
    end
  end
end
