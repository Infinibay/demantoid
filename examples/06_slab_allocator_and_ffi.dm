# Example 06 (LOW-LEVEL #3): Custom Slab Allocator + Zero-Allocation C FFI (`Path`/`CStr`)
# Demonstrates:
# - The HONEST boundary for extreme systems code (a custom allocator over raw memory)
# - Isolated `trusted` + verifiable invariants (zero double-free, zero overlapping blocks)
# - `Path` (compatible with non-UTF-8 bytes on Linux and WTF-8 on Windows)
# - Zero-allocation `CStr` leveraging the native '\0' terminator in `String` and `Path` layouts

module LowLevelAllocAndFfi

# --- 1. Deterministic O(1) Slab Allocator over a static block (no OS heap) ---
# Instead of returning loose raw pointers that require lifetimes or `unsafe` at the call site,
# the allocator encapsulates raw memory behind a linear `SlabSlot` (movable, non-copyable)
# or a verified index.
struct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]
  memory: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]
  used: FixedArray[Bool, CAPACITY]
  free_count: Size

  invariant BLOCK_SIZE >= 8 && BLOCK_SIZE <= 1048576 && CAPACITY > 0 && CAPACITY <= 1048576
  invariant @free_count <= CAPACITY
  invariant @free_count == @used.view.count(|u| !u)
end

# Unique ownership token: represents an allocated block in the slab.
# Because it does NOT implement `Copy`, it is impossible to free it twice without moving it (`take`).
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

    # Simple linear scan (in production you would use a `UInt64` bitmap with 1-instruction `ctz`)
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

    nil # Unreachable: the `@free_count > 0` invariant guarantees at least one `false` slot exists
  end

  # Safe zero-copy access to the block as `mut Bytes` without exposing raw pointers
  verified total view def bytes_mut!(tok: BlockToken) -> mut Bytes
    requires tok.index < CAPACITY
    requires @used[tok.index]

    start = tok.index * BLOCK_SIZE
    @memory.slice_mut(start ... start + BLOCK_SIZE)
  end

  # `take tok` consumes the token: guarantees at the type level there is NO use-after-free or double-free
  verified total def free!(take tok: BlockToken)
    requires tok.index < CAPACITY
    requires @used[tok.index]
    ensures  !@used[tok.index]
    ensures  @free_count == old(@free_count) + 1

    @used[tok.index] = false
    @free_count += 1
  end
end

# --- 2. Clean C FFI with `extern_spec`, `Path`, and zero extra allocations via `CStr` ---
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

# Reads an arbitrary file from disk (even with a non-UTF-8 path on Linux)
# using C FFI with 0 allocations in `with_cstr` and zero-copy UTF-8 validation.
def read_small_config(path: Path) -> Result[String, FileError]
  # `path.with_cstr` reuses the native '\0' in `Path`'s layout -> 0 mallocs!
  fd = path.with_cstr do |c_path|
    trusted(reason: "POSIX open with validated NUL-terminated CStr") {
      libc.open(c_path, O_RDONLY)
    }
  end
  return Err(FileError::OpenFailed) if fd < 0

  # RAII / deterministic cleanup on exit along any path (`return` or `try`)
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
  # Validates UTF-8 and transfers the buffer directly into `String` without copying bytes
  String.from_utf8(take raw).map_err(|_| FileError::InvalidUtf8)
end
