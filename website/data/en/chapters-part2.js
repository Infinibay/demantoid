// Demantoid Interactive Documentation — Part II: Types, Traits, Generics, and MVS Memory
// Chapters 4 & 5:
//   - Ch. 4 (`genericos-traits-extend`): Generics, Traits, Enumerable[T], Composition, and extend
//   - Ch. 5 (`memoria-mvs-no-alloc`): 5-Layer Memory Safety (MVS + RAII + Concurrency + no_alloc)
// Loaded before website/data/en/guide.js

window.DEMANTOID_CHAPTERS_P2_EN = [
  // ===========================================================================
  // CHAPTER 4: GENERICS, TRAITS, ENUMERABLE[T], COMPOSITION, AND EXTEND
  // ===========================================================================
  {
    slug: "genericos-traits-extend",
    part: "tipos-memoria",
    number: 4,
    title: "Generics, Traits, Enumerable[T], Composition, and `extend`",
    shortTitle: "Generics & Traits",
    level: "Intermediate",
    readMinutes: 18,
    cardSummary:
      "Master zero-cost polymorphism without class inheritance: the 14 built-in traits, monomorphized and const generics, zero-GC Enumerable pipelines, composition via field delegation, and lexical extensions.",
    summary:
      "A clear, practical guide to polymorphism and reuse in Demantoid: why traits replace inheritance, focused recipes for all 14 core and std/ traits, monomorphized generics and const generics, zero-GC Iterator/Enumerable pipelines, composition vs dynamic dispatch, and lexically scoped extend.",
    badges: ["14 Traits", "Generics", "const Generics", "Enumerable[T]", "extend"],
    sections: [
      // -----------------------------------------------------------------------
      // 4.1 Why Traits Instead of Inheritance?
      // -----------------------------------------------------------------------
      {
        id: "catalogo-todos-los-traits",
        title: "Why Traits Instead of Inheritance?",
        blocks: [
          {
            type: "concept",
            why: "Class inheritance couples memory layout to behavior, creates fragile base-class hierarchies, and quietly forces virtual dispatch (vtables) and heap indirection on ordinary calls.",
            when: "Whenever you want multiple unrelated types (numbers, strings, structs, network streams) to share a capability such as hashing, sorting, formatting, iterating, or reading bytes.",
            how: "You declare a `trait` describing only the required method signatures, then attach explicit `impl Trait for MyType` blocks. The compiler resolves calls statically at compile time with zero runtime overhead."
          },
          {
            type: "p",
            text: "In Demantoid, **all polymorphic behavior is expressed through traits**. Beyond traits you define yourself, the compiler and standard library ship **14 foundational traits** grouped into four families: **7 core traits in `std.prelude`**, **2 compiler intrinsics (`Copy`, `Drop`)**, **2 iteration traits in `std.col.iter`**, and **3 composable I/O traits in `std.io`**."
          },
          {
            type: "table",
            caption: "The 4 families of built-in and `std/` traits (14 total)",
            headers: ["Family", "Trait", "Key method(s)", "What requires or enables it"],
            rows: [
              [
                "**Core (`std.prelude`)**",
                "`Equatable`",
                "`def equals?(other: Self) -> Bool`",
                "Structural equality; required with `Hashable` by `Map[K, V]`, `Set[T]`, `LruCache[K, V]`."
              ],
              [
                "**Core (`std.prelude`)**",
                "`Hashable`",
                "`def hash64 -> UInt64`",
                "Deterministic 64-bit hashing; required with `Equatable` for hash-based collections."
              ],
              [
                "**Core (`std.prelude`)**",
                "`Comparable`",
                "`def compare(other: Self) -> Int64`",
                "Total ordering (`< 0`, `0`, `> 0`); required by `algo.sort!`, `algo.binary_search`, `BinaryHeap`, `min_by`/`max_by`."
              ],
              [
                "**Core (`std.prelude`)**",
                "`Printable`",
                "`def to_s -> String`",
                "Human-readable formatting for logs, `print_printable`, and explicit `\"#{x.to_s}\"`."
              ],
              [
                "**Core (`std.prelude`)**",
                "`Default`",
                "`def default -> Self`",
                "Neutral initial value in generic containers and algorithms."
              ],
              [
                "**Core (`std.prelude`)**",
                "`Clone`",
                "`def clone -> Self`",
                "Explicit deep copy of owned values; required by `Locked[T: Clone]` and `OnceCell[T: Clone]`."
              ],
              [
                "**Core (`std.prelude`)**",
                "`Error`",
                "`def message -> StrView`, `def code -> Int64`",
                "Uniform typed error interface (`IoError`, `ParseError`, `CryptoError`, `TlsError`, `DbError`)."
              ],
              [
                "**Compiler intrinsic**",
                "`Copy`",
                "*(marker — checked by compiler)*",
                "Trivial bitwise copy with no heap or destructor; avoids moves and enables `FixedRingBuf[T: Copy, const N: Size]`."
              ],
              [
                "**Compiler intrinsic**",
                "`Drop`",
                "`def drop!`",
                "Deterministic LIFO destructor run on every scope exit (including early `return` and `try`)."
              ],
              [
                "**Iteration (`std.col.iter`)**",
                "`Iterator[T]`",
                "`def next! -> Option[T]`",
                "Pull-based iteration and zero-allocation lazy adapters (`take_iter`, `drop_iter`, `step_by`, `zip_iter`)."
              ],
              [
                "**Iteration (`std.col.iter`)**",
                "`Enumerable[T]`",
                "`def each` *(with `yield`)*",
                "Automatically unlocks 19 Ruby-style default methods (`map`, `select`, `reduce`, `min_by`, etc.) with zero-GC inlining."
              ],
              [
                "**I/O (`std.io`)**",
                "`Reader`",
                "`def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]`",
                "Polymorphic reading (`File`, `Cursor`, `TcpStream`, `TlsStream`, `BufReader[R]`, `io.copy!`)."
              ],
              [
                "**I/O (`std.io`)**",
                "`Writer`",
                "`def write!(data: Bytes) -> Result[Int64, IoError]`, `def flush! -> Result[Unit, IoError]`",
                "Polymorphic writing (`File`, `Cursor`, `Stdout`, `TcpStream`, `TlsStream`, `BufWriter[W]`)."
              ],
              [
                "**I/O (`std.io`)**",
                "`Seeker`",
                "`def seek!(pos: SeekFrom) -> Result[Int64, IoError]`",
                "Random-access seeking (`SeekFrom::Start | Current | End`) on `File` and `Cursor`."
              ]
            ]
          },
          {
            type: "table",
            caption: "Which core traits built-in types already implement (when importing `std.prelude`)",
            headers: ["Type", "`Copy`", "`Equatable`", "`Comparable`", "`Hashable`", "`Printable`", "`Default`", "`Clone`"],
            rows: [
              ["`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`", "Yes", "Yes", "Yes", "Yes", "Yes", "Yes (`0`)", "Yes"],
              ["`Bool`", "Yes", "Yes", "Yes (`false < true`)", "Yes", "Yes", "Yes (`false`)", "Yes"],
              ["`Float64`", "Yes", "Yes", "Yes", "No *(IEEE NaN)*", "Yes", "Yes (`0.0`)", "Yes"],
              ["`String` *(owned)*", "No *(RAII)*", "Yes", "Yes *(lexicographic)*", "Yes *(FNV-1a)*", "Yes", "Yes (`\"\"`)", "Yes *(deep copy)*"],
              ["`StrView` *(2nd-class view)*", "Yes", "Yes", "Yes *(lexicographic)*", "Yes *(FNV-1a)*", "Yes", "No *(view)*", "No *(view)*"],
              ["`Bytes` *(2nd-class view)*", "Yes", "Yes", "—", "Yes *(FNV-1a)*", "—", "No *(view)*", "No *(view)*"],
              ["`Int8/16`, `UInt16`, `Float32`, `Char`, `Size`", "Yes", "Ops `==`/`!=`", "Ops `<`/`>`", "*(cast `.to_i64`)*", "`#{x}`", "—", "Trivial copy"],
              ["`Array[T]`, `FixedArray[T, N]`, `Pool[T]`", "No", "—", "—", "—", "—", "—", "—"]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Why doesn't `Float64` implement `Hashable`, or `StrView`/`Bytes` implement `Default`/`Clone`?",
            text: "In IEEE 754, `NaN != NaN` and `+0.0 == -0.0` have distinct bit patterns, which would break the `a.equals?(b) ==> a.hash64 == b.hash64` hash-table invariant. Meanwhile, `StrView` and `Bytes` are non-owning views: they are already `Copy` (so `Clone` is unnecessary) and cannot fabricate an owned buffer in `Default`."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.2 Implementing Core Traits (Focused Recipes)
      // -----------------------------------------------------------------------
      {
        id: "implementar-multiples-traits",
        title: "Implementing Core Traits (`Equatable`..`Drop`, `Error`, `std.io`)",
        blocks: [
          {
            type: "concept",
            why: "Generic collections (`Map`, `Set`, `BinaryHeap`), sorting algorithms (`algo.sort!`), and I/O adapters (`BufReader`, `io.copy!`) only work on your custom structs once you teach them how to compare, hash, format, or read your type.",
            when: "Implement only the traits your struct actually needs: `Equatable + Hashable` for map/set keys, `Comparable` for sorting/heaps, `Printable` for logs, `Clone`/`Default` for containers, `Drop` for cleanup, or `Error`/`Reader`/`Writer` for domain errors and streams.",
            how: "Add one focused `impl Trait for MyStruct ... end` block per capability. Each block is checked at compile time for exact method names and signatures."
          },
          {
            type: "h3",
            text: "Recipe 1: Making a Struct Usable as a `Map` or `Set` Key (`Equatable` + `Hashable`)"
          },
          {
            type: "p",
            text: "To store a custom struct as a key in `Map[K, V]`, `Set[K]`, or `LruCache[K, V]`, implement `Equatable` and `Hashable`. Always hash the **exact same fields** you compare in `equals?`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "recipe_map_key.dm",
            code: "module GridKeys\nimport std.prelude\nimport std.col.map\nimport std.col.set\n\nstruct GridCell\n  row: Int64\n  col: Int64\nend\n\nimpl Equatable for GridCell\n  pub def equals?(other: Self) -> Bool\n    @row == other.row && @col == other.col\n  end\nend\n\nimpl Hashable for GridCell\n  pub def hash64 -> UInt64\n    # Invariant: hash the exact same fields checked by `equals?`\n    @row.hash64 ^ (@col.hash64 * 0x9e3779b97f4a7c15_u64)\n  end\nend\n\ndef main\n  visited = Set[GridCell].new\n  labels  = Map[GridCell, String].new\n\n  start = GridCell.new(row: 0, col: 0)\n  goal  = GridCell.new(row: 3, col: 5)\n  visited.add!(start)\n  labels.set!(goal, \"exit\".to_string)\n\n  puts \"visited=#{visited.size}, goal=#{labels.get(goal) ?? \"none\"}\"\nend"
          },
          {
            type: "h3",
            text: "Recipe 2: Sorting, Priority Queues, Formatting, and Lifecycle (`Comparable`, `Printable`, `Clone`, `Default`, `Drop`)"
          },
          {
            type: "p",
            text: "Add `Comparable` to sort structs with `algo.sort!` or prioritize them in a `BinaryHeap`. Pair it with `Printable`, `Default`, `Clone`, or `Drop` whenever your type owns resources or needs clean display formatting:"
          },
          {
            type: "code",
            lang: "dm",
            title: "recipe_sortable_task.dm",
            code: "module SortableTasks\nimport std.prelude\nimport std.col.algo\nimport std.col.deque\n\nstruct Job\n  priority: Int64\n  name: String\nend\n\nimpl Comparable for Job\n  pub def compare(other: Self) -> Int64\n    if @priority < other.priority\n      -1\n    elsif @priority > other.priority\n      1\n    else\n      @name.compare(other.name)\n    end\n  end\nend\n\nimpl Printable for Job\n  pub def to_s -> String = \"[P#{@priority}] #{@name}\"\nend\n\nimpl Default for Job\n  pub def default -> Self = Job.new(priority: 5, name: \"idle\".to_string)\nend\n\nimpl Clone for Job\n  pub def clone -> Self = Job.new(priority: @priority, name: @name.clone)\nend\n\nimpl Drop for Job\n  def drop!\n    # Runs deterministically in LIFO order when each `Job` leaves scope\n  end\nend\n\ndef main\n  j1 = Job.new(priority: 3, name: \"compact\".to_string)\n  j2 = Job.new(priority: 1, name: \"flush-wal\".to_string)\n  j0 = j1.default\n\n  queue = [j1.clone, j2.clone, j0]\n  algo.sort!(mut queue)           # Uses `Comparable`\n\n  heap = BinaryHeap[Job].new      # Also requires `Comparable`\n  heap.push!(j1)\n  heap.push!(j2)\n\n  puts \"First sorted: #{queue[0].to_s} (heap=#{heap.size})\"\nend"
          },
          {
            type: "h3",
            text: "Recipe 3: Domain Errors (`Error`) and Composable Streams (`Reader`, `Writer`, `Seeker`)"
          },
          {
            type: "p",
            text: "Any stream implementing `Reader`/`Writer`/`Seeker` — `File`, `TcpStream`, `TlsStream`, or an in-memory `Cursor` — plugs directly into `io.copy!`, `BufReader[R]`, and `BufWriter[W]`. Custom errors plug into `Result[T, E]` by implementing `Error` + `Printable`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "recipe_io_and_error.dm",
            code: "module IoTraitsDemo\nimport std.prelude\nimport std.io\nimport std.error\n\n# Custom domain error with zero-copy message and numeric code\nstruct ProtocolError\n  code_num: Int64\n  detail: String\nend\n\nimpl Error for ProtocolError\n  pub def message -> StrView = @detail\n  pub def code -> Int64 = @code_num\nend\n\nimpl Printable for ProtocolError\n  pub def to_s -> String = \"ProtocolError(#{@code_num}): #{@detail}\"\nend\n\ndef copy_first_line -> Result[String, IoError]\n  source = Cursor.from_str(\"header\\npayload\\nfooter\\n\")\n  dest   = Cursor.new\n\n  # `io.copy![R: Reader, W: Writer]` is monomorphized with 0 vtable overhead\n  _ = try io.copy!(mut source, mut dest)\n\n  # `Seeker` rewinds `dest` back to byte 0\n  _ = try dest.seek!(SeekFrom::Start(0))\n\n  # `BufReader[R: Reader]` wraps any `Reader`\n  reader = BufReader[Cursor].new(take dest)\n  line   = try reader.read_line!\n  Ok(line ?? \"<empty>\".to_string)\nend\n\ndef main\n  match copy_first_line\n  when Ok(line) then puts \"First line: #{line}\"\n  when Err(err) then puts \"Error [#{err.code}]: #{err.message}\"\n  end\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Automatic RAII flushing in `BufWriter[W: Writer]`",
            text: "`BufWriter[W]` implements both `Writer` and `impl[W: Writer] Drop for BufWriter[W]`: even if a function exits early via `return` or `try`, `drop!` flushes all buffered bytes before freeing memory."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.3 Monomorphized Generics & Compound Bounds
      // -----------------------------------------------------------------------
      {
        id: "genericos-monomorfizados",
        title: "Monomorphized Generics & Compound Bounds (`[T: Comparable]`, `[K: Hashable + Equatable]`)",
        blocks: [
          {
            type: "concept",
            why: "Writing separate functions or containers for `Int64`, `Float64`, and `String` duplicates logic, while runtime type-erasure boxes values on the heap and blocks inlining.",
            when: "Use type parameters `[T]` whenever an algorithm or data structure works uniformly across any type satisfying a trait contract (e.g., `[T: Comparable]` or `[K: Hashable + Equatable]`).",
            how: "Demantoid monomorphizes each concrete instantiation on demand into specialized LLVM IR — identical to hand-written code, with zero boxing, zero vtables, and full SIMD/inlining."
          },
          {
            type: "h3",
            text: "Generic Functions: Inference, Bounds, and Explicit `[Type]` Instantiation"
          },
          {
            type: "p",
            text: "Type arguments are normally inferred from call-site arguments (`clamp_val(150, 0, 100)`). When you want to pin a type explicitly (or the type only appears in the return position), pass it in brackets like `identity[UInt8](7_u8)`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "generic_functions.dm",
            code: "module GenericFunctions\nimport std.prelude\n\n# 1. Unbounded generic function\ndef identity[T](x: T) -> T = x\n\n# 2. Single trait bound (`Comparable`)\ndef clamp_val[T: Comparable](val: T, lo: T, hi: T) -> T\n  if val.compare(lo) < 0\n    lo\n  elsif val.compare(hi) > 0\n    hi\n  else\n    val\n  end\nend\n\n# 3. In-place swap respecting MVS exclusive `mut`\ndef swap![T](mut a: T, mut b: T)\n  a, b = b, a\nend\n\ndef main\n  n = identity[Int64](42)         # Explicit instantiation\n  b = identity[UInt8](7_u8)\n  c = clamp_val(150, 0, 100)      # Inferred `T = Int64` -> 100\n\n  x = 10\n  y = 20\n  swap!(mut x, mut y)             # x == 20, y == 10\n  puts \"n=#{n} b=#{b} c=#{c} x=#{x} y=#{y}\"\nend"
          },
          {
            type: "h3",
            text: "Generic Structs & Compound Bounds (`+`)"
          },
          {
            type: "p",
            text: "Join multiple trait requirements with `+` (such as `K: Hashable + Equatable`), and repeat the type parameters right after `impl[...]` when defining methods:"
          },
          {
            type: "code",
            lang: "dm",
            title: "bounded_cache.dm",
            code: "module BoundedCacheDemo\nimport std.prelude\nimport std.col.map\n\nstruct BoundedCache[K: Hashable + Equatable, V]\n  entries: Map[K, V]\n  max_items: Int64\nend\n\nimpl[K: Hashable + Equatable, V] BoundedCache[K, V]\n  pub def with_limit(limit: Int64) -> BoundedCache[K, V]\n    BoundedCache[K, V].new(\n      entries: Map[K, V].with_capacity(limit),\n      max_items: limit\n    )\n  end\n\n  pub def put!(k: K, v: V) -> Bool\n    return false if @entries.size >= @max_items && !@entries.has?(k)\n    @entries.set!(k, v)\n    true\n  end\n\n  pub def size -> Int64 = @entries.size\nend\n\ndef main\n  cache = BoundedCache[String, Int64].with_limit(2)\n  _ = cache.put!(\"http\".to_string, 80)\n  _ = cache.put!(\"https\".to_string, 443)\n  accepted = cache.put!(\"ssh\".to_string, 22)  # false (at capacity)\n  puts \"size=#{cache.size} third_accepted=#{accepted}\"\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.4 const Generics
      // -----------------------------------------------------------------------
      {
        id: "const-generics",
        title: "`const` Generics (`FixedRingBuf[T: Copy, const N: Size]`)",
        blocks: [
          {
            type: "concept",
            why: "Heap-allocated arrays cannot run in `no_alloc` firmware, interrupts, or deterministic real-time loops — yet hardcoding a separate struct for 64, 256, and 1024 bytes duplicates safety-critical code.",
            when: "Use `const N: Size` whenever a buffer, slab, matrix, or lookup table has a fixed compile-time capacity and should live inline on the stack or in static BSS with zero heap allocation.",
            how: "`const` parameters participate directly in field layouts (`FixedArray[T, N]`, `FixedArray[UInt8, BLOCK_SIZE * CAPACITY]`) and act as symbolic constants inside `invariant` proofs checked by `dm verify`."
          },
          {
            type: "p",
            text: "Combining `T: Copy` with `const N: Size` lets you write one reusable, zero-heap circular buffer whose capacity is enforced by the type system and mathematically proven safe for every valid `N`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "const_generics_ringbuf.dm",
            code: "module FixedBuffers\n  no_alloc\n\nstruct FixedRingBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  head: Size\n  len: Size\n\n  # `N` is a symbolic constant in every verified method\n  invariant N > 0 && N <= 65_536\n  invariant @head < N\n  invariant @len <= N\nend\n\nimpl[T: Copy, const N: Size] FixedRingBuf[T, N]\n  pub def new(zero: T) -> FixedRingBuf[T, N]\n    FixedRingBuf(data: FixedArray.filled(zero), head: 0, len: 0)\n  end\n\n  pub verified total def push!(item: T) -> pushed: Bool\n    ensures pushed  ==> (@len == old(@len) + 1)\n    ensures !pushed ==> (@len == old(@len))\n\n    return false if @len == N\n    dist = N - @head\n    tail = if @len < dist then @head + @len else @len - dist end\n    @data[tail] = item\n    @len += 1\n    true\n  end\n\n  pub verified total def pop! -> res: T?\n    ensures old(@len) == 0 ==> (res == nil && @len == 0)\n    ensures old(@len) > 0  ==> (res != nil && @len == old(@len) - 1)\n\n    return nil if @len == 0\n    val = @data[@head]\n    @head = if @head + 1 == N then 0 else @head + 1 end\n    @len -= 1\n    val\n  end\nend\n\n# Compile-time arithmetic on `const` generics directly inside the layout\nstruct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]\n  storage: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant BLOCK_SIZE > 0 && CAPACITY > 0\n  invariant @free_count <= CAPACITY\nend"
          },
          {
            type: "callout",
            kind: "verified",
            title: "`const` generics + `invariant` = zero bounds checks on bare metal",
            text: "In `examples/04_baremetal_uart_ringbuf.dm`, `FixedRingBuf[UInt8, 256]` proves 16/16 theorems (`@head < N`, `tail < N`, `@len <= N`), letting LLVM eliminate the bounds check on `@data[tail]` with zero heap allocation (`no_alloc`). See [Ch. 6](#guide/verificacion-formal) for the verifier walkthrough."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.5 Compiler Errors on Trait Bounds & Type Mismatches
      // -----------------------------------------------------------------------
      {
        id: "errores-traits-genericos",
        title: "Compiler Errors on Trait Bounds & Type Mismatches",
        blocks: [
          {
            type: "p",
            text: "Because trait obligations and generic parameter unification are checked statically by `dm check` **before** monomorphization, you never get cryptic template stack traces. Missing methods, conflicting inferred types for `T`, and unsatisfied bounds each pinpoint the exact file, line, and column:"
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
            text: "The compiler verifies that the trait methods exist, while you guarantee their algebraic consistency: whenever `a.equals?(b)` is `true`, `a.hash64 == b.hash64` **must** hold (otherwise `Map`/`Set` lookups will miss keys). Likewise, `compare` must define a strict weak ordering for `algo.sort!` and `BinaryHeap`."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.6 Zero-GC Iteration: Iterator[T], Enumerable[T], and Lazy Adapters
      // -----------------------------------------------------------------------
      {
        id: "iterator-y-enumerable",
        title: "Zero-GC Iteration: `Iterator[T]`, `Enumerable[T]`, and Lazy Adapters",
        blocks: [
          {
            type: "concept",
            why: "Functional collection pipelines (`select`, `map`, `reduce`) are a joy to read in Ruby, but in GC languages they allocate heap closures and temporary arrays at every step.",
            when: "Implement `Enumerable[T]` (`def each`) to give any custom sequence 19 functional methods instantly; pair it with `Iterator[T]` (`def next!`) and lazy adapters whenever you want multi-stage pipelines with zero intermediate arrays.",
            how: "The compiler expands `yield` blocks **inline at compile time** — zero heap closures, full access to outer `mut` locals, and proper `defer`/`Drop` execution on `break`, `next`, `return`, and `try`."
          },
          {
            type: "h3",
            text: "Custom Sequence: Implement `each` Once, Get 19 Methods Free"
          },
          {
            type: "code",
            lang: "dm",
            title: "fibonacci_enumerable.dm",
            code: "module FibIterDemo\nimport std.prelude\nimport std.col.iter\n\nstruct FibonacciIter\n  a: Int64\n  b: Int64\n  remaining: Int64\nend\n\nimpl FibonacciIter\n  pub def take_n(n: Int64) -> FibonacciIter\n    FibonacciIter.new(a: 0, b: 1, remaining: n)\n  end\n\n  pub def next! -> Option[Int64]\n    return None if @remaining <= 0\n    val = @a\n    nxt = @a + @b\n    @a = @b\n    @b = nxt\n    @remaining -= 1\n    Some(val)\n  end\nend\n\nimpl Iterator[Int64] for FibonacciIter\nend\n\nimpl Enumerable[Int64] for FibonacciIter\n  pub def each\n    while true\n      if v = next!\n        yield v\n      else\n        break\n      end\n    end\n  end\nend\n\ndef main\n  # All 19 `Enumerable[Int64]` methods are now available — blocks inline with 0 GC\n  evens = FibonacciIter.take_n(12).select { |x| x % 2 == 0 }\n  total = FibonacciIter.take_n(10).reduce(0) { |acc, x| acc + x }\n  max_v = FibonacciIter.take_n(8).max_by { |x| x }\n  puts \"evens=#{evens.size} total=#{total} max=#{max_v ?? 0}\"\nend"
          },
          {
            type: "h3",
            text: "Zero-Allocation Lazy Pipelines (`std.col.iter`)"
          },
          {
            type: "p",
            text: "Chain `drop_iter`, `step_by`, `take_iter`, `zip_iter`, and `enumerate` to transform streams in constant stack memory, allocating only if and when you materialize at the end:"
          },
          {
            type: "code",
            lang: "dm",
            title: "lazy_pipeline.dm",
            code: "module LazyPipelineDemo\nimport std.prelude\nimport std.col.iter\n\ndef main\n  # Zero intermediate `Array` allocations across drop -> step -> take\n  pipeline = iter.range_iter(1, 100)\n    .drop_iter(10)\n    .step_by(3)\n    .take_iter(5)\n\n  # Fold lazily in O(1) memory, or materialize once with `.map`\n  sum_of_squares = pipeline.reduce(0) { |acc, x| acc + x * x }\n  puts \"sum_of_squares=#{sum_of_squares}\"\nend"
          },
          {
            type: "table",
            caption: "All 19 default methods inherited from `Enumerable[T]` (`std/col/iter.dm`)",
            headers: ["Category", "Methods & signatures", "Behavior"],
            rows: [
              [
                "**Transform & filter**",
                "`map[U] -> Array[U]`, `flat_map[U] -> Array[U]`, `select -> Array[T]`, `reject -> Array[T]`",
                "Transform, flatten, keep, or discard elements using an inlined `yield(x)` block."
              ],
              [
                "**Fold & aggregate**",
                "`reduce[A](init: A) -> A`, `inject[A](init: A) -> A`, `count -> Int64`, `count_if -> Int64`",
                "Accumulate values or count total / matching elements without intermediate arrays."
              ],
              [
                "**Search & predicates**",
                "`first -> Option[T]`, `find -> Option[T]`, `any? -> Bool`, `all? -> Bool`, `none? -> Bool`",
                "Short-circuit as soon as the answer is known."
              ],
              [
                "**Extrema**",
                "`min_by[K: Comparable] -> Option[T]`, `max_by[K: Comparable] -> Option[T]`",
                "Find the element with the smallest or largest key under `Comparable`."
              ],
              [
                "**Slicing & indexing**",
                "`take(n: Int64) -> Array[T]`, `drop(n: Int64) -> Array[T]`, `each_with_index`, `to_a -> Array[T]`",
                "Take/skip counts, iterate with 0-based `Int64` index, or materialize to `Array[T]`."
              ]
            ]
          },
          {
            type: "table",
            caption: "Zero-alloc base iterators and lazy adapters in `std.col.iter`",
            headers: ["Adapter", "Constructor / Chaining method", "What it yields"],
            rows: [
              ["`RangeIter`", "`iter.range_iter(a, b)` / `range_iter_step(a, b, s)`", "Half-open integers `[a, b)` with positive or negative step."],
              ["`ArrayIter[T]`", "`iter.array_iter(arr)`", "Elements with `next!`, `peek`, `remaining`, and `reset!`."],
              ["`TakeIter` / `DropIter`", "`it.take_iter(n)` / `it.drop_iter(n)`", "Stops after `n` items or skips the first `n` lazily."],
              ["`StepByIter`", "`it.step_by(s)`", "Yields 1 out of every `s` elements."],
              ["`ZipIter`", "`iter.zip_iter(ia, ib)`", "Pairs `(A, B)` until either iterator ends."],
              ["`EnumerateIter`", "`it.enumerate`", "Pairs `(index: Int64, value: T)`."]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.7 Composition & Dispatch
      // -----------------------------------------------------------------------
      {
        id: "composicion-sin-herencia",
        title: "Composition & Dispatch (`via @field`, `delegate`, `enum via variants`, `any Trait`)",
        blocks: [
          {
            type: "concept",
            why: "Inheriting from a base class just to reuse two fields or build a mixed list drags in hidden vtables, heap boxing, and tight coupling.",
            when: "Pick `via @field` / `delegate` to reuse behavior from a helper struct; pick `enum ... via variants` for a closed set of types (AST nodes, UI widgets, packets); reserve `any Trait` only for open, runtime-extensible plugin registries.",
            how: "The first three mechanisms generate pure static forwarding or exhaustive `match` dispatch with zero heap and zero vtable; `any Trait` explicitly opts into dynamic dispatch only where you ask for it."
          },
          {
            type: "h3",
            text: "1. Reuse Without Inheritance: `via @field` and `delegate`"
          },
          {
            type: "code",
            lang: "dm",
            title: "composition_via_delegate.dm",
            code: "trait Timestamped\n  def created_at -> Int64\n  def touch!(now: Int64)\nend\n\nstruct AuditInfo\n  created_at: Int64\n  updated_at: Int64\nend\n\nimpl Timestamped for AuditInfo\n  pub def created_at -> Int64 = @created_at\n  pub def touch!(now: Int64) = (@updated_at = now)\nend\n\nstruct Button\n  label: String\n  audit: AuditInfo\n  logger: Logger\nend\n\n# Forward an entire trait to `@audit` in 1 line (0 inheritance, 0 overhead)\nimpl Timestamped for Button via @audit\n\nimpl Button\n  # Forward specific helper methods to `@logger`\n  delegate :info, :warn to: @logger\nend"
          },
          {
            type: "h3",
            text: "2. Closed Heterogeneous Sets: `enum ... via variants` (Zero Heap, Zero Vtable)"
          },
          {
            type: "code",
            lang: "dm",
            title: "closed_sum_variants.dm",
            code: "trait Drawable\n  def draw(mut canvas: Canvas)\nend\n\n# Closed set of UI elements: known stack size, exhaustive `match` generated automatically\nenum UiElement = Button | Label | Divider\nimpl Drawable for UiElement via variants\n\ndef render_panel(items: Array[UiElement], mut canvas: Canvas)\n  for el in items\n    el.draw(mut canvas)  # Static branch dispatch — 0 boxing, 0 vtable\n  end\nend"
          },
          {
            type: "h3",
            text: "3. Open Extensible Collections: Explicit `any Trait`"
          },
          {
            type: "code",
            lang: "dm",
            title: "open_dynamic_any.dm",
            code: "trait Plugin\n  def name -> StrView\n  def run!(mut ctx: Context)\n  # Static-only `Self` methods do NOT block using `any Plugin` for `name` and `run!`\n  def clone_self -> Self\nend\n\n# Use `any Trait` only when external modules may add new implementations later\ndef run_all_plugins(plugins: Array[any Plugin], mut ctx: Context)\n  for p in plugins\n    p.run!(mut ctx)\n  end\nend"
          },
          {
            type: "table",
            caption: "Decision guide: which polymorphism mechanism should you pick?",
            headers: ["Mechanism", "Runtime cost", "Best for"],
            rows: [
              ["`def f[T: Trait](x: T)` / `x: Trait`", "**0** *(monomorphized + inlined)*", "Default choice (90% of code): maximum speed and LLVM optimization."],
              ["`impl Trait for S via @field`", "**0** *(static forwarding)*", "Reusing a trait implementation stored in an inner field (auditing, metrics, streams)."],
              ["`delegate :m1, :m2 to: @field`", "**0** *(static forwarding)*", "Exposing selected methods of a component cleanly (facades, loggers)."],
              ["`enum E = A | B` + `impl T for E via variants`", "**0 heap, 0 vtable**", "Closed sets of types known at compile time (ASTs, UI nodes, protocol frames)."],
              ["`any Trait` / `Array[any Trait]`", "Dynamic dispatch", "Open plugin registries or independently compiled heterogeneous collections."]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.8 Lexical Extensions (extend & using)
      // -----------------------------------------------------------------------
      {
        id: "extend-lexico",
        title: "Lexical Extensions (`extend` & `using`)",
        blocks: [
          {
            type: "concept",
            why: "Helper functions like `duration_from_ms(250)` or `megabytes(16)` clutter expressions, while global monkey-patching (as in classic Ruby) creates silent name collisions across unrelated libraries.",
            when: "Use `extend Type` for readable domain units (`.ms`, `.seconds`, `.kb`, `.percent_of`) or fluent text predicates (`extend StrView`, which automatically dispatches on owned `String` too).",
            how: "Extensions are **100% static and lexically scoped**: they exist only inside their defining module or where explicitly activated via `import` or `using`, compiling down to ordinary direct function calls."
          },
          {
            type: "table",
            caption: "Built-in lexical extensions in the standard library",
            headers: ["Module", "Extended type", "Key methods", "`no_alloc`"],
            rows: [
              ["`std.os.time`", "`Int64`", "`.ns`, `.us`, `.ms`, `.sec`/`.seconds`, `.min`/`.minutes`, `.hour`/`.hours`, `.day`/`.days` → `Duration`", "No *(clock/format)*"],
              ["`std.core.mem`", "`Int64`, `UInt64`", "`.kb`, `.mb`, `.gb` → bytes (`Int64` / `UInt64`)", "**Yes (100% `no_alloc`)**"],
              ["`std.text.string`", "`StrView` *(+ `String`)*", "29 fluent text helpers (`.trim`, `.starts_with?`, `.split_once`, `.to_i64`, etc.)", "No"],
              ["`std.text.unicode`", "`StrView` *(+ `String`)*", "8 Unicode helpers (UTF-8 scalars, case folding, NFC/NFD, UAX #29 graphemes)", "No"]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "lexical_extend.dm",
            code: "module ExtendDemo\nimport std.os.time\nimport std.core.mem\n\n# Scoped domain extensions — invisible outside unless activated with `using`\nmodule DomainUnits\n  extend Int64\n    pub def percent_of(total: Int64) -> Int64 = (total * self) / 100\n    pub def clamped(lo: Int64, hi: Int64) -> Int64\n      if self < lo then lo elsif self > hi then hi else self end\n    end\n  end\n\n  # Extending `StrView` automatically works on owned `String` too!\n  extend StrView\n    pub def blank? -> Bool = self.trim.empty?\n  end\nend\n\nusing DomainUnits\n\ndef main\n  timeout  = 5.seconds             # From `std.os.time`\n  backoff  = 250.ms\n  buf_size = 64.kb                 # From `std.core.mem` (no_alloc)\n  quota    = 2_u64.gb\n\n  tax      = 21.percent_of(1_000)  # => 210 (from `DomainUnits`)\n  level    = 150.clamped(0, 100)   # => 100\n  is_blank = (\"   \").blank?        # => true\n\n  puts \"timeout=#{timeout.humanize} backoff=#{backoff.as_ms}ms buf=#{buf_size} quota=#{quota}\"\n  puts \"tax=#{tax} level=#{level} blank=#{is_blank}\"\nend"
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
    cardSummary:
      "Achieve complete memory safety and data-race freedom without a garbage collector or lifetime annotations using five composable layers: value ownership, second-class views, lexical regions, generational pools, structured concurrency, and bare-metal no_alloc.",
    summary:
      "How Demantoid guarantees complete memory safety and data-race freedom without a Garbage Collector and without `<'a>` lifetime annotations: the 5 layers of Mutable Value Semantics (ownership/RAII, second-class views, lexical regions, generational pools, and structured concurrency), plus bare-metal `no_alloc` mode and all 6 supported architectures.",
    badges: ["5-Layer MVS", "RAII Drop", "2nd-Class Views", "task_scope", "no_alloc"],
    sections: [
      // -----------------------------------------------------------------------
      // 5.1 Why MVS?
      // -----------------------------------------------------------------------
      {
        id: "por-que-mvs",
        title: "Why MVS? Memory Safety Without GC or `<'a>` Lifetimes",
        blocks: [
          {
            type: "concept",
            why: "Systems programmers have long faced a three-way compromise: manual C/C++ pointers prone to use-after-free, a Garbage Collector with latency pauses and RAM overhead, or viral `<'a>` lifetime annotations across structs and traits.",
            when: "MVS is always active across every Demantoid program — reach for Layer 1 by default, and step up to Layers 2–5 or `no_alloc` only when your specific pattern (zero-copy parsing, request arenas, cyclic graphs, multi-core tasks, or bare metal) calls for it.",
            how: "Three simple local rules eliminate `<'a>` completely: persistent structs always own their fields, mutations (`mut`) are strictly non-aliasing, and borrowed views (`StrView`, `Bytes`, `view struct`) are second-class stack values that can never escape."
          },
          {
            type: "table",
            caption: "The 5-layer memory safety architecture + bare-metal `no_alloc`",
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
                "Zero-copy parsing and slicing over buffers and strings.",
                "**0** *(16B/8B in registers)*",
                "Dangling pointers and `<'a>` annotations on structs/signatures."
              ],
              [
                "**Layer 3 · Lexical Regions**",
                "`region do |arena| ... end`",
                "Phase-scoped scratch allocations (HTTP request, frame, AST).",
                "O(1) bump + O(1) bulk free",
                "Heap fragmentation and thousands of individual `free()` calls."
              ],
              [
                "**Layer 4 · Generational Pools**",
                "`Pool[T]` + `Handle[T]` *(8B, `Copy`)*",
                "Cyclic graphs, parent-linked trees, and UI scene graphs.",
                "Cache-contiguous + gen check",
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
                "`no_alloc`, `FixedArray[T, N]`, `std.core.*` (7 modules)",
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
            text: "Because MVS guarantees at compile time that two `mut` parameters never alias the same memory, the formal verifier ([Ch. 6](#guide/verificacion-formal)) lowers mutations to pure functional logic without separation logic, and the compiler ([Ch. 7](#guide/optimizacion-llvm)) emits `noalias`, `readonly`, and `nonnull dereferenceable` directly to LLVM 23 to unlock automatic SIMD vectorization."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 5.2 Layer 1: Ownership, mut, take, uses, and RAII
      // -----------------------------------------------------------------------
      {
        id: "capa1-propiedad-raii",
        title: "Layer 1: Value Ownership, `mut` Exclusivity, `take`, `uses`, and RAII",
        blocks: [
          {
            type: "concept",
            why: "Hidden aliasing between two mutable references is the root cause of iterator invalidation, corrupted invariants, and missed compiler optimizations; manual `free()`/`close()` calls leak on early returns.",
            when: "Every function signature and local resource uses Layer 1: read by default (`x: T`), mutate exclusively (`mut x: T`), move ownership (`take x: T`), declare method field access (`uses(...)`), and clean up deterministically with `impl Drop` or `defer`.",
            how: "Each non-`Copy` value has a single owner. `dm check` enforces non-aliasing on `mut` arguments, rejects use-after-`take`, and inserts deterministic LIFO `drop!` calls on every scope exit — including `return` and `try`."
          },
          {
            type: "table",
            caption: "The 4 parameter passing modes in MVS",
            headers: ["Mode", "Syntax", "Semantics", "Compiler guarantee (`dm check`)"],
            rows: [
              ["**Immutable borrow** *(default)*", "`def read(x: T)`", "Read-only access for the call duration; **0 copies, 0 moves**.", "You cannot mutate `x` or transfer it with `take`."],
              ["**Exclusive mutable borrow**", "`def edit!(mut x: T)`", "Modifies `x` in-place; requires writing `mut` at the call site too.", "**MVS Rule 3:** forbids passing `mut a` twice or mixing `mut a` with another borrow of `a`."],
              ["**Ownership transfer**", "`def consume(take x: T)`", "Transfers ownership to the callee; requires explicit `take` at the call site.", "Forbids using `x` afterward (*0 use-after-move*) and guarantees exactly 1 `drop!`."],
              ["**Partial field borrow**", "`def apply(uses(@cfg, mut @out))`", "Declares which receiver fields a method reads or mutates.", "Allows calling the method while mutating a disjoint field of `self`."]
            ]
          },
          {
            type: "h3",
            text: "Deterministic RAII (`Drop`), `defer`, and Explicit `take`"
          },
          {
            type: "code",
            lang: "dm",
            title: "layer1_raii_take.dm",
            code: "struct Resource\n  id: Int64\n  name: String\nend\n\nimpl Drop for Resource\n  def drop!\n    puts \"  [drop!] releasing ##{@id} (#{@name})\"\n  end\nend\n\ndef consume(take r: Resource) -> Int64\n  puts \"  [consume] exclusive owner of ##{r.id}\"\n  r.id\n  # `r.drop!` runs here exactly once (zero double-drop)\nend\n\ndef demo_raii\n  r1 = Resource.new(id: 1, name: \"outer\".to_string)\n  r2 = Resource.new(id: 2, name: \"moved\".to_string)\n  defer { puts \"  [defer] runs in LIFO order before r1 drops\" }\n\n  if true\n    _a = Resource.new(id: 3, name: \"inner_a\".to_string)\n    _b = Resource.new(id: 4, name: \"inner_b\".to_string)\n    # Exiting `if`: first #4 drops, then #3 drops\n  end\n\n  _ = consume(take r2)  # Ownership moved; #2 already dropped inside `consume`\n  puts \"r1 is still alive: ##{r1.id}\"\n  # Exiting `demo_raii`: `defer` runs, then `r1.drop!`\nend"
          },
          {
            type: "h3",
            text: "Partial Field Borrows with `uses(...)`"
          },
          {
            type: "p",
            text: "When a method only reads `@scale` while a loop updates elements of `@values`, annotating `uses(@scale)` proves to the compiler that the two fields are disjoint:"
          },
          {
            type: "code",
            lang: "dm",
            title: "layer1_uses_fields.dm",
            code: "struct Scene\n  scale: Float64\n  values: Array[Float64]\nend\n\nimpl Scene\n  pub def apply_scale(uses(@scale), mut v: Float64)\n    v = v * @scale\n  end\n\n  pub def scale_all!\n    n = @values.size.to_i64\n    for i in 0...n\n      val = @values[i]\n      apply_scale(mut val)  # Safe: `@scale` is disjoint from `@values`\n      @values[i] = val\n    end\n  end\nend"
          },
          {
            type: "p",
            text: "If you violate `mut` exclusivity, use a value after `take`, or mutate a field marked read-only in `uses(...)`, `dm check` catches every bug immediately:"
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

      // -----------------------------------------------------------------------
      // 5.3 Layer 2: Second-Class Views & Text ABI
      // -----------------------------------------------------------------------
      {
        id: "capa2-vistas-segunda-clase",
        title: "Layer 2: Second-Class Views (`StrView`, `Bytes`, `view struct`) and Text ABI",
        blocks: [
          {
            type: "concept",
            why: "Cloning strings or byte arrays just to parse a header or slice a log line wastes allocations, yet storing raw borrowed pointers inside long-lived structs causes dangling pointers unless you add `<'a>` lifetimes everywhere.",
            when: "Accept `StrView` or `Bytes` in read-only function parameters, group zero-copy parsed fields in a `view struct`, and use owned `mut String` (with inline SSO + COW) when building or storing persistent text.",
            how: "Views are **second-class**: `dm check` forbids storing them inside persistent structs (Rule 1) and forbids returning a view pointing into a dropped local (Rule 2) — giving 100% zero-copy safety with zero `<'a>` annotations."
          },
          {
            type: "table",
            caption: "Exact ABI layout of Demantoid's text types and byte views",
            headers: ["Type", "Size (64-bit / 32-bit)", "Ownership / `Copy`", "Internal details & optimizations"],
            rows: [
              [
                "`String`",
                "**24 B / 12 B**",
                "Exclusive owner (RAII `Drop`, mutable via `mut`)",
                "4-tag COW + **inline SSO** up to **23 B** (64-bit) / **11 B** (32-bit) with 0 `malloc`; `.rodata` Static; ARC Heap (O(1) `.clone`); Region; mutators (`String.new`, `String.with_capacity`, `<<`, `push!`, `clear!`, `reserve!`, `truncate!`); free `\\0` terminator (`String.as_cstr -> ffi.CStr`); auto-coerces to `StrView`."
              ],
              [
                "`StrView`",
                "**16 B / 8 B** `(ptr, len)`",
                "2nd-class view (`Copy`)",
                "Immutable UTF-8 slice (0 allocs); `s[a...b]` / `.slice_bytes(a, b)`; `.find`/`.rfind`; `extend StrView` methods auto-dispatch on `String`; heterogeneous lookup in `Map[String, V]`."
              ],
              [
                "`Bytes`",
                "**16 B / 8 B** `(ptr, len)`",
                "2nd-class view (`Copy`)",
                "Immutable slice of raw `UInt8` bytes; ideal for network parsers, crypto, and `no_alloc` binary protocols."
              ],
              [
                "`ffi.CStr`",
                "**8 B / 4 B** `const char *`",
                "FFI pointer (`Copy`)",
                "Strictly for C FFI (`std.os.ffi`). Call `String.as_cstr` (O(1), guaranteed `\\0`); convert `StrView` via `.to_string.as_cstr`."
              ]
            ]
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**MVS Rule 1 (no persistent views):** a normal `struct` can never hold `StrView`, `Bytes`, or `view struct` fields. Use `view struct` for stack-bound parse results, or store owned `String`, `Range[Size]` offsets, or `Handle[T]` in persistent structs.",
              "**MVS Rule 2 (no escaping local views):** a function may return a view derived from one of its parameters (`raw.trim`), but can never return a view pointing into a local variable that drops on return."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "layer2_zero_copy_views.dm",
            code: "# `view struct`: stack-bound aggregate of zero-copy views (zero `<'a>`)\nview struct LogLine\n  level: StrView\n  message: StrView\nend\n\n# Valid (Rule 2): returned views borrow directly from parameter `raw`\ndef parse_line(raw: StrView) -> LogLine?\n  level, msg = raw.split_once(':') or return nil\n  Some(LogLine.new(level: level.trim, message: msg.trim))\nend\n\n# Owned `mut String`: builds in-place with SSO/COW and returns directly\ndef format_event(level: StrView, detail: StrView) -> String\n  mut out = String.with_capacity(64)\n  out << \"[\" << level << \"] \" << detail\n  out\nend\n\ndef demo_views\n  owned_line = \"WARN: elevated latency on node-3\".to_string\n  # Automatic `String -> StrView` coercion (0 copies)\n  if parsed = parse_line(owned_line)\n    puts format_event(parsed.level, parsed.message)\n  end\nend"
          },
          {
            type: "compare",
            leftTitle: "views_violated.dm (invalid)",
            leftLang: "dm",
            leftCode: "# Rule 1 violation: persistent `struct` storing `StrView`\nstruct InvalidUser\n  name: StrView\n  age: Int64\nend\n\n# Rule 2 violation: escaping a view of a local variable\ndef escape_view -> StrView\n  mut local = String.new\n  local.push!(\"temporary\")\n  local[0...4]  # `local` drops on return -> dangling view!\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check views_violated.dm\nerror: persistent struct `InvalidUser` cannot store second-class view field `name` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `InvalidUser` as `view struct`\n  --> views_violated.dm:3:3\n   |\n  3|   name: StrView\n   |   ^^^^^^^^^^^^^\nerror: cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter\n  --> views_violated.dm:11:3\n   |\n 11|   local[0...4]\n   |   ^^^^^^^^^^^^"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 5.4 Layer 3: Lexical Regions
      // -----------------------------------------------------------------------
      {
        id: "capa3-regiones",
        title: "Layer 3: Lexical Regions (`region do |arena| ... end`)",
        blocks: [
          {
            type: "concept",
            why: "Programs that run in phases (serving an HTTP request, rendering a frame, compiling a file) waste CPU cycles and fragment the heap when allocating and freeing hundreds of short-lived strings individually.",
            when: "Wrap a well-bounded processing phase in `region do |arena| ... end` whenever many temporary strings share the exact same lifetime and can all be discarded together.",
            how: "`arena.alloc_string(...)` bumps a contiguous linear pointer in O(1) for tight L1/L2 cache locality; upon exiting the block (even via `return` or `try`), the entire arena is reclaimed in one O(1) bulk operation."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**O(1) bump allocation:** `arena.alloc_string(...)` advances a linear cursor without general-purpose allocator lock contention.",
              "**Live telemetry:** `arena.used` reports total bytes consumed inside the active region.",
              "**O(1) deterministic bulk free:** reaching `end` frees all scratch memory at once with zero GC pauses."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "layer3_phase_region.dm",
            code: "def handle_request(id: Int64, route: StrView) -> Int64\n  phase_bytes: UInt64 = 0_u64\n\n  region do |arena|\n    # All scratch strings share this request's lexical phase\n    tag    = arena.alloc_string(\"req-#{id}:#{route}\")\n    header = arena.alloc_string(\"X-Trace: #{tag}\")\n    phase_bytes = arena.used\n    puts \"[region] #{header} (used=#{phase_bytes}B)\"\n  end  # Entire arena reclaimed here in O(1)\n\n  phase_bytes.to_i64\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Need a heap-free bump arena in `no_alloc` mode?",
            text: "For bare-metal code where even `region` is forbidden, `std.core.mem` provides `BumpArena256` (backed by a stack `FixedArray[UInt8, 256]`) with verified alignment `alloc_aligned!` and secure wiping `reset_secure!`."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 5.5 Layer 4: Generational Pools
      // -----------------------------------------------------------------------
      {
        id: "capa4-pools-generacionales",
        title: "Layer 4: Generational Pools (`Pool[T]` + `Handle[T]`)",
        blocks: [
          {
            type: "concept",
            why: "Strict tree ownership (Layer 1) cannot express cyclic directed graphs, doubly linked structures, or parent-child UI trees — while reference counting (`Rc<RefCell<T>>`) leaks cycles and scatters nodes across the heap.",
            when: "Use `Pool[T]` + `Handle[T]` for graphs, ASTs with back-references, game entities, or scene trees where multiple nodes need non-owning references to one another.",
            how: "`Pool[T]` owns all nodes in a cache-contiguous array with RAII cleanup. Each `Handle[T]` is an 8-byte `Copy` pair `(index: UInt32, generation: UInt32)`: removing a node bumps its slot generation so stale handles return `false` from `pool.contains?(h)` in O(1) with zero ABA bugs."
          },
          {
            type: "code",
            lang: "dm",
            title: "layer4_graph_pool.dm",
            code: "struct GraphNode\n  label: String\n  neighbors: Array[Handle[GraphNode]]\nend\n\ndef demo_cyclic_graph\n  graph = Pool[GraphNode].new\n\n  # O(1) inserts returning 8-byte `Copy` generational handles\n  api  = graph.insert!(GraphNode.new(label: \"API\".to_string, neighbors: []))\n  auth = graph.insert!(GraphNode.new(label: \"Auth\".to_string, neighbors: []))\n  db   = graph.insert!(GraphNode.new(label: \"DB\".to_string, neighbors: []))\n\n  # Cyclic edges: API -> Auth -> DB -> API (0 reference cycles, 0 `<'a>`)\n  graph[api].neighbors.push!(auth)\n  graph[auth].neighbors.push!(db)\n  graph[db].neighbors.push!(api)\n\n  # O(1) removal increments the slot generation immediately\n  graph.remove!(auth)\n\n  for h in graph[api].neighbors\n    if graph.contains?(h)\n      puts \"Live neighbor: #{graph[h].label}\"\n    else\n      puts \"Stale handle safely detected (generation mismatch)\"\n    end\n  end\n  # `graph` frees all remaining nodes and their Strings on scope exit\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 5.6 Layer 5: Structured Concurrency & std.sync.*
      // -----------------------------------------------------------------------
      {
        id: "capa5-concurrencia-sincronizacion",
        title: "Layer 5: Structured Concurrency (`task_scope`) and `std.sync.*`",
        blocks: [
          {
            type: "concept",
            why: "Detached background threads can outlive stack variables they borrow, leak on early returns, and trigger silent data races on shared mutable state.",
            when: "Use `task_scope do |s| ... end` for fork-join CPU parallelism, `Channel[T]` for message passing, `AtomicI64`/`Locked[T]`/`OnceCell[T]` for shared state, and `std.sync.reactor` (`PollSet`, `TimerQueue`, `CancelToken`) for event-driven I/O loops.",
            how: "Every `s.spawn { ... }` runs on a real OS thread (`pthreads`) bound to the lexical `task_scope`: unjoined tasks are automatically awaited before leaving the block, and all synchronization primitives clean up via RAII `Drop`."
          },
          {
            type: "table",
            caption: "Concurrency and synchronization primitives in `std.sync.*`",
            headers: ["Primitive", "Module", "When to use it"],
            rows: [
              ["`task_scope` + `s.spawn` / `.join`", "Language *(pthreads)*", "Structured fork-join parallelism with guaranteed auto-join on scope exit."],
              ["`Channel[T]` / `ChannelI64` / `ChannelStr`", "`std.sync.channel`", "Thread-safe bounded or unbounded MPMC message queues with RAII `Drop`."],
              ["`Mutex` / `RwLock` / `Condvar` / `Barrier` / `Semaphore`", "`std.sync.mutex`", "POSIX locks, multi-reader locks, timed waits, generational barriers, and permits."],
              ["`Locked[T: Clone]` / `OnceCell[T: Clone]`", "`std.sync.mutex`", "Mutex-guarded shared values (`get_copy`, `set!`, `swap!`) and thread-safe one-time init."],
              ["`AtomicI64` / `AtomicBool` / `fence!`", "`std.sync.atomic`", "Lock-free C11 hardware atomics (`RELAXED`, `ACQUIRE`, `RELEASE`, `ACQ_REL`, `SEQ_CST`)."],
              ["`PollSet` + `TimerQueue` + `CancelToken`", "`std.sync.reactor`", "Multi-FD `poll(2)` reactor, O(log N) min-heap timers, and atomic cooperative cancellation."]
            ]
          },
          {
            type: "h3",
            text: "Example 1: Producer-Consumer with `task_scope`, `Channel[T]`, `AtomicI64`, and `Locked[T]`"
          },
          {
            type: "code",
            lang: "dm",
            title: "layer5_producer_consumer.dm",
            code: "module ConcurrencyDemo\nimport std.prelude\nimport std.sync.channel\nimport std.sync.mutex\nimport std.sync.atomic\nimport std.sync.reactor\n\ndef demo_producer_consumer\n  ch        = Channel[Int64].bounded(8)\n  processed = AtomicI64.new(0)\n  latest    = Locked[String].new(take \"none\".to_string)\n  config    = OnceCell[String].new\n  cancel    = CancelToken.new\n\n  total_sum = task_scope do |s|\n    prod = s.spawn do\n      _ = config.get_or_init!(take \"v1-prod\".to_string)\n      for i in 1..5\n        break if cancel.cancelled?\n        _ = ch.send!(take i)\n      end\n      ch.close!\n      5\n    end\n\n    cons = s.spawn do\n      acc = 0\n      while true\n        if v = ch.recv!\n          acc += v\n          processed.fetch_add!(1)\n          latest.set!(take \"item-#{v}\")\n        else\n          break\n        end\n      end\n      acc\n    end\n\n    _ = prod.join\n    cons.join\n  end  # Every thread joined; `ch`, `processed`, `latest`, `config`, `cancel` drop via RAII\n\n  cfg_val = config.get ?? \"n/a\".to_string\n  puts \"sum=#{total_sum} processed=#{processed.load} latest=#{latest.get_copy} cfg=#{cfg_val}\"\nend"
          },
          {
            type: "h3",
            text: "Example 2: Event-Driven I/O Reactor (`PollSet` + `TimerQueue` + `CancelToken`)"
          },
          {
            type: "code",
            lang: "dm",
            title: "layer5_reactor_timers.dm",
            code: "import std.sync.reactor\n\ndef reactor_loop(socket_fd: Int32, cancel: CancelToken)\n  poller = PollSet.new\n  poller.register!(socket_fd, POLL_IN)\n\n  timers = TimerQueue.new\n  _ = timers.schedule_after_ms!(250)\n\n  while !cancel.cancelled?\n    wait_ms = reactor.effective_timeout_ms(1_000, timers.next_deadline_ms)\n    if events = poller.poll!(wait_ms)\n      for ev in events\n        puts \"FD #{ev.fd} ready for reading\" if ev.readable?\n      end\n    end\n    for tid in timers.pop_expired!\n      puts \"Timer ##{tid} expired\"\n    end\n  end\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 5.7 Bare-Metal no_alloc & 6 Architectures
      // -----------------------------------------------------------------------
      {
        id: "modo-no-alloc-y-targets",
        title: "Bare-Metal `no_alloc` Mode and 6 Cross-Compilation Targets",
        blocks: [
          {
            type: "concept",
            why: "In OS kernels, interrupt handlers (IRQs), audio DSP, microcontrollers, and allocator-free Wasm32, a single hidden `malloc` — such as an accidental string interpolation — can crash or blow hard real-time budgets.",
            when: "Add `no_alloc` right under `module MyDriver` whenever a module must run in 100% stack/static memory with zero dynamic heap allocation.",
            how: "`dm check` statically rejects every heap constructor, mutator, interpolation, or heap-allocating callee, and propagates `nofree`/`nosync` to LLVM 23 across all 6 cross-compilation targets."
          },
          {
            type: "table",
            caption: "Allowed vs forbidden constructs inside a `no_alloc` module",
            headers: ["Allowed in `no_alloc` (0 heap)", "Forbidden in `no_alloc` (rejected by `dm check`)"],
            rows: [
              ["All scalars (`Int8..128`, `UInt8..128`, `Size`, `USize`, `Float16/32/64`, `Bool`, `Char`)", "`Array[T].new`, `.push!`, `.resize!`, `.map`, `.select`"],
              ["`FixedArray[T, N]`, `struct`, `enum`, `Option[T]`, `Result[T, E]`, tuples", "`String.new`/mutators/`clone`, dynamic concatenation, and `\"#{expr}\"` interpolation"],
              ["2nd-class views: `StrView`, `Bytes`, `ffi.CStr`, `view struct`, `view def`, `.rodata` literals", "`Map[K, V]`, `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `Pool[T]`, `{ k => v }` literals"],
              ["All **7 `std.core.*` modules** (`bits`, `checksum`, `cpu`, `endian`, `mem`, `mmio`, `simd`) and `std.math.decimal`", "`region do |arena|`, `Math.fmt_f64`, `Env.get`, `Ffi.string_from_ptr`"],
              ["Static structures in `std.core.mem` (`RingBuf64/256`, `FixedPool64`, `BumpArena256`, `64.kb`) and `std.core.cpu` (`spin_hint`, `cycles`, `backoff_next`)", "Any function or method inferred to allocate on the heap"]
            ]
          },
          {
            type: "h3",
            text: "Valid `no_alloc` Example vs Rejected Heap Allocations"
          },
          {
            type: "code",
            lang: "dm",
            title: "no_alloc_backoff_crc.dm",
            code: "module SensorDriver\n  no_alloc\n\nimport std.core.cpu\nimport std.core.checksum\nimport std.core.mem\n\npub def wait_ready(max_spins: UInt64) -> UInt64\n  spins: UInt64 = 1_u64\n  t0 = cpu.cycles\n  while spins < max_spins\n    cpu.spin_pause(spins)\n    spins = cpu.backoff_next(spins, max_spins)\n  end\n  cpu.cycles - t0\nend\n\npub def frame_crc(frame: Bytes) -> UInt32\n  # Uses hardware SSE4.2/ARMv8 CRC32C via `dispatch cpu` — 0 heap\n  checksum.crc32c(frame)\nend"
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
            type: "table",
            caption: "All 6 LLVM 23 cross-compilation targets (`dm build --target <arch>`)",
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
          "`FixedArray[UInt8, 256]`, `StrView`, `Bytes`, `view struct`, and all 7 `std.core.*` modules (including `std.core.cpu` and `std.core.mem`)",
          "`m = Map[String, Int64].new`"
        ],
        answerIndex: 2,
        explanation:
          "Inside `no_alloc`, any heap-allocating construct or operation (`String.new`/mutators/`clone`, `Array`, `Map`, dynamic interpolation) is rejected by `dm check`. In contrast, `FixedArray`, `StrView`/`Bytes` views, `view struct`, all 7 `std.core.*` modules, and `std.math.decimal` are 100% heap-free."
      }
    ]
  }
];
