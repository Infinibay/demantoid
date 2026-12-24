// Demantoid Interactive Documentation — Part II: Types, Traits, Generics, and MVS Memory
// Chapters 4 & 5:
//   - Ch. 4 (`genericos-traits-extend`): Generics, All 14 Traits, Enumerable[T], Composition, and extend
//   - Ch. 5 (`memoria-mvs-no-alloc`): 5-Layer Memory Safety (MVS + RAII + Concurrency + no_alloc)
// Loaded before website/data/en/guide.js

window.DEMANTOID_CHAPTERS_P2_EN = [
  // ===========================================================================
  // CHAPTER 4: GENERICS, ALL TRAITS, ENUMERABLE[T], COMPOSITION, AND EXTEND
  // ===========================================================================
  {
    slug: "genericos-traits-extend",
    part: "tipos-memoria",
    number: 4,
    title: "Generics, All 14 Traits, Enumerable[T], Composition, and `extend`",
    shortTitle: "Generics & Traits",
    level: "Intermediate",
    readMinutes: 18,
    summary:
      "Complete encyclopedia of Demantoid's trait and polymorphism system: all 14 language and `std/` traits, exact per-type implementation matrix, monomorphized generics and `const` generics, `Iterator[T]`/`Enumerable[T]` with zero-GC `yield`, inheritance-free composition (`via`, `delegate`, `any`), and lexical `extend` extensions.",
    badges: ["14 Traits", "Generics", "const Generics", "Enumerable[T]", "extend"],
    sections: [
      {
        id: "catalogo-todos-los-traits",
        title: "Exhaustive Catalog of All 14 Language and `std/` Traits",
        blocks: [
          {
            type: "p",
            text: "Unlike traditional object-oriented languages built on class inheritance, in Demantoid **all polymorphic behavior is expressed through traits**. Beyond defining your own traits, the compiler and standard library provide **14 foundational traits** grouped into four families: **7 core traits in `std.prelude`**, **2 compiler-intrinsic traits (`Copy` and `Drop`)**, **2 iteration traits in `std.col.iter`**, and **3 composable I/O traits in `std.io`**."
          },
          {
            type: "table",
            caption: "Master catalog of all built-in and standard-library traits",
            headers: ["Trait", "Module", "Exact methods / signatures", "Built-in / `std/` types implementing it", "What requires it"],
            rows: [
              [
                "`Equatable`",
                "`std.prelude`",
                "`def equals?(other: Self) -> Bool` (alongside native `==`, `!=` on scalars and text)",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Float64`, `Bool`, `String`, `StrView`, `Bytes`, `Uuid`, `BigInt`, `Duration`, `Instant`, `DateTime`, `FilePath`, `ByteBuf`, `Complex`, `Ipv4Addr`, `Ipv6Addr`, `SocketAddr`, `ValueKind`, `RegexMatch`",
                "Generic structural equality; required alongside `Hashable` by `Map[K, V]`, `Set[T]`, and `LruCache[K, V]`."
              ],
              [
                "`Comparable`",
                "`std.prelude`",
                "`def compare(other: Self) -> Int64` (`< 0`, `0`, `> 0`; alongside `<`, `<=`, `>`, `>=` on scalars)",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Float64`, `Bool`, `String`, `StrView`, `Uuid`, `BigInt`, `Duration`, `Instant`, `DateTime`, `TimerEntry`",
                "Total ordering: required by `algo.sort![T]`, `algo.binary_search[T]`, `BinaryHeap[T]`, `Enumerable.min_by[K]`, and `Enumerable.max_by[K]`."
              ],
              [
                "`Hashable`",
                "`std.prelude`",
                "`def hash64 -> UInt64`",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Bool`, `String`, `StrView`, `Bytes`, `Uuid`, `FilePath` *(not `Float64`)*",
                "Deterministic 64-bit hashing (SplitMix64 / FNV-1a): required alongside `Equatable` by `Map[K, V]`, `Set[T]`, and `LruCache[K, V]`."
              ],
              [
                "`Printable`",
                "`std.prelude`",
                "`def to_s -> String`",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Float64`, `Bool`, `String`, `StrView`, `Uuid`, `BigInt`, `Duration`, `DateTime`, `FilePath`, `Complex`, `Ipv4Addr`, `Ipv6Addr`, `SocketAddr`, `ValueKind`, `RegexMatch`, and all 5 types in `std.error`",
                "Human-readable formatting for `print_printable(item: Printable)`, logs, debugging, and explicit `\"#{x.to_s}\"` interpolation."
              ],
              [
                "`Default`",
                "`std.prelude`",
                "`def default -> Self`",
                "`Int64` (`0`), `Int32` (`0_i32`), `UInt64` (`0_u64`), `UInt32` (`0_u32`), `UInt8` (`0_u8`), `Float64` (`0.0`), `Bool` (`false`), `String` (`\"\"`), `Uuid`, `BigInt`",
                "Constructing neutral initial values in generic algorithms and data structures."
              ],
              [
                "`Clone`",
                "`std.prelude`",
                "`def clone -> Self`",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Float64`, `Bool`, `String`, `Uuid`, `BigInt`",
                "Explicit deep copy of owned values; required by `Locked[T: Clone]` and `OnceCell[T: Clone]` in `std.sync.mutex`."
              ],
              [
                "`Copy`",
                "Compiler *(marker)*",
                "*(no methods; checked by `Ty::is_copy()`)*",
                "`Int8..64`, `UInt8..64`, `Size`, `USize`, `Float32`, `Float64`, `Bool`, `Char`, `Unit`, `StrView`, `Bytes`, `ffi.CStr`, `RawPtr`, `Handle[T]`, `Enum`, refined types, `Option[T]` if `T: Copy`, tuples of `Copy` fields",
                "Trivial bitwise copy with no heap or destructor: avoids moves on `take` and enables static buffers like `FixedRingBuf[T: Copy, const N: Size]`."
              ],
              [
                "`Drop`",
                "Compiler *(RAII)*",
                "`def drop!`",
                "`File`, `TempFile`, `TempDir`, `BufWriter[W]`, `TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`, `UnixListener`, `HttpServer`, `TlsStream`, `SqliteDb`, `PreparedStmt`, `Child`, `OwnedFd`, `Mmap`, `Mutex`, `RwLock`, `Condvar`, `Barrier`, `Semaphore`, `Locked[T]`, `OnceCell[T]`, `AtomicI64`, `AtomicBool`, `Channel[T]`, `CancelToken`",
                "Deterministic LIFO destructor on exit from any lexical scope (including early `return` and `try`)."
              ],
              [
                "`Error`",
                "`std.prelude`",
                "`def message -> StrView` and `def code -> Int64`",
                "`IoError`, `ParseError`, `CryptoError`, `TlsError`, `DbError` (in `std.error`)",
                "Uniform typed error hierarchy for `Result[T, E]` with zero-copy message and numeric diagnostic code."
              ],
              [
                "`Iterator[T]`",
                "`std.col.iter`",
                "`def next! -> Option[T]`",
                "`RangeIter`, `ArrayIter[T]`, `DequeIter[T]`, `MapIter[K, V]`, `SetIter[T]`, `TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`",
                "Step-by-step pull iteration and composition of lazy adapters with zero intermediate allocations."
              ],
              [
                "`Enumerable[T]`",
                "`std.col.iter`",
                "`def each` *(with `yield`)* + **19 default methods** (`map`, `select`, `reduce`, `min_by`, etc.)",
                "`IntRange`, `RangeIter`, `ArrayIter[T]`, `Deque[T]`, `DequeIter[T]`, `Map[K, V]`, `MapIter[K, V]`, `Set[T]`, `SetIter[T]`, and all lazy adapters",
                "Full Ruby-style functional API over any sequence using zero-GC inlined blocks."
              ],
              [
                "`Reader`",
                "`std.io`",
                "`def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]`",
                "`File`, `Cursor`, `Stdin`, `BufReader[R]`, `TcpStream`, `UnixStream`, `TlsStream`, `OwnedFd`",
                "Polymorphic byte reading: required by `BufReader[R: Reader]`, `io.read_all!`, `io.read_exact!`, `io.read_to_string!`, and `io.copy!`."
              ],
              [
                "`Writer`",
                "`std.io`",
                "`def write!(data: Bytes) -> Result[Int64, IoError]` and `def flush! -> Result[Unit, IoError]`",
                "`File`, `Cursor`, `Stdout`, `Stderr`, `BufWriter[W]`, `TcpStream`, `UnixStream`, `TlsStream`, `OwnedFd`",
                "Polymorphic byte writing: required by `BufWriter[W: Writer]` (with RAII flush in `Drop`), `io.write_all!`, and `io.copy!`."
              ],
              [
                "`Seeker`",
                "`std.io`",
                "`def seek!(pos: SeekFrom) -> Result[Int64, IoError]` (`SeekFrom = Start | Current | End`)",
                "`File`, `Cursor`",
                "Random-access positioning in seekable streams (files and in-memory buffers)."
              ]
            ]
          },
          {
            type: "p",
            text: "The matrix below details exactly which `std.prelude` and compiler traits each primitive and built-in type implements:"
          },
          {
            type: "table",
            caption: "Trait matrix per primitive and built-in type (when importing `std.prelude`)",
            headers: ["Type", "`Copy`", "`Equatable`", "`Comparable`", "`Hashable`", "`Printable`", "`Default`", "`Clone`"],
            rows: [
              ["`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`", "Yes", "Yes", "Yes", "Yes", "Yes", "Yes (`0`)", "Yes"],
              ["`Bool`", "Yes", "Yes", "Yes (`false < true`)", "Yes", "Yes", "Yes (`false`)", "Yes"],
              ["`Float64`", "Yes", "Yes", "Yes", "No *(IEEE NaN)*", "Yes", "Yes (`0.0`)", "Yes"],
              ["`Int8`, `Int16`, `UInt16`, `Float32`, `Char`, `Size`, `USize`", "Yes", "Op. `==`/`!=` *", "Op. `<`/`>` *", "*(via `.to_i64`/`.to_u64`)*", "`#{x}` interpolation", "—", "Trivial copy"],
              ["`String` *(owned)*", "No *(RAII)*", "Yes", "Yes *(lexicographic)*", "Yes *(FNV-1a)*", "Yes", "Yes (`\"\"`)", "Yes *(deep copy)*"],
              ["`StrView` *(2nd-class view)*", "Yes", "Yes", "Yes *(lexicographic)*", "Yes *(FNV-1a)*", "Yes", "No *(view)*", "No *(view)*"],
              ["`Bytes` *(2nd-class view)*", "Yes", "Yes", "—", "Yes *(FNV-1a)*", "—", "No *(view)*", "No *(view)*"],
              ["`Handle[T]`, `RawPtr`, `ffi.CStr`, `Unit`", "Yes", "Op. `==`/`!=`", "—", "—", "—", "—", "Trivial copy"],
              ["`Array[T]`, `FixedArray[T, N]`, `Pool[T]`", "No", "—", "—", "—", "—", "—", "—"]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Why doesn't `Float64` implement `Hashable`, or `StrView`/`Bytes` implement `Default`/`Clone`?",
            text: "These are deliberate soundness decisions: in IEEE 754, `NaN != NaN` and `+0.0 == -0.0` have distinct bit patterns, which would violate the `a.equals?(b) ==> a.hash64 == b.hash64` invariant in `Map`/`Set`. Meanwhile, `StrView` and `Bytes` are second-class views (they do not own memory), so they do not need `Clone` and cannot fabricate an owned buffer in `Default`. For widths like `Int8`, `Int16`, `UInt16`, or `Char`, all native operators (`==`, `<`, `<=`, `>`, `>=`) work directly, and you can write your own `impl` or convert to `Int64`/`UInt64` when using them as `Map` keys."
          }
        ]
      },
      {
        id: "implementar-multiples-traits",
        title: "Implementing Multiple Traits on Custom Structs (`Equatable`..`Drop`, `Error`, `std.io`)",
        blocks: [
          {
            type: "p",
            text: "In Demantoid, giving your own types full support for generic collections (`Map`, `Set`, `algo.sort!`, `BinaryHeap`), default values, explicit cloning, formatting, and deterministic RAII cleanup is simply a matter of declaring clean, explicit `impl Trait for MyType` blocks:"
          },
          {
            type: "code",
            lang: "dm",
            title: "point_all_traits.dm",
            code: "module PointTraitsDemo\nimport std.prelude\nimport std.col.map\nimport std.col.set\nimport std.col.algo\nimport std.col.deque\n\nstruct Point\n  x: Int64\n  y: Int64\n  label: String\nend\n\nimpl Equatable for Point\n  pub def equals?(other: Self) -> Bool\n    @x == other.x && @y == other.y\n  end\nend\n\nimpl Comparable for Point\n  pub def compare(other: Self) -> Int64\n    if @x < other.x\n      -1\n    elsif @x > other.x\n      1\n    elsif @y < other.y\n      -1\n    elsif @y > other.y\n      1\n    else\n      0\n    end\n  end\nend\n\nimpl Hashable for Point\n  pub def hash64 -> UInt64\n    # Mandatory invariant: use only the same fields as `equals?` (`@x`, `@y`)\n    h1 = @x.hash64\n    h2 = @y.hash64\n    h1 ^ (h2 * 0x9e3779b97f4a7c15_u64)\n  end\nend\n\nimpl Printable for Point\n  pub def to_s -> String\n    \"#{@label}(#{@x}, #{@y})\"\n  end\nend\n\nimpl Default for Point\n  pub def default -> Self\n    Point.new(x: 0, y: 0, label: \"origin\".to_string)\n  end\nend\n\nimpl Clone for Point\n  pub def clone -> Self\n    Point.new(x: @x, y: @y, label: @label.clone)\n  end\nend\n\nimpl Drop for Point\n  def drop!\n    # Deterministic RAII destructor on lexical scope exit\n  end\nend\n\ndef main\n  p1 = Point.new(x: 3, y: 4, label: \"A\".to_string)\n  p2 = Point.new(x: 1, y: 2, label: \"B\".to_string)\n  p0 = p1.default\n\n  # 1. `Map[K: Hashable + Equatable, V]` and `Set[T: Hashable + Equatable]`\n  sensors = Map[Point, String].new\n  sensors.set!(p1.clone, \"north-sensor\".to_string)\n  sensors.set!(p2.clone, \"south-sensor\".to_string)\n\n  unique = Set[Point].new\n  unique.add!(p1.clone)\n  unique.add!(p2.clone)\n\n  # 2. `algo.sort![T: Comparable]` and `BinaryHeap[T: Comparable]`\n  list = [p1.clone, p2.clone, p0.clone]\n  algo.sort!(mut list)\n\n  heap = BinaryHeap[Point].new\n  heap.push!(p1.clone)\n  heap.push!(p2.clone)\n\n  # 3. `Printable` via `to_s` and `print_printable`\n  puts \"Min=#{list[0].to_s}, unique=#{unique.size}, heap=#{heap.size}\"\nend"
          },
          {
            type: "p",
            text: "The exact same principle applies to `std.io`'s I/O traits (`Reader`, `Writer`, `Seeker`) and the `Error` trait from `std.prelude`/`std.error`. Any stream — whether an on-disk `File`, a `TcpStream`, an encrypted `TlsStream`, or an in-memory `Cursor` — plugs seamlessly into `BufReader[R: Reader]`, `BufWriter[W: Writer]`, and `io.copy![R: Reader, W: Writer]`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "io_traits_and_error.dm",
            code: "module IoTraitsDemo\nimport std.prelude\nimport std.io\nimport std.error\n\n# Custom domain error implementing `Error` + `Printable`\nstruct ProtocolError\n  code_num: Int64\n  detail: String\nend\n\nimpl Error for ProtocolError\n  pub def message -> StrView = @detail\n  pub def code -> Int64 = @code_num\nend\n\nimpl Printable for ProtocolError\n  pub def to_s -> String = \"ProtocolError(#{@code_num}): #{@detail}\"\nend\n\ndef copy_and_read -> Result[String, IoError]\n  source = Cursor.from_str(\"line 1\\nline 2\\nline 3\\n\")\n  dest   = Cursor.new\n\n  # Generic algorithm `io.copy![R: Reader, W: Writer]` (monomorphized, 0 vtable)\n  _ = try io.copy!(mut source, mut dest)\n\n  # `Seeker` trait: rewind cursor back to byte 0\n  _ = try dest.seek!(SeekFrom::Start(0))\n\n  # Generic adapter `BufReader[Cursor]` (requires `R: Reader`)\n  reader = BufReader[Cursor].new(take dest)\n  first  = try reader.read_line!\n  Ok(first ?? \"<empty>\".to_string)\nend\n\ndef main\n  match copy_and_read\n  when Ok(line) then puts \"First line: #{line}\"\n  when Err(err) then puts \"Failure [#{err.code}]: #{err.message} (#{err.to_s})\"\n  end\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Automatic RAII flushing in `BufWriter[W: Writer]`",
            text: "`BufWriter[W]` implements both `Writer` and `impl[W: Writer] Drop for BufWriter[W]`: if you leave a function early via `return` or `try`, its `drop!` destructor flushes all buffered bytes before freeing the buffer."
          }
        ]
      },
      {
        id: "genericos-monomorfizados",
        title: "Generics in Depth, Compound Bounds, and `const` Generics",
        blocks: [
          {
            type: "p",
            text: "Functions, structs, enums, traits, and `impl` blocks accept type parameters inside square brackets (`[T]`, `[A, B]`). When compiling to LLVM IR, Demantoid **monomorphizes** each concrete instantiation on demand: the generated code matches a hand-specialized version, with **zero indirection and zero boxing**, unlocking full inlining and auto-vectorization."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Single and compound bounds:** constrain a type parameter with one or more traits joined by `+`, such as `[T: Comparable]` or `[K: Hashable + Equatable + Printable]`.",
              "**Inference and explicit instantiation:** types are usually inferred from arguments (`clamp_val(10, 0, 5)`), but when you want to pin a type explicitly (or it appears only in the return position), write `identity[Int64](42)` or `m.id[UInt8](x)`.",
              "**Generic `impl[...]` blocks:** type parameters and bounds are declared right after `impl`, e.g., `impl[K: Hashable + Equatable, V] Cache[K, V]`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "generics_deep_dive.dm",
            code: "import std.prelude\nimport std.col.map\n\n# 1. Unbounded generic function (inferred or explicitly instantiated)\ndef identity[T](x: T) -> T = x\n\n# 2. Generic function with a `Comparable` bound\ndef clamp_val[T: Comparable](val: T, lo: T, hi: T) -> T\n  if val.compare(lo) < 0\n    lo\n  elsif val.compare(hi) > 0\n    hi\n  else\n    val\n  end\nend\n\n# 3. Generic in-place swap respecting MVS `mut` exclusivity\ndef swap![T](mut a: T, mut b: T)\n  a, b = b, a\nend\n\n# 4. Generic structs with compound bounds and `impl[...]` blocks\nstruct Pair[A, B]\n  first: A\n  second: B\nend\n\nimpl[A, B] Pair[A, B]\n  pub def of(take a: A, take b: B) -> Pair[A, B]\n    Pair[A, B].new(first: take a, second: take b)\n  end\nend\n\nstruct Cache[K: Hashable + Equatable, V]\n  entries: Map[K, V]\n  max_items: Int64\nend\n\nimpl[K: Hashable + Equatable, V] Cache[K, V]\n  pub def with_limit(limit: Int64) -> Cache[K, V]\n    Cache[K, V].new(entries: Map[K, V].with_capacity(limit), max_items: limit)\n  end\n\n  pub def put!(k: K, v: V) -> Bool\n    return false if @entries.size >= @max_items && !@entries.has?(k)\n    @entries.set!(k, v)\n    true\n  end\nend\n\ndef demo_generics\n  # Explicit instantiation with `[Type]`\n  n = identity[Int64](42)\n  b = identity[UInt8](7_u8)\n  c = clamp_val(150, 0, 100)\n\n  x = 10\n  y = 20\n  swap!(mut x, mut y)  # x == 20, y == 10\n\n  pair  = Pair[String, Int64].of(take \"port\".to_string, take 8080)\n  cache = Cache[String, Int64].with_limit(64)\n  _ = cache.put!(pair.first.clone, pair.second)\n  puts \"n=#{n} b=#{b} c=#{c} x=#{x} y=#{y}\"\nend"
          },
          {
            type: "p",
            text: "Beyond type parameters, Demantoid supports **`const` generics** (`const N: Size`) to parameterize sizes directly in the type, perform compile-time constant arithmetic inside type expressions (`FixedArray[UInt8, BLOCK_SIZE * CAPACITY]`), and combine those constants with `invariant` clauses proven by `dm verify` (see [Ch. 6](#guide/verificacion-formal)):"
          },
          {
            type: "code",
            lang: "dm",
            title: "const_generics_ringbuf.dm",
            code: "# Static stack/BSS ring buffer: 0 heap, `T: Copy` + `const N: Size`\nstruct FixedRingBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  head: Size\n  len: Size\n\n  # The formal verifier treats `N` as a symbolic constant in every method\n  invariant N > 0 && N <= 65_536\n  invariant @head < N\n  invariant @len <= N\nend\n\n# Arithmetic on `const` generics directly inside the memory layout\nstruct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]\n  storage: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant BLOCK_SIZE > 0 && CAPACITY > 0\n  invariant @free_count <= CAPACITY\nend"
          },
          {
            type: "callout",
            kind: "verified",
            title: "`const` generics + `invariant` = zero bounds checks on bare metal",
            text: "In `examples/04_baremetal_uart_ringbuf.dm`, `FixedRingBuf[UInt8, 256]` formally proves 16/16 theorems (`@head < N`, `tail < N`, `@len <= N`), allowing LLVM to eliminate bounds checks on `@data[tail]` with zero heap allocation (`no_alloc`)."
          }
        ]
      },
      {
        id: "errores-traits-genericos",
        title: "What Happens on a Missing Trait Bound, Missing Method, or Type Conflict?",
        blocks: [
          {
            type: "p",
            text: "All generic constraints and trait obligations are verified statically by `dm check` **before** emitting LLVM IR. If you pass conflicting types for the same parameter `T`, omit a required trait (`Comparable`, `Hashable`, `Equatable`), or forget a mandatory trait method, the compiler pinpoints the exact line and column:"
          },
          {
            type: "compare",
            leftTitle: "generic_trait_errors.dm (invalid)",
            leftLang: "dm",
            leftCode: "import std.prelude\n\nstruct NoTraits\n  x: Int64\nend\n\n# 1) Missing required method `compare`\nimpl Comparable for NoTraits\nend\n\ndef same[T](a: T, b: T) -> T = a\n\ndef insert[K: Hashable + Equatable](k: K) -> UInt64\n  k.hash64\nend\n\ndef main\n  s = NoTraits.new(x: 7)\n  # 2) Type conflict for the same generic parameter `T`\n  _ = same(1, \"hello\")\n  # 3) `NoTraits` implements neither `Hashable` nor `Equatable`\n  _ = insert(s)\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check generic_trait_errors.dm\nerror: `impl Comparable for NoTraits` is missing required method `compare`\n  --> generic_trait_errors.dm:8:1\n   |\n  8| impl Comparable for NoTraits\n   | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^\nerror: type mismatch for generic parameter `T` in call to `same`: inferred `Int64` and `String`\n  --> generic_trait_errors.dm:20:15\n   |\n 20|   _ = same(1, \"hello\")\n   |               ^^^^^^^\nerror: type mismatch for argument `b` in call to `same`: expected `Int64`, found `String`\n  --> generic_trait_errors.dm:20:15\n   |\n 20|   _ = same(1, \"hello\")\n   |               ^^^^^^^\nerror: type `NoTraits` does not satisfy trait bound `Hashable` for generic parameter `K` in call to `insert`\n  --> generic_trait_errors.dm:22:7\n   |\n 22|   _ = insert(s)\n   |       ^^^^^^^^^\nerror: type `NoTraits` does not satisfy trait bound `Equatable` for generic parameter `K` in call to `insert`\n  --> generic_trait_errors.dm:22:7\n   |\n 22|   _ = insert(s)\n   |       ^^^^^^^^^"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Semantic contract between `Equatable`, `Hashable`, and `Comparable`",
            text: "The compiler enforces that trait implementations exist, but you remain responsible for their mathematical consistency: whenever `a.equals?(b)` is `true`, `a.hash64 == b.hash64` **must** hold (hashing different fields than `equals?` causes `Map`/`Set` lookups to miss keys). Likewise, `compare` must be antisymmetric and transitive for `algo.sort!` and `BinaryHeap`."
          }
        ]
      },
      {
        id: "iterator-y-enumerable",
        title: "`Iterator[T]` and `Enumerable[T]`: Zero-GC Inlined `yield` and Lazy Adapters",
        blocks: [
          {
            type: "p",
            text: "Directly inspired by Ruby yet engineered for GC-free native compilation, `std.col.iter` splits iteration into two complementary traits: **`Iterator[T]`** (pull model via `def next! -> Option[T]`) and **`Enumerable[T]`** (push model via `def each` with `yield`). The compiler expands `yield` **inline at compile time**: no heap closures exist, outer local variables can be mutated freely, and `break`, `next`, `return`, and `try` inside blocks honor `defer` and `Drop`."
          },
          {
            type: "p",
            text: "By implementing just `def each`, your type automatically inherits all **19 default methods** of `Enumerable[T]`:"
          },
          {
            type: "table",
            caption: "All 19 default methods of `Enumerable[T]` in `std/col/iter.dm`",
            headers: ["Method", "Exact signature", "What it does"],
            rows: [
              ["`each_with_index`", "`def each_with_index` (`yield(x, i)`)", "Iterates yielding each element alongside its 0-based `Int64` index."],
              ["`to_a`", "`def to_a -> Array[T]`", "Materializes the entire sequence into an `Array[T]`."],
              ["`first`", "`def first -> Option[T]`", "Returns `Some(x)` for the first element (short-circuits on step 1) or `None`."],
              ["`map[U]`", "`def map[U] -> Array[U]`", "Transforms each element with `yield(x)` into a new `Array[U]`."],
              ["`select`", "`def select -> Array[T]`", "Filters, keeping elements where `yield(x)` is `true`."],
              ["`reject`", "`def reject -> Array[T]`", "Inverse of `select`: discards elements where `yield(x)` is `true`."],
              ["`reduce[A]`", "`def reduce[A](init: A) -> A`", "Folds the sequence accumulating `acc = yield(acc, x)` starting from `init`."],
              ["`inject[A]`", "`def inject[A](init: A) -> A`", "Idiomatic Ruby-style alias for `reduce[A](init)`."],
              ["`find`", "`def find -> Option[T]`", "Returns the first element for which `yield(x)` is `true`, exiting early."],
              ["`any?`", "`def any? -> Bool`", "Returns `true` as soon as any element satisfies `yield(x)` (short-circuit)."],
              ["`all?`", "`def all? -> Bool`", "Returns `true` only if every element satisfies `yield(x)`."],
              ["`none?`", "`def none? -> Bool`", "Returns `true` if no element satisfies `yield(x)`."],
              ["`count`", "`def count -> Int64`", "Counts the total number of traversed elements."],
              ["`count_if`", "`def count_if -> Int64`", "Counts how many elements satisfy the `yield(x)` predicate."],
              ["`take`", "`def take(n: Int64) -> Array[T]`", "Collects at most the first `n` elements (stops early via `break`)."],
              ["`drop`", "`def drop(n: Int64) -> Array[T]`", "Skips the first `n` elements and returns the remainder."],
              ["`flat_map[U]`", "`def flat_map[U] -> Array[U]`", "Applies `yield(x)` (a sequence) and flattens all results into `Array[U]`."],
              ["`min_by[K: Comparable]`", "`def min_by[K: Comparable] -> Option[T]`", "Returns the element with the smallest key `k = yield(x)` under `Comparable`."],
              ["`max_by[K: Comparable]`", "`def max_by[K: Comparable] -> Option[T]`", "Returns the element with the largest key `k = yield(x)` under `Comparable`."]
            ]
          },
          {
            type: "p",
            text: "When you want to chain stages **without allocating intermediate `Array`s**, `std.col.iter` provides lazy zero-allocation adapters that implement both `Iterator` and `Enumerable`:"
          },
          {
            type: "table",
            caption: "Base iterators and zero-alloc lazy adapters in `std.col.iter`",
            headers: ["Type", "Constructor / Method", "Description"],
            rows: [
              ["`RangeIter`", "`iter.range_iter(a, b)` / `range_iter_step(a, b, s)`", "Half-open integer range `[a, b)` with a positive or negative step."],
              ["`ArrayIter[T]`", "`iter.array_iter(arr)`", "Iterator with `next!`, `peek`, `remaining`, and `reset!`."],
              ["`TakeIter[I, T]`", "`it.take_iter(n)` / `iter.take_iter(it, n)`", "Yields at most `n` elements without copying the rest."],
              ["`DropIter[I, T]`", "`it.drop_iter(n)` / `iter.drop_iter(it, n)`", "Lazily skips the first `n` elements."],
              ["`StepByIter[I, T]`", "`it.step_by(s)` / `iter.step_by_iter(it, s)`", "Yields 1 out of every `s` elements."],
              ["`ZipIter[A, B, IA, IB]`", "`iter.zip_iter(ia, ib)`", "Pairs two iterators into `(A, B)` tuples until either runs out."],
              ["`EnumerateIter[I, T]`", "`it.enumerate` / `iter.enumerate_iter(it)`", "Yields `(index, value)` pairs of type `(Int64, T)`."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "fibonacci_enumerable.dm",
            code: "module CustomIterDemo\nimport std.prelude\nimport std.col.iter\n\nstruct FibonacciIter\n  a: Int64\n  b: Int64\n  remaining: Int64\nend\n\nimpl FibonacciIter\n  pub def take_n(n: Int64) -> FibonacciIter\n    FibonacciIter.new(a: 0, b: 1, remaining: n)\n  end\n\n  pub def next! -> Option[Int64]\n    return None if @remaining <= 0\n    val = @a\n    nxt = @a + @b\n    @a = @b\n    @b = nxt\n    @remaining -= 1\n    Some(val)\n  end\nend\n\nimpl Iterator[Int64] for FibonacciIter\nend\n\nimpl Enumerable[Int64] for FibonacciIter\n  pub def each\n    while true\n      if v = next!\n        yield v\n      else\n        break\n      end\n    end\n  end\nend\n\ndef main\n  # 1. Our iterator inherits all 19 default methods from `Enumerable[Int64]`\n  evens = FibonacciIter.take_n(12).select { |x| x % 2 == 0 }\n  total = FibonacciIter.take_n(10).reduce(0) { |acc, x| acc + x }\n  max_v = FibonacciIter.take_n(8).max_by { |x| x }\n\n  # 2. Zero-alloc lazy chaining using adapters from `std.col.iter`\n  r = iter.range_iter(1, 100)\n  sample  = r.drop_iter(10).step_by(3).take_iter(5)\n  squares = sample.map { it * it }\n\n  puts \"evens=#{evens.size} total=#{total} max=#{max_v ?? 0} squares=#{squares.size}\"\nend"
          }
        ]
      },
      {
        id: "composicion-sin-herencia",
        title: "Pure Composition (Zero Inheritance) and Dynamic Dispatch (`via`, `delegate`, `any`)",
        blocks: [
          {
            type: "p",
            text: "Demantoid **forbids class inheritance** to eliminate fragile hierarchies, the diamond problem, and hidden virtual-table overhead on every call. Instead, it provides four orthogonal composition mechanisms — three with **zero runtime cost** and one explicit dynamic option (`any Trait`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "composition_and_dispatch.dm",
            code: "trait Drawable\n  def draw(mut canvas: Canvas)\n  # A method returning `Self` is static-only, yet does NOT block using `any Drawable` for `draw`!\n  def clone_self -> Self\nend\n\ntrait Clickable\n  def hit_test?(x: Int32, y: Int32) -> Bool\n  def on_click!\nend\n\n# Compound trait alias\ntrait InteractiveWidget = Drawable + Clickable\n\ntrait Timestamped\n  def created_at -> Timestamp\n  def touch!\nend\n\nstruct AuditInfo\n  created_at: Timestamp\n  updated_at: Timestamp\nend\n\nimpl Timestamped for AuditInfo\n  def created_at -> Timestamp = @created_at\n  def touch! = (@updated_at = Clock.now)\nend\n\nstruct Button\n  label: String\n  x: Int32\n  y: Int32\n  audit: AuditInfo\n  logger: Logger\nend\n\n# 1. Delegate an entire trait to an inner field in 1 line (zero inheritance)\nimpl Timestamped for Button via @audit\n\nimpl Button\n  # 2. Delegate specific methods to `@logger`\n  delegate :info, :warn to: @logger\nend\n\n# 3. Closed sum with no vtable and no heap: compiler generates a static `match`\nenum UiElement = Button | Label\nimpl Drawable for UiElement via variants\n\n# 4. Static polymorphism by default (monomorphized)\ndef render_one(item: Drawable, mut canvas: Canvas)\n  item.draw(mut canvas)\nend\n\n# 5. Explicit dynamic polymorphism (`any Trait`) for open heterogeneous collections\ndef build_plugins(btn: Button, lbl: Label) -> Array[any Drawable]\n  [take btn, take lbl]\nend"
          },
          {
            type: "table",
            caption: "Decision guide: which form of polymorphism should you choose?",
            headers: ["Mechanism", "Runtime cost", "Primary advantage", "When to choose it"],
            rows: [
              ["`def f[T: Trait](x: T)` / `x: Trait`", "**0** (monomorphized + inlined)", "Maximum speed and full LLVM optimization.", "Default choice for 90% of code."],
              ["`impl Trait for S via @field`", "**0** (static forwarding)", "Reuses state and behavior without inheritance.", "Composing auditing, metrics, readers/writers."],
              ["`delegate :m1, :m2 to: @field`", "**0** (static forwarding)", "Exposes selected methods of an internal component.", "Facades, logging wrappers, or configuration."],
              ["`enum E = A | B` + `impl T for E via variants`", "**0 heap, 0 vtable**", "Known stack size, exhaustive `match`, fully optimizable.", "Closed set of variants (ASTs, UI nodes, packets)."],
              ["`any Trait` / `Array[any Trait]`", "Dynamic dispatch", "Open collections compiled independently.", "External plugins or runtime-extensible registries."]
            ]
          }
        ]
      },
      {
        id: "extend-lexico",
        title: "Lexical Extensions with `extend` and `using` (Zero-Cost Expressive Units)",
        blocks: [
          {
            type: "p",
            text: "Unlike global Ruby monkey-patching (which mutates the entire program and causes unpredictable collisions), `extend Type` in Demantoid is **100% static and lexically scoped**: extended methods exist only inside the defining module or where explicitly activated via `import` or `using`. The standard library leverages this to make durations and memory sizes crystal clear:"
          },
          {
            type: "table",
            caption: "Lexical extensions included in the standard library",
            headers: ["Module", "Extended type", "Available methods", "Return type", "`no_alloc`"],
            rows: [
              [
                "`std.os.time`",
                "`Int64`",
                "`.ns`, `.us`, `.ms`, `.sec`, `.seconds`, `.min`, `.minutes`, `.hour`, `.hours`, `.day`, `.days`",
                "`Duration`",
                "No *(uses clock/formatting)*"
              ],
              [
                "`std.core.mem`",
                "`Int64` and `UInt64`",
                "`.kb`, `.mb`, `.gb`",
                "`Int64` / `UInt64` *(bytes)*",
                "**Yes (100% `no_alloc`)**"
              ]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "custom_extend.dm",
            code: "module ExtendDemo\nimport std.os.time\nimport std.core.mem\n\n# Define your own safe, scoped extensions inside a module\nmodule ExtraUnits\n  extend Int64\n    pub def percent_of(total: Int64) -> Int64 = (total * self) / 100\n    pub def clamped(lo: Int64, hi: Int64) -> Int64\n      if self < lo then lo elsif self > hi then hi else self end\n    end\n  end\n\n  extend StrView\n    pub def blank? -> Bool = self.trim.empty?\n  end\nend\n\n# Activate the extensions only within this lexical scope\nusing ExtraUnits\n\ndef main\n  # From `std.os.time` (`extend Int64 -> Duration`)\n  latency   = 500.ns\n  jitter    = 25.us\n  backoff   = 250.ms\n  timeout   = 5.seconds\n  window    = 10.minutes\n  session   = 2.hours\n  retention = 7.days\n\n  # From `std.core.mem` (100% `no_alloc`)\n  stack_buf = 64.kb\n  max_body  = 16.mb\n  quota     = 2_u64.gb\n\n  # Custom extensions from `ExtraUnits`\n  tax   = 21.percent_of(1_000)     # => 210\n  level = 150.clamped(0, 100)      # => 100\n  empty = (\"   \").blank?           # => true\n\n  puts \"timeout=#{timeout.humanize} (#{latency.as_ns}ns/#{jitter.as_us}us/#{backoff.as_ms}ms)\"\n  puts \"window=#{window.as_secs}s session=#{session.as_secs}s retention=#{retention.as_secs}s\"\n  puts \"mem=#{stack_buf}/#{max_body}/#{quota} tax=#{tax} level=#{level} empty=#{empty}\"\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Which pair of traits must a key `K` implement for use in `Map[K, V]`, `Set[K]`, or `LruCache[K, V]`, and why cannot `Float64` be a key?",
        options: [
          "`Comparable + Printable`; `Float64` does not implement `Printable`",
          "`Hashable + Equatable`; `Float64` intentionally omits `Hashable` due to IEEE 754 `NaN` and `-0.0` semantics",
          "`Copy + Default`; `Float64` is not `Copy`",
          "`Clone + Drop`; `Float64` has no destructor"
        ],
        answerIndex: 1,
        explanation:
          "`Map`, `Set`, and `LruCache` require `K: Hashable + Equatable` (`hash64 -> UInt64` and `equals?(other: Self) -> Bool`). `Float64` omits `Hashable` because `NaN != NaN` would break the core hash-table invariant."
      },
      {
        question: "What is the only method you must implement in `impl Enumerable[T]` to inherit all 19 default methods (`map`, `select`, `reduce`, `min_by`, etc.) with zero heap closure allocations?",
        options: [
          "`def next! -> Option[T]`",
          "`def each` yielding elements via `yield` (inlined by the compiler)",
          "`def to_a -> Array[T]`",
          "`def clone -> Self`"
        ],
        answerIndex: 1,
        explanation:
          "`Enumerable[T]` builds all 19 default methods on top of `def each` using `yield`, which the compiler expands inline without heap-allocating closures."
      },
      {
        question: "If you have a CLOSED set of node types (`enum UiElement = Button | Label`) and want polymorphism with no vtable and no heap allocation, which syntax should you use?",
        options: [
          "`Array[any Drawable]`",
          "`class UiElement < Drawable`",
          "`impl Drawable for UiElement via variants`",
          "`extend Drawable`"
        ],
        answerIndex: 2,
        explanation:
          "`impl Drawable for UiElement via variants` generates exhaustive static dispatch over the `enum` variants with 0 heap and 0 vtable. Reserve `any Trait` for open collections or plugins."
      },
      {
        question: "Which statement about `extend` in Demantoid is correct?",
        options: [
          "It modifies the type globally across the whole application like Ruby monkey-patching",
          "It can only be used on user-defined structs, never on `Int64` or `StrView`",
          "It is 100% static and lexically scoped (requiring `import` or `using`), and `std.core.mem` provides `no_alloc`-compatible `.kb`/`.mb`/`.gb` extensions",
          "It creates a runtime vtable for every call to `.seconds` or `.kb`"
        ],
        answerIndex: 2,
        explanation:
          "`extend` adds statically resolved zero-cost methods strictly within scopes that import the module or declare `using`. Both `std.os.time` (`.ms`, `.seconds`, `.hours`) and `std.core.mem` (`.kb`, `.mb`, `.gb` in `no_alloc`) use this mechanism."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 5: 5-LAYER MEMORY SAFETY (MVS + RAII + CONCURRENCY + NO_ALLOC)
  // ===========================================================================
  {
    slug: "memoria-mvs-no-alloc",
    part: "tipos-memoria",
    number: 5,
    title: "5-Layer Memory Safety: MVS, RAII, Views, Regions, Pools, Concurrency, and `no_alloc`",
    shortTitle: "MVS Memory & no_alloc",
    level: "Intermediate",
    readMinutes: 20,
    summary:
      "How Demantoid guarantees complete memory safety and data-race freedom without a Garbage Collector and without `<'a>` lifetime annotations: the 5 layers of Mutable Value Semantics (ownership/RAII, second-class views, lexical regions, generational pools, and structured concurrency), plus bare-metal `no_alloc` mode and all 6 supported architectures.",
    badges: ["5-Layer MVS", "RAII Drop", "2nd-Class Views", "task_scope", "no_alloc"],
    sections: [
      {
        id: "por-que-mvs",
        title: "Why Demantoid Avoids Both Garbage Collection and `<'a>` Lifetimes",
        blocks: [
          {
            type: "p",
            text: "Historically, systems languages forced an uncomfortable three-way trade-off: manual memory management prone to use-after-free (C/C++), a Garbage Collector with pauses and RAM overhead (Go/Java/Ruby), or a borrow checker with `<'a>` lifetime annotations that infect structs, traits, and generic signatures (Rust). Demantoid adopts a fourth path grounded in modern type theory: **5-Layer *Mutable Value Semantics* (MVS)**."
          },
          {
            type: "p",
            text: "The core idea is radically simple: **persistent values (`struct`, `Array`, `Map`, `Pool`) always own their data**, **mutations are exclusive (`mut`) with no aliasing**, and **borrowed views (`StrView`, `Bytes`, `view struct`) are second-class** (they can never be stored inside a persistent `struct` or escape the scope of their source). Those three local rules eliminate `<'a>` annotations completely while ensuring every resource is deterministically freed on scope exit."
          },
          {
            type: "table",
            caption: "5-layer memory safety architecture + `no_alloc`",
            headers: ["Layer", "Primitives", "Problem solved", "Runtime cost", "What it eliminates"],
            rows: [
              [
                "**Layer 1 · Ownership + RAII**",
                "`x: T`, `mut x: T`, `take x: T`, `uses(@f)`, `impl Drop`, `defer`",
                "Deterministic lifecycle of memory, files, sockets, and locks.",
                "**0** *(direct LIFO destruction)*",
                "Leaks, double-free, use-after-move, and mutable aliasing."
              ],
              [
                "**Layer 2 · 2nd-Class Views**",
                "`StrView`, `Bytes`, `view struct`, `view def`",
                "Zero-copy parsing and slicing over buffers and strings without cloning.",
                "**0** *(16B/8B in registers)*",
                "Dangling pointers and `<'a>` annotations on structs/signatures."
              ],
              [
                "**Layer 3 · Lexical Regions**",
                "`region do |arena| ... end`",
                "Phase-scoped scratch allocations (HTTP request, render frame, AST).",
                "O(1) bump + O(1) bulk free",
                "Heap fragmentation and thousands of individual `free()` calls."
              ],
              [
                "**Layer 4 · Generational Pools**",
                "`Pool[T]` + `Handle[T]` *(8B, `Copy`)*",
                "Cyclic graphs, trees with parent pointers, and UI scene graphs.",
                "Cache-contiguous + generation check",
                "`Rc<RefCell<T>>`, reference cycles, and ABA bugs."
              ],
              [
                "**Layer 5 · Structured Concurrency**",
                "`task_scope`, `Channel[T]`, `Mutex`, `Locked[T]`, `OnceCell[T]`, `AtomicI64`, `PollSet`",
                "True multi-core OS-thread parallelism (`pthreads`) and event reactors.",
                "Native OS threads + C11 atomics",
                "Orphaned threads and data races on local variables."
              ],
              [
                "**Bare-Metal Mode**",
                "`no_alloc`, `FixedArray[T, N]`, `std.core.*`",
                "Kernels, MMIO drivers, embedded firmware, IRQs, and Wasm32.",
                "**0 heap** *(100% stack/static)*",
                "Any hidden `malloc`/`free` call at compile time."
              ]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Multiplier effect on formal verification and LLVM 23",
            text: "Because MVS guarantees at compile time that two `mut` parameters never alias the same memory, the formal verifier ([Ch. 6](#guide/verificacion-formal)) translates mutations into pure functional logic without separation logic, and the compiler ([Ch. 7](#guide/optimizacion-llvm)) emits `noalias`, `readonly`, and `nonnull dereferenceable` directly to LLVM 23 to unlock automatic SIMD vectorization."
          }
        ]
      },
      {
        id: "capa1-propiedad-raii",
        title: "Layer 1: Value Ownership, `mut` Exclusivity, `take`, `uses`, and RAII",
        blocks: [
          {
            type: "p",
            text: "Every non-`Copy` value (`String`, `Array[T]`, `Map[K, V]`, `Pool[T]`, `File`, or your own `struct`) has exactly one owner. When passing it to a function or method, the parameter mode makes intent explicit both in the signature and at the call site:"
          },
          {
            type: "table",
            caption: "The 4 parameter passing modes in MVS",
            headers: ["Mode", "Syntax", "Semantics", "Compiler guarantee (`dm check`)"],
            rows: [
              ["**Immutable borrow** *(default)*", "`def read(x: T)`", "Read-only access for the call duration; **0 copies, 0 moves**.", "You cannot mutate `x` or transfer it with `take`."],
              ["**Exclusive mutable borrow**", "`def edit!(mut x: T)`", "Modifies `x` in-place; requires writing `mut` at the call site too.", "**MVS Rule 3:** forbids passing `mut a` twice or mixing `mut a` with another borrow of `a`."],
              ["**Ownership transfer**", "`def consume(take x: T)`", "Transfers ownership to the callee; requires explicit `take` at the call site.", "Forbids using `x` afterward in the caller (*0 use-after-move*) and ensures exactly 1 `drop!`."],
              ["**Partial field borrow**", "`def apply(uses(@cfg, mut @out))`", "Declares which receiver fields a method reads or mutates.", "Allows calling the method while mutably iterating a disjoint field (`@nodes.each_mut`)."]
            ]
          },
          {
            type: "p",
            text: "When any block (`if`, `while`, function) exits, all owned resources — both built-ins (`String`, `Array`, `Pool`) and structs implementing `Drop` — run their destructors in **reverse declaration order (LIFO)**. When you need one-off cleanup without defining a wrapper type, use `defer { ... }`: it also runs in LIFO order even on early `return` or `try` propagation."
          },
          {
            type: "code",
            lang: "dm",
            title: "layer1_raii_mvs_uses.dm",
            code: "struct Resource\n  id: Int64\n  name: String\nend\n\nimpl Drop for Resource\n  def drop!\n    puts \"  [drop!] releasing ##{@id} (#{@name})\"\n  end\nend\n\ndef consume(take r: Resource) -> Int64\n  puts \"  [consume] exclusive owner of ##{r.id}\"\n  r.id\n  # `r.drop!` runs here exactly once (zero double-drop)\nend\n\n# Partial field borrow (`uses(@scale)`): avoids conflicts while iterating another field\nstruct Scene\n  scale: Float64\n  values: Array[Float64]\nend\n\nimpl Scene\n  pub def scale_one(uses(@scale), mut v: Float64)\n    v = v * @scale\n  end\n\n  pub def scale_all!\n    i = 0\n    while i < @values.size.to_i64\n      val = @values[i]\n      scale_one(mut val) # disjoint from `@scale`\n      @values[i] = val\n      i += 1\n    end\n  end\nend\n\ndef demo_layer1\n  r1 = Resource.new(id: 1, name: \"outer\".to_string)\n  r2 = Resource.new(id: 2, name: \"moved\".to_string)\n  defer { puts \"  [defer] final LIFO cleanup\" }\n\n  if true\n    _a = Resource.new(id: 3, name: \"inner_a\".to_string)\n    _b = Resource.new(id: 4, name: \"inner_b\".to_string)\n    # On `if` exit: first `drop!` #4, then `drop!` #3\n  end\n\n  _ = consume(take r2) # #2 was already destroyed inside `consume`\n  puts \"r1 is still alive: ##{r1.id}\"\n  # On `demo_layer1` exit: `defer` runs, then `r1.drop!`\nend"
          },
          {
            type: "p",
            text: "**What happens if you violate `mut` exclusivity, use a value after `take`, or try to mutate a field declared read-only in `uses(...)`?** `dm check` rejects it immediately:"
          },
          {
            type: "compare",
            leftTitle: "mvs_layer1_errors.dm (invalid)",
            leftLang: "dm",
            leftCode: "struct Vault\n  name: String\n  balance: Int64\nend\n\nimpl Vault\n  # 1) `@balance` declared read-only in `uses(@balance)`\n  def inspect(uses(@balance))\n    @balance = 99\n  end\nend\n\ndef transfer!(mut a: Vault, mut b: Vault)\n  a.balance -= 10\n  b.balance += 10\nend\n\ndef consume(take v: Vault) -> Int64 = v.balance\n\ndef main\n  v1 = Vault.new(name: \"A\", balance: 100)\n  # 2) MVS Rule 3: mutable aliasing on `v1`\n  transfer!(mut v1, mut v1)\n  # 3) Use after ownership transfer via `take`\n  _ = consume(take v1)\n  puts v1.name\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check mvs_layer1_errors.dm\nerror: cannot mutate `@balance`: declared read-only in `uses(...)`; use `uses(mut @balance)`\n  --> mvs_layer1_errors.dm:9:5\n   |\n  9|     @balance = 99\n   |     ^^^^^^^^\nerror: cannot pass `mut v1` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> mvs_layer1_errors.dm:23:21\n   |\n 23|   transfer!(mut v1, mut v1)\n   |                     ^^^^^^\nerror: use of moved value `v1` (ownership was already transferred via `take`)\n  --> mvs_layer1_errors.dm:25:8\n   |\n 25|   puts v1.name\n   |        ^^"
          }
        ]
      },
      {
        id: "capa2-vistas-segunda-clase",
        title: "Layer 2: Second-Class Views (`StrView`, `Bytes`, `view struct`, `view def`) and Text ABI",
        blocks: [
          {
            type: "p",
            text: "Demantoid uses **2 core string types**: owned **`String`** (mutable under `mut` via COW + inline SSO) and borrowed second-class **`StrView`** (plus **`Bytes`** and FFI-only **`ffi.CStr`**). Understanding their ABI layout explains how the language achieves both high-level ergonomics and zero-copy performance — even across C FFI:"
          },
          {
            type: "table",
            caption: "Exact ABI layout of text types and byte views",
            headers: ["Type", "Size (64-bit / 32-bit)", "Ownership / `Copy`", "Internal details & optimizations"],
            rows: [
              [
                "`String`",
                "**24 B / 12 B**",
                "Exclusive owner (RAII `Drop`, mutable via `mut`)",
                "4-state tagged: **inline SSO** up to **23 B** (64-bit) / **11 B** (32-bit) with 0 `malloc` (even for interpolations `<= 23B`); `.rodata` Static; ARC Heap (O(1) `.clone`); Region; COW+SSO mutators (`String.new`, `String.with_capacity`, `<<`, `push!`, `push_str!`, `push_byte!`, `push_char!`, `clear!`, `reserve!`, `truncate!`); free `\\0` terminator (`String.as_cstr -> ffi.CStr`); auto-coerces to `StrView`."
              ],
              [
                "`StrView`",
                "**16 B / 8 B** `(ptr, len)`",
                "2nd-class view (`Copy`)",
                "Immutable UTF-8 slice with 0 allocations; `.byte_len`/`.len`/`.size -> Int64`; `s[i] -> UInt8`; `s[a...b]`/`.slice_bytes(a, b) -> StrView`; `.find`/`.rfind`/`.find_char`/`.rfind_char -> Option[Int64]`; `extend StrView` methods auto-dispatch on `String`; heterogeneous `Map[String, V]` lookup."
              ],
              [
                "`Bytes`",
                "**16 B / 8 B** `(ptr, len)`",
                "2nd-class view (`Copy`)",
                "Immutable slice of raw `UInt8` bytes; ideal for network parsers, cryptography, and `no_alloc` binary protocols."
              ],
              [
                "`ffi.CStr`",
                "**8 B / 4 B** `const char *`",
                "FFI pointer (`Copy`)",
                "Strictly for C FFI (`std.os.ffi`). Only `String.as_cstr -> ffi.CStr` exists (O(1), zero-alloc, guaranteed `\\0`); convert `StrView` via `.to_string.as_cstr`."
              ]
            ]
          },
          {
            type: "p",
            text: "To abolish `<'a>` annotations completely, the compiler enforces two strict rules on all views (`StrView`, `Bytes`, `view struct`):"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**MVS Rule 1 (no persistent views):** a normal (persistent) `struct` can **never** hold a field of type `StrView`, `Bytes`, or `view struct`, nor contain an `Array[StrView]` or `Pool[View]`. If you need an ephemeral stack-bound aggregate of views (such as a parse result), declare it as a **`view struct`**; if it must persist, store `String`, `Range[Size]` offsets, or `Handle[T]`.",
              "**MVS Rule 2 (no escaping local views):** a function or `view def` **may** return a view derived from one of its parameters (e.g., `raw.trim`), but can **never** return a view pointing into a local variable that will be dropped when the function returns."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "layer2_zero_copy_views.dm",
            code: "# `view struct`: lives only on the stack/registers; can hold `StrView` and `Bytes` with ZERO `<'a>`\nview struct LogLine\n  level: StrView\n  message: StrView\nend\n\n# Valid (Rule 2): the returned view derives from parameter `raw`, not a local\ndef parse_line(raw: StrView) -> LogLine?\n  level, msg = raw.split_once(':') or return nil\n  Some(LogLine.new(level: level.trim, message: msg.trim))\nend\n\n# Mutable `String`: builds in-place with inline SSO / COW and returns directly (no separate builder type)\ndef format_event(level: StrView, detail: StrView) -> String\n  mut out = String.with_capacity(64)\n  out << \"[\" << level << \"] \" << detail\n  out\nend\n\ndef demo_views\n  owned_line = \"WARN: elevated latency on node-3\".to_string\n  # Automatic `String -> StrView` coercion (0 copies)\n  if parsed = parse_line(owned_line)\n    out = format_event(parsed.level, parsed.message)\n    puts out\n  end\nend"
          },
          {
            type: "compare",
            leftTitle: "views_violated.dm (invalid)",
            leftLang: "dm",
            leftCode: "# Rule 1 violation: persistent `struct` storing `StrView`\nstruct InvalidUser\n  name: StrView\n  age: Int64\nend\n\n# Rule 2 violation: escaping a view of a local variable\ndef escape_view -> StrView\n  mut local = String.new\n  local.push!(\"temporary\")\n  local[0...4]  # `local` is freed on return -> dangling view!\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check views_violated.dm\nerror: persistent struct `InvalidUser` cannot store second-class view field `name` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `InvalidUser` as `view struct`\n  --> views_violated.dm:3:3\n   |\n  3|   name: StrView\n   |   ^^^^^^^^^^^^^\nerror: cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter\n  --> views_violated.dm:11:3\n   |\n 11|   local[0...4]\n   |   ^^^^^^^^^^^^"
          }
        ]
      },
      {
        id: "capa3-regiones",
        title: "Layer 3: Lexical Regions (`region do |arena| ... end`)",
        blocks: [
          {
            type: "p",
            text: "Many programs operate in **well-bounded phases**: serving an HTTP request, rendering a frame, compiling a module, or parsing a batch of messages. Allocating and freeing hundreds of small objects individually in the global system allocator fragments memory and wastes cycles. **Layer 3** provides lexical bump arenas via `region do |arena| ... end`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**O(1) allocation:** `arena.alloc_string(...)` advances a contiguous linear pointer (excellent L1/L2 cache locality).",
              "**Instant telemetry:** `arena.used` reports how many bytes the region has consumed at any point.",
              "**O(1) bulk reclamation:** upon reaching the `end` of the `region` block (or exiting via `return`/`try`), the entire arena is reclaimed in one shot without traversing individual objects or pausing any thread."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "layer3_phase_region.dm",
            code: "def handle_request(id: Int64, route: StrView) -> Int64\n  phase_bytes: UInt64 = 0_u64\n\n  region do |arena|\n    # Scratch memory grouped for the full lifetime of the request\n    tag    = arena.alloc_string(\"req-#{id}:#{route}\")\n    header = arena.alloc_string(\"X-Trace: #{tag}\")\n    phase_bytes = arena.used\n    puts \"[region] #{header} (arena.used=#{phase_bytes}B)\"\n  end # <- The entire arena is deterministically freed here in O(1)\n\n  phase_bytes.to_i64\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Need a heap-free bump arena in `no_alloc` mode?",
            text: "For bare-metal code where even `region` is forbidden, `std.core.mem` provides `BumpArena256` (backed by a stack `FixedArray[UInt8, 256]`) with verified alignment `alloc_aligned!` and cryptographic wiping `reset_secure!`."
          }
        ]
      },
      {
        id: "capa4-pools-generacionales",
        title: "Layer 4: Generational Pools (`Pool[T]` + `Handle[T]`) for Graphs and Trees",
        blocks: [
          {
            type: "p",
            text: "Layer 1's tree-shaped ownership handles the vast majority of data structures, but **cannot** on its own represent cyclic directed graphs, doubly linked lists, or UI trees where every child needs a parent link. Instead of introducing `Rc<RefCell<T>>` (slow and prone to reference-cycle leaks) or a GC, Demantoid builds **`Pool[T]` and `Handle[T]`** directly into the language:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Contiguous storage:** `Pool[T]` stores all nodes in a contiguous array with a slot free-list and automatic RAII cleanup on scope exit.",
              "**8-byte generational handles (`Copy`):** every `Handle[T]` packs `(index: UInt32, generation: UInt32)`. Removing a node with `pool.remove!(h)` increments its slot's generation counter.",
              "**Safe stale-handle detection (zero ABA):** if another node retains an old `Handle[T]` to a deleted node, `pool.contains?(h)` immediately returns `false` even after that slot has been reused for a new node."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "layer4_graph_pool.dm",
            code: "struct GraphNode\n  label: String\n  neighbors: Array[Handle[GraphNode]]\nend\n\ndef demo_cyclic_graph\n  graph = Pool[GraphNode].new\n\n  # Insert nodes in O(1) and get 8-byte `Copy` handles\n  api  = graph.insert!(GraphNode.new(label: \"API\".to_string, neighbors: []))\n  auth = graph.insert!(GraphNode.new(label: \"Auth\".to_string, neighbors: []))\n  db   = graph.insert!(GraphNode.new(label: \"DB\".to_string, neighbors: []))\n\n  # Cyclic graph: API -> Auth -> DB -> API (0 memory cycles, 0 `<'a>`)\n  graph[api].neighbors.push!(auth)\n  graph[auth].neighbors.push!(db)\n  graph[db].neighbors.push!(api)\n\n  # O(1) removal of `auth`: its generation is invalidated immediately\n  graph.remove!(auth)\n\n  # Walk outgoing edges of `api`, safely filtering stale handles\n  for h in graph[api].neighbors\n    if graph.contains?(h)\n      puts \"Live neighbor: #{graph[h].label}\"\n    else\n      puts \"Stale edge safely detected (invalidated handle)\"\n    end\n  end\n  # On exit from `demo_cyclic_graph`, `graph` frees all nodes and their Strings via RAII\nend"
          }
        ]
      },
      {
        id: "capa5-concurrencia-sincronizacion",
        title: "Layer 5: Structured Concurrency (`task_scope`) and `std.sync.*` Primitives",
        blocks: [
          {
            type: "p",
            text: "**Layer 5** extends Demantoid's lexical safety across real multi-core CPU threads via **`task_scope do |s| ... end`** (backed by OS `pthreads`). Every task spawned with `s.spawn { ... }` is bound to the block's lexical scope: you can collect its typed result with `h.join`, and any task you did not explicitly join is automatically awaited before leaving `task_scope`. Thus no thread can ever escape or outlive the read-only local variables it captures."
          },
          {
            type: "table",
            caption: "Concurrency and synchronization primitives in `std.sync.*`",
            headers: ["Primitive", "Module", "What it provides and when to use it"],
            rows: [
              ["`task_scope` + `s.spawn` / `.join`", "Language *(pthreads)*", "Structured fork-join parallelism with guaranteed auto-join on scope exit."],
              ["`Channel[T]` / `ChannelI64` / `ChannelStr`", "`std.sync.channel`", "Thread-safe bounded or unbounded MPMC queues with `send!`, `try_send!`, `recv!`, `close!`, and RAII `Drop`."],
              ["`Mutex` / `MutexI64` / `RwLock`", "`std.sync.mutex`", "POSIX mutual exclusion (`lock!`, `try_lock!`, `unlock!`) and multi-reader / single-writer locks (`read_lock!`, `write_lock!`)."],
              ["`Locked[T: Clone]`", "`std.sync.mutex`", "Generic `Mutex`-guarded value safe across `task_scope` (`get_copy`, `set!`, `swap!`)."],
              ["`OnceCell[T: Clone]`", "`std.sync.mutex`", "Thread-safe lazy one-time initialization (`set!`, `get`, `get_or_init!`, `take_value!`)."],
              ["`Condvar` / `Barrier` / `Semaphore`", "`std.sync.mutex`", "Advanced cross-thread coordination (timed waits, generational barriers, and bounded permits)."],
              ["`AtomicI64` / `AtomicBool` / `fence!`", "`std.sync.atomic`", "C11 hardware atomics with `ORDER_RELAXED`, `ACQUIRE`, `RELEASE`, `ACQ_REL`, `SEQ_CST` (`load`, `store!`, `fetch_add!`, `compare_exchange!`)."],
              ["`PollSet` + `TimerQueue` + `CancelToken`", "`std.sync.reactor`", "Multi-FD event reactor (`poll(2)`), O(log N) min-heap timer queue with automatic pruning, and atomic cooperative cancellation."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "layer5_producer_consumer.dm",
            code: "module ConcurrencyDemo\nimport std.prelude\nimport std.sync.channel\nimport std.sync.mutex\nimport std.sync.atomic\nimport std.sync.reactor\n\ndef demo_producer_consumer\n  ch        = Channel[Int64].bounded(8)\n  processed = AtomicI64.new(0)\n  latest    = Locked[String].new(take \"none\".to_string)\n  config    = OnceCell[String].new\n  cancel    = CancelToken.new\n\n  total_sum = task_scope do |s|\n    prod = s.spawn do\n      _ = config.get_or_init!(take \"v1-prod\".to_string)\n      i = 1\n      while i <= 5\n        break if cancel.cancelled?\n        _ = ch.send!(take i)\n        i += 1\n      end\n      ch.close!\n      5\n    end\n\n    cons = s.spawn do\n      acc = 0\n      while true\n        if v = ch.recv!\n          acc += v\n          processed.fetch_add!(1)\n          latest.set!(take \"item-#{v}\")\n        else\n          break\n        end\n      end\n      acc\n    end\n\n    _ = prod.join\n    cons.join\n  end # All resources (`ch`, `processed`, `latest`, `config`, `cancel`) are freed via `Drop`\n\n  cfg_val = config.get ?? \"n/a\".to_string\n  puts \"sum=#{total_sum}, processed=#{processed.load}, latest=#{latest.get_copy}, cfg=#{cfg_val}\"\nend"
          },
          {
            type: "p",
            text: "For event-driven I/O servers multiplexing multiple file descriptors alongside timers and cancellation, `std.sync.reactor` combines `PollSet`, `TimerQueue` (built on `BinaryHeap[TimerEntry]`), and `CancelToken`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "layer5_reactor_timers.dm",
            code: "import std.sync.reactor\n\ndef reactor_loop(socket_fd: Int32, cancel: CancelToken)\n  poller = PollSet.new\n  poller.register!(socket_fd, POLL_IN)\n\n  timers = TimerQueue.new\n  _ = timers.schedule_after_ms!(250)\n\n  while !cancel.cancelled?\n    wait_ms = reactor.effective_timeout_ms(1_000, timers.next_deadline_ms)\n    if events = poller.poll!(wait_ms)\n      for ev in events\n        puts \"FD #{ev.fd} ready for reading\" if ev.readable?\n      end\n    end\n    for tid in timers.pop_expired!\n      puts \"Timer ##{tid} expired\"\n    end\n  end\nend"
          }
        ]
      },
      {
        id: "modo-no-alloc-y-targets",
        title: "Bare-Metal `no_alloc` Mode and Cross-Compilation (6 Architectures)",
        blocks: [
          {
            type: "p",
            text: "When writing kernels, MMIO drivers, embedded firmware, interrupt handlers (IRQs), real-time audio DSP, or allocator-free WebAssembly modules, you need a **static guarantee** that neither your code nor an implicit operation (like string interpolation) ever calls `malloc`. In Demantoid, simply add `no_alloc` below the `module` header:"
          },
          {
            type: "table",
            caption: "What is allowed and forbidden inside a `no_alloc` module",
            headers: ["Allowed in `no_alloc` (0 heap)", "Forbidden in `no_alloc` (rejected by `dm check`)"],
            rows: [
              ["All scalars (`Int8..64`, `UInt8..64`, `Size`, `USize`, `Float32/64`, `Bool`, `Char`)", "`Array[T].new`, `.push!`, `.resize!`, `.map`, `.select`"],
              ["`FixedArray[T, N]`, `struct`, `enum`, `Option[T]`, `Result[T, E]`, tuples", "`String.new`/mutators/`clone`, dynamic concatenation, and `\"#{expr}\"` interpolation"],
              ["2nd-class views: `StrView`, `Bytes`, `ffi.CStr`, `view struct`, `view def`, and `.rodata` literals", "`Map[K, V]`, `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `Pool[T]`, `{ k => v }` literals"],
              ["All 6 `std.core.*` modules (`bits`, `checksum`, `endian`, `mem`, `mmio`, `simd`) and `std.math.decimal`", "`region do |arena|`, `Math.fmt_f64`, `Env.get`, `Ffi.string_from_ptr`"],
              ["Static structures in `std.core.mem`: `RingBuf64/256/I64`, `FixedPool64`, `BumpArena256`, and `64.kb`", "Any function or method marked or inferred as heap-allocating"]
            ]
          },
          {
            type: "compare",
            leftTitle: "alloc_in_no_alloc.dm (invalid)",
            leftLang: "dm",
            leftCode: "module ForbiddenDriver\n  no_alloc\n\ndef alloc_on_baremetal(n: Int64) -> Int64\n  mut buf = String.new\n  buf.push!(\"boom\")\n  arr = Array[Int64].new\n  arr.push!(n)\n  msg = \"value=#{n}\"\n  msg.size\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check alloc_in_no_alloc.dm\nerror: `String.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> alloc_in_no_alloc.dm:5:13\n   |\n  5|   mut buf = String.new\n   |             ^^^^^^^^^^\nerror: method `.push!` may allocate on the heap, which is forbidden in a `no_alloc` module\n  --> alloc_in_no_alloc.dm:6:3\n   |\n  6|   buf.push!(\"boom\")\n   |   ^^^^^^^^^\nerror: `Array.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> alloc_in_no_alloc.dm:7:9\n   |\n  7|   arr = Array[Int64].new\n   |         ^^^^^^^^^^^^^^^^\nerror: method `.push!` may allocate on the heap, which is forbidden in a `no_alloc` module\n  --> alloc_in_no_alloc.dm:8:3\n   |\n  8|   arr.push!(n)\n   |   ^^^^^^^^^\nerror: string interpolation allocates dynamic memory, which is forbidden in a `no_alloc` module\n  --> alloc_in_no_alloc.dm:9:9\n   |\n  9|   msg = \"value=#{n}\"\n   |         ^^^^^^^^^^^^"
          },
          {
            type: "p",
            text: "In addition to guarding against accidental allocations, the `no_alloc` attribute propagates to the LLVM 23 backend as `nofree` and `nosync` (see [Ch. 7](#guide/optimizacion-llvm)) and cross-compiles directly to **6 target architectures** via `dm build --target <arch>`:"
          },
          {
            type: "table",
            caption: "All 6 LLVM 23 cross-compilation targets (`crates/demantoid-opt/src/arch.rs`)",
            headers: ["`--target`", "LLVM Triple", "Pointer / `Size`", "`String` / `StrView`", "Default CPU & SIMD (`-O2`)", "`pthreads`"],
            rows: [
              ["`x86_64` *(alias: `amd64`)*", "`x86_64-pc-linux-gnu`", "64-bit (`i64`, 8B)", "24 B / 16 B", "`x86-64-v2` (`+sse4.2`, `+popcnt`; `native` at `-O3`)", "Yes"],
              ["`x86` *(alias: `i686`, `i386`)*", "`i686-unknown-linux-gnu`", "32-bit (`i32`, 4B)", "12 B / 8 B", "`prescott` (`+sse2`, `+sse3`)", "Yes"],
              ["`arm64` *(alias: `aarch64`)*", "`aarch64-unknown-linux-gnu`", "64-bit (`i64`, 8B)", "24 B / 16 B", "`cortex-a76` (`+neon`, `+lse`, `+crc`, `+dotprod`; `+sve` at `-O3`)", "Yes"],
              ["`arm32` *(alias: `arm`, `armv7`)*", "`armv7-unknown-linux-gnueabihf`", "32-bit (`i32`, 4B)", "12 B / 8 B", "`cortex-a15` (`+neon`, `+vfp4`)", "Yes"],
              ["`riscv64` *(alias: `rv64`)*", "`riscv64-unknown-linux-gnu`", "64-bit (`i64`, 8B)", "24 B / 16 B", "`generic-rv64` (`+m`, `+a`, `+f`, `+d`, `+c`, `+v`)", "Yes"],
              ["`wasm32` *(alias: `wasm`)*", "`wasm32-unknown-unknown`", "32-bit (`i32`, 4B)", "12 B / 8 B", "`generic` (`+simd128`, `+bulk-memory`)", "No"]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Bare-metal cross-compilation with formal verification",
            code: "# Verify contracts and cross-compile a `no_alloc` UART driver for ARM32, RISC-V 64, and Wasm32\ndm verify examples/04_baremetal_uart_ringbuf.dm\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target arm32   -O2 --emit-obj -o uart_arm32.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target riscv64 -O2 --emit-obj -o uart_rv64.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target wasm32  -O2 --emit-obj -o uart.wasm.o"
          },
          {
            type: "callout",
            kind: "no_alloc",
            title: "Explore real `no_alloc` drivers in Ch. 9",
            text: "See the full walkthrough of the PL011 UART driver (`examples/04_baremetal_uart_ringbuf.dm`) and the zero-copy Ethernet/IPv4/UDP packet parser (`examples/05_zero_copy_packet_parser.dm`) in [Ch. 9 · Real-World Projects](#guide/proyectos-reales)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why does MVS Rule 1 forbid storing a `StrView`, `Bytes`, or `view struct` field inside a persistent `struct`?",
        options: [
          "Because `StrView` takes more memory than `String`",
          "Because confining views to stack-bound second-class values prevents dangling references without needing `<'a>` annotations",
          "Because `StrView` requires a garbage collector",
          "It only applies inside `task_scope` blocks"
        ],
        answerIndex: 1,
        explanation:
          "By requiring persistent structs to own their fields (`String`, `Handle[T]`, indices) and confining views (`StrView`, `Bytes`, `view struct`) to the stack/registers, Demantoid prevents dangling references with zero `<'a>` lifetimes."
      },
      {
        question: "What happens when you run `dm check` on `transfer!(mut v1, mut v1)` or attempt to mutate `@balance` inside a method declared with `uses(@balance)`?",
        options: [
          "It compiles with a warning and locks a mutex at runtime",
          "`dm check` rejects both errors at compile time: mutable aliasing (MVS Rule 3) and mutating a field declared read-only in `uses(...)`",
          "It only fails if you enable `dm verify`",
          "Demantoid automatically clones `v1` in the background"
        ],
        answerIndex: 1,
        explanation:
          "MVS Rule 3 forbids mutable aliasing (`mut v1, mut v1`), and `uses(@balance)` is read-only; to mutate `@balance`, you must explicitly declare `uses(mut @balance)`."
      },
      {
        question: "In a graph built with `Pool[Node]`, what happens if you remove a node with `pool.remove!(h)` while another node still holds the old `Handle[Node]` `h`?",
        options: [
          "It triggers use-after-free on the next access",
          "It prevents deleting the node until the reference count hits 0",
          "The slot's generation counter increments, so `pool.contains?(h)` immediately returns `false` even if the slot is reused",
          "The program triggers a Garbage Collection cycle"
        ],
        answerIndex: 2,
        explanation:
          "Every `Handle[T]` stores `(index, generation)`. Removing a node increments the slot's generation, detecting stale handles in O(1) with zero cycle leaks and zero ABA bugs."
      },
      {
        question: "Which of the following operations IS allowed inside a module marked `no_alloc`?",
        options: [
          "`msg = \"value=#{n}\"` (string interpolation)",
          "`mut buf = String.new` and `arr = Array[Int64].new`",
          "`FixedArray[UInt8, 256]`, `StrView`, `Bytes`, `view struct`, and `std.core.*` modules (such as `64.kb` or `BumpArena256`)",
          "`m = Map[String, Int64].new`"
        ],
        answerIndex: 2,
        explanation:
          "Inside `no_alloc`, any heap-allocating construct or operation (`String.new`/mutators/`clone`, `Array`, `Map`, dynamic interpolation) is rejected by `dm check`. In contrast, `FixedArray`, `StrView`/`Bytes` views, `view struct`, `std.core.*`, and `std.math.decimal` are 100% heap-free."
      }
    ]
  }
];
