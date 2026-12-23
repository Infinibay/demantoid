# Ejemplo 04 (MUY BAJO NIVEL #1): Driver UART Bare-Metal para ARM32 / x86
# Demuestra:
# - `no_alloc`: garantía en compilación de CERO alocaciones en heap (apto para kernel/embebido)
# - `#[repr(C)]` y acceso MMIO tipado con semántica volatile (`MmioReg`)
# - `FixedRingBuf[UInt8, 256]`: buffer circular en memoria estática, verificado formalmente,
#   CERO bounds-checks en runtime, CERO `<'a>`, CERO GC
# - Frontera `trusted` diminuta y auditable solo en el acceso al registro físico

module BareMetalUart
  no_alloc # El compilador RECHAZA cualquier uso de heap o `String` dinámico en este módulo

# --- 1. Ring Buffer de tamaño fijo (100% seguro, 0 unsafe, 0 heap, verificado @total) ---
struct FixedRingBuf[T: Copy, const N: Size]
  data: FixedArray[T, N]
  head: Size
  len: Size

  # Invariantes verificados al entrar y salir de cada método público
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

    # Aritmética lineal (sin `%` no lineal): el verificador nativo prueba `tail < N` en ~2 ms
    # y LLVM elimina el bounds-check del acceso a `@data[tail]`.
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

# --- 2. Registros MMIO de un periférico UART (ej. ARM PL011) ---
#[repr(C)]
struct Pl011Regs
  dr: MmioReg[UInt32]       # 0x00 Data Register
  _pad: FixedArray[UInt32, 5]
  fr: MmioReadReg[UInt32]   # 0x18 Flag Register (solo lectura!)
end

const UART_FR_TXFF: UInt32 = 1 << 5 # TX FIFO full
const UART_FR_RXFE: UInt32 = 1 << 4 # RX FIFO empty

struct UartDriver
  base_addr: USize
  rx_buf: FixedRingBuf[UInt8, 256]
  tx_buf: FixedRingBuf[UInt8, 256]
end

impl UartDriver
  # Único bloque `trusted` del archivo: convertir una dirección física del hardware en `Mmio`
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

  # A partir de aquí TODO el driver es 100% seguro, limpio y sin `unsafe`:
  def new(base_addr: USize) -> UartDriver
    UartDriver(
      base_addr: base_addr,
      rx_buf: FixedRingBuf.new(0_u8),
      tx_buf: FixedRingBuf.new(0_u8)
    )
  end

  # Rutina llamada desde la interrupción de hardware (IRQ): O(1), 0 allocs, sin panics
  verified total def on_rx_irq!
    # Acotado a 32 lecturas por IRQ para garantizar terminación (`total`) y latencia acotada
    32.times do
      break if (regs_read_fr & UART_FR_RXFE) != 0
      byte = regs_read_dr
      @rx_buf.push!(byte) # Si el ring buffer está lleno, descarta limpiamente sin panic
    end
  end

  # Envía un slice de bytes (`Str` o `Bytes`) sin alocar ni copiar nada
  def write_str!(msg: Str) -> Size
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
