# Ejemplo 06 (MUY BAJO NIVEL #3): Slab Allocator Propio + C FFI sin Alocaciones (`Path`/`CStr`)
# Demuestra:
# - La frontera HONESTA para código de sistemas extremos (un allocator propio sobre memoria cruda)
# - `trusted` aislado + invariantes verificables (cero double-free, cero solapamiento de bloques)
# - `Path` (compatible con bytes no-UTF-8 en Linux y WTF-8 en Windows)
# - `CStr` con 0 alocaciones aprovechando el '\0' nativo del layout de `String` y `Path`

module LowLevelAllocAndFfi

# --- 1. Slab Allocator determinista O(1) sobre un bloque estático (sin heap del SO) ---
# En lugar de devolver punteros crudos sueltos que requieren lifetimes o `unsafe` en el usuario,
# el allocator encapsula la memoria cruda detrás de un `SlabSlot` lineal (movible, no copiable)
# o un índice verificado.
struct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]
  memory: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]
  used: FixedArray[Bool, CAPACITY]
  free_count: Size

  invariant BLOCK_SIZE >= 8 && BLOCK_SIZE <= 1048576 && CAPACITY > 0 && CAPACITY <= 1048576
  invariant @free_count <= CAPACITY
  invariant @free_count == @used.view.count(|u| !u)
end

# Token de propiedad único: representa un bloque alocado en el slab.
# Como NO implementa `Copy`, es imposible liberarlo dos veces sin moverlo (`take`).
struct BlockToken
  index: Size
end

impl[const BLOCK_SIZE: Size, const CAPACITY: Size] FixedSlab[BLOCK_SIZE, CAPACITY]
  def new -> FixedSlab[BLOCK_SIZE, CAPACITY]
    FixedSlab(
      memory: FixedArray.filled(0_u8),
      used: FixedArray.filled(false),
      free_count: CAPACITY
    )
  end

  verified total def alloc! -> res: BlockToken?
    ensures match res
      when Some(tok) then tok.index < CAPACITY && @used[tok.index] && @free_count == old(@free_count) - 1
      when None      then @free_count == 0
    end

    return nil if @free_count == 0

    # Búsqueda lineal simple (en producción usarías un bitmap `UInt64` con `ctz` en 1 instrucción)
    i: Size = 0
    while i < CAPACITY
      invariant i <= CAPACITY
      invariant forall k in 0...i: @used[k]
      decreases CAPACITY - i

      if !@used[i]
        @used[i] = true
        @free_count -= 1
        return BlockToken.new(index: i)
      end
      i += 1
    end

    nil # Inalcanzable: el invariante `@free_count > 0` garantiza que existe al menos un `false`
  end

  # Acceso seguro zero-copy al bloque como `mut Bytes` sin exponer punteros crudos
  verified total view def bytes_mut!(tok: BlockToken) -> mut Bytes
    requires tok.index < CAPACITY
    requires @used[tok.index]

    start = tok.index * BLOCK_SIZE
    @memory.slice_mut(start ... start + BLOCK_SIZE)
  end

  # `take tok` consume el token: garantiza a nivel de tipos que NO hay use-after-free ni double-free
  verified total def free!(take tok: BlockToken)
    requires tok.index < CAPACITY
    requires @used[tok.index]
    ensures  !@used[tok.index]
    ensures  @free_count == old(@free_count) + 1

    @used[tok.index] = false
    @free_count += 1
  end
end

# --- 2. C FFI Limpio con `extern_spec`, `Path` y `CStr` sin alocaciones extra ---
extern_spec("libc")
  def open(path: CStr, flags: Int32) -> Int32
    ensures result >= -1
  end

  def read(fd: Int32, mut buf: Bytes) -> Int64
    ensures result == -1 || (0 <= result && result.to_int <= buf.size.to_int)
  end

  def close(fd: Int32) -> Int32
end

const O_RDONLY: Int32 = 0

enum FileError = OpenFailed | ReadFailed | InvalidUtf8

# Lee un archivo arbitrario del disco (incluso con nombre no-UTF-8 en Linux)
# usando C FFI con 0 alocaciones en `with_cstr` y validación UTF-8 zero-copy.
def read_small_config(path: Path) -> Result[String, FileError]
  # `path.with_cstr` reutiliza el '\0' nativo del layout de `Path` -> 0 mallocs!
  fd = path.with_cstr do |c_path|
    trusted(reason: "POSIX open with validated NUL-terminated CStr") {
      libc.open(c_path, O_RDONLY)
    }
  end
  return Err(FileError::OpenFailed) if fd < 0

  # RAII / limpieza determinista al salir por cualquier rama (`return` o `try`)
  defer {
    trusted(reason: "Closing owned valid fd") { libc.close(fd) }
  }

  raw = Array[UInt8].with_capacity(4096)
  raw.resize!(4096, 0_u8)

  n = trusted(reason: "POSIX read into valid mutable slice") {
    libc.read(fd, mut raw.as_mut_bytes)
  }
  return Err(FileError::ReadFailed) if n < 0

  raw.truncate!(n.to_size)
  # Valida UTF-8 y transfiere el buffer directo a `String` sin copiar los bytes
  String.from_utf8(take raw).map_err(|_| FileError::InvalidUtf8)
end
