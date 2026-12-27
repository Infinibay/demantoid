// Demantoid Interactive Documentation — Block 7 (Testing, Tooling & Cookbook)
// Chapters 7.1, 7.2, 7.3
// Auto-loaded before `data/en/guide.js` via <script src="data/en/block7.js"></script>

window.DEMANTOID_BLOCK7_EN = [
  // ===========================================================================
  // CHAPTER 7.1: PRODUCTION TESTING — RSPEC BDD, TYPED FACTORIES & ZERO-OVERHEAD MOCKS
  // ===========================================================================
  {
    slug: "testing-bdd-factories-mocks",
    part: "bloque-7",
    number: "7.1",
    title: "Production Testing: RSpec BDD, Typed Factories & Zero-Overhead Mocks",
    shortTitle: "BDD, Factories & Mocks",
    level: "Intermediate",
    readMinutes: 16,
    cardSummary:
      "Ship production suites with native `dm test` discovery, RSpec-style BDD (`describe`/`context`/`it`/`expect`), typed factories, and zero-overhead mocks/spies/trait doubles.",
    summary:
      "Complete testing architecture in Demantoid: automatic `dm test` discovery (`*_test.dm`, `*_spec.dm`, `--filter`, `#[cfg(test)]`), classic `std.test` assertions, the RSpec-style BDD DSL with fluent `expect(val)` matchers and custom `Matcher[T]`, typed `factory T` builders with sequences/traits/transients, and zero-overhead native mocks, stubs, spies, and compile-time trait doubles grounded in `examples/07_rspec_factories_and_mocks_spec.dm`.",
    badges: ["dm test", "RSpec BDD", "Factories", "Zero-Overhead Mocks"],
    sections: [
      {
        id: "dm-test-and-assertions",
        title: "Native Discovery with `dm test` and Classic `std.test` Assertions",
        blocks: [
          {
            type: "concept",
            why: "External test runners drift out of sync with compiler diagnostics, leak test scaffolding into release binaries, and slow down edit-compile-test feedback loops.",
            when: "Use `dm test` for every unit, integration, and spec suite (`*_test.dm` and `*_spec.dm`), and reach for classic `std.test` assertions when writing lean, fast regression tests.",
            how: "`dm test` recursively discovers `*_test.dm` and `*_spec.dm`, enables `#[cfg(test)]`, compiles natively via LLVM 23 (default `-O1`), and strips all `#[cfg(test)]` code from production builds."
          },
          {
            type: "p",
            text: "`dm test` walks `tests/` (or any directory/file passed on the CLI, defaulting to the project layout in optional `demantoid.toml`), automatically ignoring `target/`, `.git`, and `node_modules`. Suites compile and execute **in parallel** via LLVM 23 at `-O1` by default (configurable with `-O0`..`-O3` and `--contracts=always|debug|off`), support `--filter <pattern>` (`DM_TEST_FILTER`) and snapshot testing (`test.expect_snapshot!` with `--update-snapshots`), and capture `stdout`/`stderr` on failure (set `DM_BACKTRACE=1` for native panic stack traces). When you only need fast type and MVS validation of test code, pass `dm check --test`."
          },
          {
            type: "table",
            caption: "Classic typed assertions in `std.test` (`std/test.dm`)",
            headers: ["Helper", "Signature", "Failure Behavior / Notes"],
            rows: [
              ["`test.eq!`", "`eq![T: Equatable + Printable](actual: T, expected: T)`", "Fails printing `expected` and `got` when `!actual.equals?(expected)`."],
              ["`test.ne!`", "`ne![T: Equatable + Printable](actual: T, unexpected: T)`", "Fails when `actual.equals?(unexpected)`."],
              ["`test.approx!`", "`approx!(actual: Float64, expected: Float64, eps: Float64)`", "Fails if `|actual - expected| > eps`, `eps < 0`, or any operand is `NaN`."],
              ["`test.true!`", "`true!(cond: Bool, label: StrView)`", "Fails with `label` if `!cond`."],
              ["`test.false!`", "`false!(cond: Bool, label: StrView)`", "Fails with `label` if `cond`."],
              ["`test.ok!`", "`ok![T, E: Printable](res: Result[T, E]) -> T`", "Returns `v` on `Ok(v)` or fails printing `Err(e.to_s)`."],
              ["`test.err!`", "`err![T, E](res: Result[T, E]) -> E`", "Returns `e` on `Err(e)` or fails if given `Ok`."],
              ["`test.some!`", "`some![T](opt: Option[T]) -> T`", "Returns `v` on `Some(v)` or fails on `None`."],
              ["`test.none!`", "`none![T](opt: Option[T])`", "Asserts `opt.none?` and fails if `Some(...)`."],
              ["`test.expect_snapshot!`", "`expect_snapshot!(name: StrView, actual: StrView)`", "Compares `actual` against `__snapshots__/<name>.snap` and updates with `--update-snapshots` (`DM_UPDATE_SNAPSHOTS=1`)."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Lean unit test with classic `std.test` assertions (`tests/math_suite_test.dm`)",
            code: "module MathSuiteTest\n\nimport std.test\nimport std.math\n\ndef parse_port(raw: StrView) -> Result[Int64, String]\n  if raw == \"8080\"\n    Ok(8080)\n  else\n    Err(\"unsupported port: #{raw}\")\n  end\nend\n\ndef main\n  test.eq!(math.gcd(48, 18), 6)\n  test.ne!(math.clamp_i64(150, 0, 100), 150)\n  test.approx!(math.sqrt(2.0), 1.41421356, 1.0e-6)\n  test.true!(math.is_prime?(97), \"97 must be prime\")\n  test.false!(math.is_prime?(98), \"98 is composite\")\n\n  port = test.ok!(parse_port(\"8080\"))\n  test.eq!(port, 8080)\n  err_msg = test.err!(parse_port(\"9999\"))\n  test.true!(err_msg.contains?(\"9999\"), \"error includes bad port\")\n\n  val = test.some!(Some(42))\n  test.eq!(val, 42)\n  test.none!(None)\n\n  # Snapshot testing (creates/updates __snapshots__/port_report.snap with --update-snapshots)\n  test.expect_snapshot!(\"port_report\", \"port=#{port} status=ok\")\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Running, filtering, and type-checking test suites",
            code: "# Discover and run every *_test.dm and *_spec.dm under tests/\ndm test tests/\n\n# Run only examples matching a substring (sets DM_TEST_FILTER)\ndm test examples/07_rspec_factories_and_mocks_spec.dm --filter \"Factories\"\n\n# Run the full suite at -O2, update snapshots, or type-check #[cfg(test)] code\ndm test -O2\ndm test --update-snapshots\ndm check --test src/billing.dm"
          },
          {
            type: "callout",
            kind: "info",
            title: "First-run `expect_snapshot!` behavior & mixing `describe` inside source files",
            text: "**Snapshots locally & in CI:** `test.expect_snapshot!(name, actual)` compares against `__snapshots__/<name>.snap` (creating the baseline on first run if missing; once committed to git, any drift fails CI unless `dm test --update-snapshots` or `DM_UPDATE_SNAPSHOTS=1` is explicitly passed). **Co-locating specs with source code:** `#[cfg(test)] describe ... end` blocks can live either in dedicated `*_spec.dm` / `*_test.dm` files or directly inside regular `src/*.dm` modules — `dm build` strips them completely from release binaries."
          }
        ]
      },
      {
        id: "rspec-bdd-and-matchers",
        title: "RSpec-Style BDD DSL, Fluent `expect(...)` & Custom `Matcher[T]`",
        blocks: [
          {
            type: "concept",
            why: "Flat assertion scripts abort on the first failure, hide domain structure, and skip teardown hooks when an assertion fails.",
            when: "Use the ambient RSpec BDD DSL (`describe`, `context`, `it`, `expect`) for behavioral specs, lifecycle hooks, and readable failure reports.",
            how: "Each `it` block records soft expectation failures, runs `before_each`/`after_each` in parent-to-child / child-to-parent order, and automatically tears down any mock scope before advancing to the next example."
          },
          {
            type: "p",
            text: "Demantoid ships a first-class RSpec-style BDD DSL directly in `std.test` and the compiler's `#[cfg(test)]` lowering. Organize suites with nested `describe` and `context` groups, mark work-in-progress specs with `xit` or `pending`, and attach deterministic lifecycle hooks with `before_all`, `after_all`, `before_each`, and `after_each`."
          },
          {
            type: "table",
            caption: "Fluent `expect(val)` matchers in `std.test`",
            headers: ["Category", "Matchers", "Behavior"],
            rows: [
              ["**Equality & Order**", "`to_eq`, `not_to_eq`, `to_be_gt`, `to_be_ge`, `to_be_lt`, `to_be_le`, `to_be_between(lo, hi)`", "Chainable assertions for `Equatable`/`Comparable` values."],
              ["**Booleans & Floats**", "`to_be_true`, `to_be_false`, `to_approx(expected, eps)`, `to_be_nan`, `not_to_be_nan`", "NaN-safe floating-point epsilon checks and boolean assertions."],
              ["**Strings & Collections**", "`to_contain`, `not_to_contain`, `to_start_with`, `to_end_with`, `to_be_empty`, `not_to_be_empty`, `to_have_len`, `to_include`", "Expressive substring, prefix/suffix, length, and element membership checks."],
              ["**ADTs (`Option` / `Result`)**", "`to_be_some`, `to_be_none`, `to_be_some_eq`, `to_be_ok`, `to_be_err`, `to_be_ok_eq`", "Zero-boilerplate assertions on `Option[T]` and `Result[T, E]`."],
              ["**Predicates & Custom**", "`to_satisfy(desc, pred)`, `not_to_satisfy(desc, pred)`, `trait Matcher[T]` + `test.expect_to_match` / `test.expect_not_to_match`", "Inline `Fn(T) -> Bool` checks or reusable typed domain matchers."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "RSpec BDD groups, hooks, fluent `expect`, and custom `trait Matcher[T]`",
            code: "module BillingSpec\n\nimport std.test\n\nstruct MultipleOfMatcher\n  divisor: Int64\nend\n\nimpl Matcher[Int64] for MultipleOfMatcher\n  pub def matches?(actual: Int64) -> Bool = (actual % @divisor) == 0\n  pub def failure_message(actual: Int64) -> String = \"expected #{actual} to be a multiple of #{@divisor}\"\n  pub def negated_failure_message(actual: Int64) -> String = \"expected #{actual} not to be a multiple of #{@divisor}\"\nend\n\ndef be_multiple_of(d: Int64) -> MultipleOfMatcher\n  MultipleOfMatcher.new(divisor: d)\nend\n\n#[cfg(test)]\ndescribe \"Invoice pricing\" do\n  before_all do\n    # One-time fixture initialization for this group\n  end\n\n  context \"with valid line items\" do\n    it \"evaluates fluent expectations and custom matchers\" do\n      expect(120).to_be_gt(100).to_be_between(100, 150)\n      expect(\"INV-2026-001\").to_contain(\"2026\")\n      expect(Ok(200)).to_be_ok\n      expect(Some(42)).to_be_some\n      expect(42).to_satisfy(\"even and positive\", |x| x > 0 && (x % 2) == 0)\n      test.expect_to_match(120, be_multiple_of(12))\n      test.expect_not_to_match(125, be_multiple_of(12))\n    end\n\n    xit \"handles multi-currency FX rounding\" do\n      expect(1).to_eq(2)\n    end\n\n    pending \"supports VAT reverse-charge rules\"\n  end\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Deterministic hook ordering, soft failures vs `assert`, and MVS fixtures",
            text: "**Lifecycle & failing hooks:** `before_each` hooks execute **outer → inner** (parent to child) while `after_each` and `after_all` execute **inner → outer** (LIFO). If `before_each` fails, the `it` body is skipped while `after_each` still runs for teardown. **`expect(...)` vs hard `assert`:** prefer `expect(...)` inside `it` — it records soft failures so `after_each` and subsequent examples keep running, whereas a hard `assert` traps immediately. **Sharing fixtures under MVS:** avoid shared mutable globals; use helper/factory functions that return fresh owned structs per `it`, or reset owned fixture state deterministically inside `before_each`."
          }
        ]
      },
      {
        id: "typed-factories",
        title: "Typed Factories (`factory T`, Sequences, Transients & Composable Traits)",
        blocks: [
          {
            type: "concept",
            why: "Hand-constructing deeply nested structs in every test creates brittle boilerplate that breaks across dozens of specs whenever a struct gains a field.",
            when: "Define `#[cfg(test)] factory T do ... end` for domain structs and compose test scenarios via `trait :name`, `transient`, and keyword overrides.",
            how: "The compiler type-checks every field, sequence, transient, and `after_build` hook against `T`'s real definition and strips factory code completely from non-test builds."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`sequence(:field) { |n| ... }` / `{ |n, ctx| ... }`:** monotonic per-field counters resettable via `Factory.reset_sequences!`.",
              "**`transient do ... end`:** virtual build-time parameters (such as `domain` or `tag_count`) accessible via `ctx` in sequences and `after_build` hooks without polluting the struct.",
              "**Composable `trait :name do ... end`:** stack multiple traits in one call (`User.factory(:admin, :with_tags, tag_count: 2)`).",
              "**Lazy associations & inheritance:** embed `{ Factory.build(Org) }` or specialize a parent factory with `factory :super_admin, User, parent: User do ... end`.",
              "**Bulk builders:** `Factory.build(T, ...)`, `T.factory(...)`, `Factory.build_list(T, count, ...)`, and `(a, b) = Factory.build_pair(T)`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Typed factories with sequences, transients, traits, and `parent:` (`examples/07_rspec_factories_and_mocks_spec.dm`)",
            code: "#[cfg(test)]\nfactory Org do\n  sequence(:id) { |n| n * 10 }\n  name \"Demantoid Labs\"\nend\n\n#[cfg(test)]\nfactory User do\n  sequence(:id) { |n| n }\n  sequence(:email) { |n, ctx| \"user#{n}@#{ctx.domain}\" }\n  name   \"  Alice  \"\n  role   Role::Member\n  active true\n  tags   []\n\n  transient do\n    domain \"example.com\"\n    tag_count 0\n  end\n\n  trait :admin do\n    role Role::Admin\n    name \"  Admin  \"\n  end\n\n  trait :with_tags do\n    after_build do |mut u, ctx|\n      i = 0\n      while i < ctx.tag_count\n        u.tags.push!(\"tag-#{i}\")\n        i += 1\n      end\n    end\n  end\n\n  org { Factory.build(Org) }\n  after_build { |mut u| u.normalize! }\nend\n\n#[cfg(test)]\nfactory :super_admin, User, parent: User do\n  role Role::SuperAdmin\n  active true\nend\n\n# Usage inside `it`:\n# Factory.reset_sequences!\n# u1 = Factory.build(User)                                          # id=1, email=\"user1@example.com\", name=\"Alice\"\n# u2 = User.factory(:admin, :with_tags, domain: \"demantoid.dev\", tag_count: 2)\n# batch = Factory.build_list(User, 4, :with_tags, tag_count: 3)\n# (p1, p2) = Factory.build_pair(User)"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Sequence persistence & trait override precedence",
            text: "`sequence(:field)` counters persist monotonically across specs in the same test run — call `Factory.reset_sequences!` inside `before_each` whenever tests assert deterministic IDs independent of execution order. When stacking multiple traits that set the same field (`User.factory(:member, :admin)`), **later traits override earlier ones**, and explicit keyword overrides always take final precedence."
          }
        ]
      },
      {
        id: "zero-overhead-mocks",
        title: "Zero-Overhead Native Mocks, Stubs, Spies & Compile-Time Trait Doubles",
        blocks: [
          {
            type: "concept",
            why: "In most systems languages, mocking forces you to wrap every dependency in heap-allocated trait objects or virtual tables—paying runtime overhead in production just to stay testable.",
            when: "Use native `allow`, `expect_call`, `expect_no_call`, `spy`, and `mock(Trait)` whenever you need deterministic clocks, fault injection, FFI stubs, or interaction checks.",
            how: "Mock dispatch hooks are emitted ONLY under `#[cfg(test)]`. Production builds (`dm build` / `dm run`) contain **0 bytes and 0 branches** of mocking infrastructure, and even `#[repr(C)]` structs preserve their exact C ABI size under test."
          },
          {
            type: "p",
            text: "Demantoid's native mocking engine supports **5 target kinds**, full argument matchers (`any_arg`, `in_range(a..b)`, `matching { |x| ... }`), cardinalities (`.once`, `.twice`, `.never`, `.at_least(n)`, `.at_most(n)`), strict call ordering (`.ordered` / `in_order do ... end`), and scoped isolation (`with_mocks do ... end`). Every `it` block automatically clears its mock scope on exit, so stubs never leak between tests."
          },
          {
            type: "table",
            caption: "All 5 native mock targets and their MVS/ABI guarantees",
            headers: ["Target Kind", "Syntax Example", "Key Guarantee"],
            rows: [
              ["**1. Free / `extern_spec` fn**", "`allow(libc.abs).with(-13_i32).to_return(777_i32)`", "Non-matching arguments fall through to the real function."],
              ["**2. Static / Clock method**", "`allow(Clock.monotonic_ns).to_return_sequence([1000, 2000, 5000])`", "Deterministic time; repeats the last element once exhausted."],
              ["**3. Any instance (`Type#method`)**", "`spy(AhciController#mmio_write!)` + `expect_call(...).once`", "Spies run the real implementation while recording & verifying calls."],
              ["**4. Concrete instance (`val.method`)**", "`allow(bus_a.ecam_read).to_return(0x1234_5678_u64)`", "Affects `bus_a` only (not `bus_b`), survives `take bus_a`, and keeps `#[repr(C)]` layout intact."],
              ["**5. Compile-time trait double**", "`store = mock(BlockStore) do |m| ... end`", "Synthesizes a monomorphized struct implementing `BlockStore` with zero heap boxing."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Deterministic clocks, MVS-safe instance stubs, spies, `in_order`, and `mock(Trait)` (`examples/07_rspec_factories_and_mocks_spec.dm`)",
            code: "#[cfg(test)]\ndescribe \"Factories & Native Mocks\" do\n  it \"supports MVS-safe instance mocking, Clock sequences, and compile-time trait doubles\" do\n    # 1. Deterministic monotonic clock sequence\n    allow(Clock.monotonic_ns).to_return_sequence([1000, 2000, 5000])\n    expect(Clock.monotonic_ns).to_eq(1000)\n    expect(Clock.monotonic_ns).to_eq(2000)\n    expect(Clock.monotonic_ns).to_eq(5000)\n\n    # 2. Concrete instance mocking: stubs `bus_a` while `bus_b` runs real code\n    bus_a = PciBus.new_q35\n    bus_b = PciBus.new_q35\n    allow(bus_a.ecam_read).to_return(0x1234_5678_u64)\n    expect(bus_a.ecam_read(0xE000_0000_u64, 4_u32)).to_eq(0x1234_5678_u64)\n    expect(bus_b.ecam_read(0xE000_0000_u64, 4_u32)).to_eq(0x29C0_8086_u64)\n\n    # 3. Compile-time trait double: zero vtable, zero production cost\n    store = mock(BlockStore) do |m|\n      m.allow(:sector_size).to_return(512_u64)\n      m.expect(:read_sector).with(0_u64).once.and_return(Ok(0xAA55))\n      m.expect(:flush!).never\n    end\n    expect(boot_sector(store)).to_be_ok_eq(0xAA55)\n  end\n\n  it \"verifies spies, argument matchers, and strict call ordering\" do\n    with_mocks do\n      spy(AhciController#mmio_write!)\n      in_order do\n        expect_call(AhciController#mmio_write!).with(0xC002_0004_u64, 4_u32, any_arg).once\n        expect_no_call(dangerous_reset)\n      end\n      mut ahci = AhciController.new(writes: 0)\n      ahci.mmio_write!(0xC002_0004_u64, 4_u32, 0xDEADBEEF_u64)\n      expect(ahci.writes).to_eq(1)\n    end\n  end\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "When expectations are verified, unstubbed methods & concurrency",
            text: "**Automatic verification on exit:** expectations (`expect_call`, `expect_no_call`, `in_order`) are verified at the end of `it` or `with_mocks do ... end` — if an expected method was **never called**, called too many times, or invoked out of `in_order`, the spec fails with expected vs actual counts. **Unstubbed methods:** calling an unstubbed method on a `mock(Trait)` double fails the test clearly (whereas `allow` on a real function or instance falls through to the real implementation for non-matching arguments). **MVS & concurrency:** instance mocks survive `take` ownership moves and remain isolated per test; avoid sharing unsynchronized mock state across `task_scope` worker threads."
          },
          {
            type: "callout",
            kind: "verified",
            title: "Verified at `-O3` and 0 bytes in production",
            text: "Even when you run `dm test -O3`, LLVM never optimizes away active test stubs. Meanwhile, `dm build -O3` compiles without `#[cfg(test)]`, so production binaries pay literally **0 bytes of struct size and 0 branches of dispatch overhead**."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Which file naming patterns does `dm test` discover automatically?",
        options: [
          "Only `test_*.dm` inside `src/`",
          "`*_test.dm` and `*_spec.dm` recursively (ignoring `target/`, `.git`, and `node_modules`)",
          "Any `.dm` file containing a `main` function",
          "Only files listed manually in `demantoid.toml`"
        ],
        answerIndex: 1,
        explanation:
          "`dm test` recursively discovers both `*_test.dm` and `*_spec.dm` files, enables `#[cfg(test)]`, and compiles them natively via LLVM 23 (default `-O1`)."
      },
      {
        question: "What is the purpose of a `transient do ... end` block inside a `factory T` definition?",
        options: [
          "It allocates the struct in a temporary `region` arena",
          "It declares build-time helper parameters accessible via `ctx` in sequences and `after_build` hooks without adding fields to `T`",
          "It marks fields that are excluded from `#[derive(Equatable)]`",
          "It disables MVS exclusivity checks inside tests"
        ],
        answerIndex: 1,
        explanation:
          "Transient attributes (such as `domain` or `tag_count`) customize how sequences and `after_build` hooks construct `T`, without existing on `T` itself."
      },
      {
        question: "What runtime overhead do Demantoid's native mocks (`allow`, `expect_call`, `spy`, `mock(Trait)`) add to production builds (`dm build -O3`)?",
        options: [
          "One vtable pointer per struct",
          "A global mutex lock on every method call",
          "0 bytes and 0 branches — mock instrumentation is emitted only under `#[cfg(test)]`",
          "8 bytes per struct for `__dm_mock_id`"
        ],
        answerIndex: 2,
        explanation:
          "Mock hooks and `#[cfg(test)]` code are omitted entirely in non-test builds, giving production binaries zero size and zero branch overhead."
      },
      {
        question: "How does `spy(Type#method)` differ from `allow(Type#method).to_return(...)`?",
        options: [
          "`spy` only works on `extern_spec` C functions",
          "`spy` executes the real method implementation while recording calls so `expect_call` can verify arguments and cardinalities",
          "`spy` disables `after_each` cleanup",
          "`spy` requires `#[repr(C)]`"
        ],
        answerIndex: 1,
        explanation:
          "A spy preserves the real behavior and side effects (such as updating `ahci.writes`) while still allowing full `expect_call(...).with(...).once` verification."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 7.2: PROFESSIONAL WORKFLOW — DM BENCH, DM FMT, DM LSP & CI/CD
  // ===========================================================================
  {
    slug: "tooling-bench-fmt-lsp",
    part: "bloque-7",
    number: "7.2",
    title: "Professional Workflow: `dm bench`, `dm fmt`, `dm lsp` & CI/CD",
    shortTitle: "Bench, Fmt, LSP & CI/CD",
    level: "Intermediate",
    readMinutes: 14,
    cardSummary:
      "Measure multi-tier LLVM speedups with `dm bench`, enforce canonical style with `dm fmt`, edit with zero-dep `dm lsp`, and lock down releases with a fail-fast CI/CD pipeline.",
    summary:
      "Operational guide to Demantoid's single-binary toolchain: multi-tier benchmarking with `dm bench` (`O0..Ofast`, `--verified`, `#[cfg(bench)]`, `BenchTimer`), AST-aware canonical formatting with `dm fmt --check`, zero-dependency UTF-16 `dm lsp` + VS Code / Antigravity extension, and a complete production CI/CD gate chaining style, types, formal proofs (`specs.lock`), tests, TCB audit, and `-O3` builds.",
    badges: ["dm bench", "dm fmt", "dm lsp", "CI/CD"],
    sections: [
      {
        id: "benchmarking-dm-bench",
        title: "Multi-Tier Benchmarking with `dm bench`, `#[cfg(bench)]` & `BenchTimer`",
        blocks: [
          {
            type: "concept",
            why: "Ad-hoc timing scripts hide compiler-level regressions, mix benchmark setup into production code, and miss how `--verified` proofs unlock LLVM optimizations.",
            when: "Use `BenchTimer` for quick inline latency checks, and `dm bench` to compare optimization tiers (`O0,O1,O2,O3,Ofast`), `--verified`, and `--opt-report` side by side.",
            how: "`dm bench` enables `#[cfg(bench)]` (and optionally `#[cfg(bench = \"name\")]`), builds each tier in parallel via LLVM 23, averages `--runs k` executions, and reports speedup, binary size, and IR line counts."
          },
          {
            type: "p",
            text: "Tag shared benchmark helpers with `#[cfg(bench)]` and individual benchmark cases with `#[cfg(bench = \"name\")]`. Running `dm bench file.dm` executes all benchmarks in the file; passing `--name sort` (or `--filter sort` / `--bench=sort`) prunes every other benchmark from the AST before type checking and LLVM codegen. In normal `dm build` / `dm run` builds, zero benchmark symbols or `BenchTimer` calls reach LLVM IR."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Isolating named benchmarks with `#[cfg(bench = \"name\")]` and `BenchTimer`",
            code: "module SortBench\n\nimport std.test\n\n#[cfg(bench)]\ndef generate_data(n: Int64) -> Int64 = n * 2\n\n#[cfg(bench = \"sort\")]\ndef bench_sort -> Int64\n  timer = BenchTimer.start(\"sort_10k\", 10_000)\n  acc = 0\n  10_000.times { |i| acc += generate_data(i) }\n  timer.report\n  acc\nend\n\n#[cfg(bench = \"hash\")]\ndef bench_hash -> Int64\n  timer = BenchTimer.start(\"hash_10k\", 10_000)\n  acc = 0\n  10_000.times { |i| acc = acc ^ generate_data(i) }\n  timer.report\n  acc\nend\n\n#[cfg(not(bench))]\ndef prod_mode -> Int64 = 0\n\ndef main -> Int64\n  #[cfg(not(bench))]\n  return prod_mode\n  #[cfg(bench = \"sort\")]\n  _s = bench_sort\n  #[cfg(bench = \"hash\")]\n  _h = bench_hash\n  0\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Multi-tier benchmarking and `--verified` speedup inspection",
            code: "# Compare O0, O1, O2, O3, and Ofast across 5 runs with proof-guided optimization\ndm bench --levels O0,O1,O2,O3,Ofast --runs 5 --verified --opt-report \\\n  programs/17_stdlib_benchmarks.dm\n\n# Compile and measure ONLY the `sort` benchmark (`hash` is pruned pre-codegen)\ndm bench sort_bench.dm --name sort --levels O2,O3,Ofast --runs 5\n\n# Type-check or execute a single named benchmark directly\ndm check --bench=sort sort_bench.dm\ndm run --bench=sort -O3 sort_bench.dm"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Measure proof-guided optimization directly",
            text: "Pass `--verified --opt-report` to `dm bench` to see how proven `requires`/`ensures`/`invariant` clauses inject `@llvm.assume`, `range(...)`, and `willreturn` into LLVM 23 (see [Proof-Guided LLVM Optimization](#guide/llvm-proof-optimization)). If any formal proof fails, `dm bench --verified` fails **before timing** so unverified code is never benchmarked."
          },
          {
            type: "callout",
            kind: "warning",
            title: "What if LLVM `-O3` constant-folds or eliminates my pure benchmark loop?",
            text: "On pure loops with no observable side effects, LLVM `-O3` can constant-fold or dead-code-eliminate the entire loop down to `0 ns`. Always feed runtime-dependent inputs or accumulate and return/inspect the final result outside the timed loop (e.g., printing or asserting the checksum) so `-O3` must execute the actual work."
          }
        ]
      },
      {
        id: "canonical-dm-fmt",
        title: "Canonical Formatting with `dm fmt` and `dm fmt --check`",
        blocks: [
          {
            type: "concept",
            why: "Inconsistent indentation and style churn noise up diffs and waste review cycles.",
            when: "Run `dm fmt` on save (or pre-commit) and enforce `dm fmt --check` as the very first stage in CI.",
            how: "`dm fmt` parses the AST to enforce canonical 2-space Ruby-style indentation while preserving `#` comments, `#[...]` attributes, raw strings `r#\"...\"#`, and nested `\"#{...}\"` interpolations verbatim."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**AST-aware indentation:** cleanly distinguishes file-level `module Foo` headers from block-scoped `module Foo ... end` and abstract `trait`/`extern_spec` signatures from default method bodies.",
              "**Zero data loss:** never rewrites or drops comments, `#[repr(C, align(N))]` attributes, or `requires`/`ensures`/`invariant` clauses.",
              "**Fast CI gate (`--check`):** prints `OK   <path>` or `DIFF <path>` without modifying files and exits non-zero if any file diverges.",
              "**Daily workflow tools (`dm fix`, `dm repl`, `dm doc`, `.dm-cache/`):** `dm fix [--dry-run]` applies compiler `FixIt` suggestions automatically; `dm repl` provides an interactive `-O0` session; `dm doc <path> [--out <dir>]` generates Markdown API docs from `pub` signatures and contracts; `dm run` reuses incremental artifacts in `.dm-cache/` across unchanged runs. All compiler errors carry stable domain codes (`L` lexer, `P` parser, `D` derive, `T` typeck, `M` MVS/ownership, `N` `no_alloc`, `F` FFI, `V` verifier, `G` codegen, `C` CLI) and support `DM_BACKTRACE=1` at runtime."
            ]
          },
          {
            type: "p",
            text: "Alongside formatting, the single binary ships three complementary daily tools: `dm fix` applies safe mechanical `FixIt` patches emitted by the parser and typechecker (with `--dry-run` to preview changes), `dm repl` provides an immediate interactive session, and `dm doc` generates Markdown API reference pages directly from `#` comments, `pub` signatures, and `requires`/`ensures` contracts."
          },
          {
            type: "code",
            lang: "bash",
            title: "Formatting, Quick Fixes (`dm fix`), REPL (`dm repl`) & Docs (`dm doc`)",
            code: "# Format files in place or enforce canonical style in CI\ndm fmt src/*.dm tests/*_test.dm tests/*_spec.dm\ndm fmt --check src/*.dm tests/*_test.dm tests/*_spec.dm\n\n# Apply safe mechanical FixIt suggestions (--dry-run previews without editing)\ndm fix --dry-run src/main.dm\ndm fix src/main.dm\n\n# Interactive -O0 REPL and Markdown API doc generation from pub signatures + contracts\ndm repl\ndm doc std/os/ffi.dm --out docs/api"
          },
          {
            type: "callout",
            kind: "info",
            title: "What if `dm fmt` or `dm fix` runs on a file with syntax errors?",
            text: "Both abort safely with a non-zero exit code and parser diagnostic **without modifying or truncating the file on disk**."
          }
        ]
      },
      {
        id: "editor-dm-lsp",
        title: "Editor Tooling: Zero-Dependency `dm lsp` & IDE Extension",
        blocks: [
          {
            type: "concept",
            why: "Catching MVS aliasing errors, `no_alloc` violations, or contract mismatches at compile time is good; seeing them underlined as you type is transformative.",
            when: "Install the bundled VSIX in Antigravity IDE or VS Code, or point any LSP-compatible editor (Neovim, Helix, Zed) at `dm lsp`.",
            how: "`demantoid-lsp` speaks JSON-RPC 2.0 over `stdio` with zero external dependencies and translates UTF-8 byte offsets into exact UTF-16 code units (`LineIndex`) for multi-byte Unicode accuracy."
          },
          {
            type: "table",
            caption: "Live capabilities provided by `dm lsp`",
            headers: ["LSP Feature", "Protocol Method / Trigger", "What You Get in the Editor"],
            rows: [
              ["**Live Diagnostics & Save-Verify**", "`didOpen`, `didChange`, `didSave`, `didClose`", "Real-time syntax, type, MVS (`mut`/`take`/`uses`), second-class view, and `no_alloc` diagnostics; runs `demantoid-verify` on `didSave` for `verified` functions; auto-enables `#[cfg(test)]` on `*_test.dm`/`*_spec.dm` and `#[cfg(bench)]` on `*_bench.dm`."],
              ["**Semantic Hover & Inlay Hints**", "`textDocument/hover`, `textDocument/inlayHint`", "Inferred types on unannotated locals, inline `: Type` inlay hints, full method signatures, `verified total` status, and `requires`/`ensures` contracts."],
              ["**Code Actions & Formatting**", "`textDocument/codeAction`, `textDocument/formatting`", "One-click quick fixes from compiler `FixIt` suggestions and canonical `dm fmt` formatting on save."],
              ["**Completions & Signature Help**", "`textDocument/completion`, `textDocument/signatureHelp`", "`@fields`, struct/trait/extend methods, keywords, all 67 `std.*` modules, and live parameter signatures with `activeParameter` tracking."],
              ["**Navigation, Symbols & Rename**", "`documentSymbol`, `definition`, `references`, `rename`", "Full file outline, go-to-definition into local and `std/` sources, find-all-references, and document-wide symbol rename."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Installing the Antigravity IDE / VS Code extension (`editors/demantoid-vscode/`)",
            code: "# Install the prebuilt VSIX (0 node_modules required)\nantigravity --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix\ncode        --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix\n\n# Optional: rebuild VSIX after customizing snippets or grammar (uses python3 only)\ncd editors/demantoid-vscode && ./package_vsix.sh"
          },
          {
            type: "code",
            lang: "json",
            title: "Workspace `.vscode/settings.json` for a custom compiler binary",
            code: "{\n  \"demantoid.compilerPath\": \"${workspaceFolder}/target/release/dm\",\n  \"demantoid.enableLsp\": true\n}"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Neovim / Helix / Zed setup & responsive `didSave` verification",
            text: "For any generic LSP editor (Neovim `lspconfig`, Helix `languages.toml`, Zed), configure the command `dm lsp` over `stdio` with root marker `demantoid.toml` (or `.git`). On save, formal verification (`demantoid-verify`) runs asynchronously/incrementally on `didSave` without freezing typing or completions."
          }
        ]
      },
      {
        id: "production-cicd-pipeline",
        title: "Complete Fail-Fast Production CI/CD Pipeline",
        blocks: [
          {
            type: "concept",
            why: "Running an expensive `-O3 --lto full` build before checking formatting, specs, or TCB drift wastes CI minutes and lets weakened contracts slip into production.",
            when: "Wire this 6-stage fail-fast gate into GitHub Actions, GitLab CI, or your local pre-release script.",
            how: "Order checks from fastest to heaviest: `dm fmt --check` → `dm check` → `dm verify --check-lock` → `dm test` → `dm audit --json` → `dm build --verified -O3`."
          },
          {
            type: "code",
            lang: "bash",
            title: "scripts/ci_gate.sh — Complete 6-stage production CI/CD gate",
            code: "#!/usr/bin/env bash\nset -euo pipefail\n\nmkdir -p artifacts/certs dist\n\n# 1. Canonical 2-space style (milliseconds)\ndm fmt --check src/*.dm tests/*_test.dm tests/*_spec.dm\n\n# 2. Types, MVS exclusivity, second-class views, traits, and `no_alloc`\ndm check src/*.dm\ndm check --test tests/*_test.dm tests/*_spec.dm\n\n# 3. Formal verification + anti-spec-gaming lockfile + VIR certificates\ndm verify src/core_ledger.dm \\\n  --check-lock specs/specs.lock \\\n  --emit-cert artifacts/certs\n\n# 4. Native unit & RSpec BDD suites (`*_test.dm`, `*_spec.dm`)\ndm test tests/ -O2\n\n# 5. Machine-auditable TCB gate: reject any `trusted` block missing `reason:`\ndm audit src/main.dm --json > artifacts/tcb.json\njq -e '[.tcb_entries[] | select(.reason == \"<unspecified>\")] | length == 0' artifacts/tcb.json\n\n# 6. Verified production binary with LLVM 23 -O3 + Full LTO + pass report\ndm build --verified -O3 --lto full --opt-report src/main.dm -o dist/app"
          },
          {
            type: "callout",
            kind: "verified",
            title: "Guard against silent spec drift with `specs.lock`",
            text: "Whenever you intentionally strengthen or update a formal contract or audited FFI symbol, regenerate the SHA-256 lockfile with `dm verify src/core_ledger.dm --lock-specs specs/specs.lock` and review the `specs.lock` diff explicitly in the pull request (see [Formal Verification II](#guide/formal-verification-2) and [C FFI & TCB Audit](#guide/c-ffi-and-audit))."
          },
          {
            type: "callout",
            kind: "info",
            title: "Practical CI tips: subdirectories, `.dm-cache/` & cross-compilation",
            text: "**Nested directories:** when `src/` contains subdirectories, replace `src/*.dm` with `$(find src -name '*.dm')` in the `dm fmt --check` and `dm check` stages. **Faster CI runs:** cache `.dm-cache/` between workflow runs to reuse incremental compilation artifacts. **Cross-compilation (`--target arm64`):** linking a foreign executable requires a target sysroot/linker installed on the runner, whereas `dm build --target arm64 --emit=obj`, `dm check`, and `dm verify` work out of the box with zero cross-toolchain."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What happens to `#[cfg(bench = \"sort\")]` and `#[cfg(bench = \"hash\")]` functions when you run `dm bench app.dm --name sort`?",
        options: [
          "Both are compiled and executed, and only `sort` is printed",
          "`bench_sort` is compiled and measured while `bench_hash` is pruned from the AST before type checking and LLVM codegen",
          "The compiler fails unless `--verified` is also passed",
          "They are compiled into a shared library"
        ],
        answerIndex: 1,
        explanation:
          "Named `#[cfg(bench = \"name\")]` pruning removes unselected benchmarks before type checking and codegen, keeping compilation fast and measurements isolated."
      },
      {
        question: "Why does `dm lsp` use a `LineIndex` to convert UTF-8 byte offsets into UTF-16 code units?",
        options: [
          "Because Demantoid source files must be encoded in UTF-16",
          "Because the LSP JSON-RPC 2.0 specification measures column positions (`character`) in UTF-16 code units, ensuring exact highlights on accented text and emoji",
          "To reduce memory usage in `no_alloc` mode",
          "Only to support legacy Windows terminals"
        ],
        answerIndex: 1,
        explanation:
          "LSP defines character offsets in UTF-16 code units; converting UTF-8 byte spans via `LineIndex` keeps underlines, hover, and go-to-definition exact across all Unicode characters."
      },
      {
        question: "What does `dm fmt --check` do in CI?",
        options: [
          "Reformats files in place and commits them",
          "Checks canonical 2-space formatting without modifying any file, exiting non-zero if any file prints `DIFF`",
          "Runs `dm verify` on every formatted file",
          "Strips comments to reduce binary size"
        ],
        answerIndex: 1,
        explanation:
          "`dm fmt --check` is read-only: it reports `OK` or `DIFF` per file and exits non-zero when formatting diverges."
      },
      {
        question: "In the recommended 6-stage CI/CD gate, why does `dm verify --check-lock specs/specs.lock` run before `dm build --verified -O3`?",
        options: [
          "Because `dm build` cannot read `.dm` files without a lockfile",
          "To fail fast if any formal proof breaks or a contract was weakened without an explicit reviewed update to `specs.lock`",
          "Because `specs.lock` stores LLVM machine code",
          "Because `dm test` requires `specs.lock` to discover `*_spec.dm` files"
        ],
        answerIndex: 1,
        explanation:
          "Checking `specs.lock` early catches both broken proofs and accidental/malicious contract weakening before spending CI time on full LTO `-O3` codegen."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 7.3: COOKBOOK RECIPES & WALKTHROUGH OF THE 8 EXAMPLES AND 32 PROGRAMS
  // ===========================================================================
  {
    slug: "cookbook-and-examples",
    part: "bloque-7",
    number: "7.3",
    title: "Cookbook Recipes & Walkthrough of the 8 `examples/` and 32 `programs/`",
    shortTitle: "Cookbook & Examples",
    level: "Intermediate",
    readMinutes: 18,
    cardSummary:
      "Copy-ready production recipes (ValueArena JSON/TOML, verified no_alloc Decimal, Ed25519, task_scope + Channel, safe C FFI) plus a full architectural map of all 8 examples and 32 programs.",
    summary:
      "Actionable Demantoid cookbook of 5 self-contained production recipes verified with `dm check`, followed by the complete architectural map of all 8 official projects in `examples/` (52 formally proved theorems, including RSpec factories/mocks and vendor-neutral GPU/LLM) and the categorized catalog of all 32 runnable programs in `programs/`.",
    badges: ["Cookbook", "8 Examples", "32 Programs", "52 Theorems"],
    sections: [
      {
        id: "production-cookbook",
        title: "Production Cookbook: 5 Ready-to-Ship Recipes",
        blocks: [
          {
            type: "concept",
            why: "Reference tables tell you what a function is named; complete, compiler-checked recipes show how Demantoid's modules, MVS rules, `no_alloc`, and RAII compose in real services.",
            when: "Use these 5 self-contained recipes as starting templates for config parsing, financial arithmetic, cryptographic signing, parallel pipelines, and C library wrappers.",
            how: "Every recipe below is checked directly with `dm check` (and Recipe 2 is proved 4/4 with `dm verify` in `no_alloc` mode)."
          },
          {
            type: "tabs",
            title: "5 Verified Production Recipes (click any tab to inspect)",
            tabs: [
              {
                label: "1. JSON/TOML ValueArena",
                lang: "dm",
                title: "Parse JSON & TOML into unified `ValueArena` and query safely (`std.data.{value,json,toml}`)",
                intro: "Parse both JSON and TOML into the exact same O(1) `ValueArena` DOM, query nested paths safely, and even convert TOML directly to JSON with zero intermediate structs (see [Networking, Crypto & Data](#guide/std-net-crypto-and-data)). Note: `?? 0` provides a fallback for missing or non-integer keys — use `ja.as_int(port_id) or return 1` (or `or return Err(...)`) when strict config validation is required.",
                code: "module RecipeValueArena\n\nimport std.data.value\nimport std.data.json\nimport std.data.toml\n\ndef main -> Int64\n  # 1. Parse JSON into an O(1) ValueArena and query nested paths safely\n  raw_json = \"{\\\"service\\\":{\\\"name\\\":\\\"billing\\\",\\\"port\\\":8080,\\\"replicas\\\":3}}\"\n  ja = json.parse(raw_json) or return 1\n  name_id = ja.path(ja.root, \"service.name\") or return 1\n  port_id = ja.path(ja.root, \"service.port\") or return 1\n  puts \"JSON service=#{ja.as_str(name_id) ?? \"\"} port=#{ja.as_int(port_id) ?? 0}\"\n\n  # 2. Parse TOML into the exact same ValueArena and convert TOML -> JSON\n  raw_toml = \"port = 9090\\n[server]\\nhost = \\\"127.0.0.1\\\"\\n\"\n  ta = toml.parse(raw_toml) or return 1\n  host_id = ta.path(ta.root, \"server.host\") or return 1\n  puts \"TOML host=#{ta.as_str(host_id) ?? \"\"} as JSON: #{json.stringify(ta)}\"\n  0\nend"
              },
              {
                label: "2. Verified no_alloc Decimal",
                lang: "dm",
                title: "Verified `no_alloc` financial math with `std.math.decimal` (`dm verify` → 4/4 PROVED)",
                intro: "Combine `no_alloc`, a formally verified basis-point discount helper (`dm verify` proves 0 overflow and exact bounds), and `std.math.decimal` for exact base-10 rounding with zero floating-point drift (see [Math, Decimal & Linear Algebra](#guide/std-math-decimal-linalg)).",
                code: "module RecipeFinancialDecimal\n  no_alloc\n\nimport std.math.decimal\n\nverified total def apply_discount_bps(cents: Int64, bps: Int64) -> res: Int64\n  requires cents >= 0 && cents <= 1_000_000_000\n  requires bps >= 0 && bps <= 10_000\n  ensures  res >= 0 && res <= cents\n\n  discount = (cents * bps) / 10_000\n  cents - discount\nend\n\ndef main -> Int64\n  unit_price = Decimal.from_cents(apply_discount_bps(1999, 1000))\n  subtotal   = unit_price.mul(Decimal.from_int(3))\n  rate       = Decimal.parse(\"0.0825\") or return 1\n  tax        = subtotal.mul(rate).round(2)\n  total      = subtotal.add(tax)\n  assert total.format.eq_str?(\"58.42\")\n  0\nend"
              },
              {
                label: "3. Ed25519 Sign & Verify",
                lang: "dm",
                title: "Sign & verify messages with Ed25519 + volatile `zeroize!` (`std.crypto`)",
                intro: "Derive an Ed25519 public key from a 32-byte seed (guarding `raw.size == 32_u64` before copying so short or long hex never panics or silently truncates), sign and verify payloads per RFC 8032, and wipe secret key material from memory using volatile `crypto.zeroize_fixed32!`.",
                code: "module RecipeEd25519\n\nimport std.crypto\nimport std.crypto.encoding\nimport std.error\n\ndef seed_from_hex(hex: StrView) -> Result[FixedArray[UInt8, 32], ParseError]\n  raw = try encoding.hex_decode(hex)\n  return Err(ParseError.at(0, \"expected 32-byte hex seed\")) if raw.size != 32_u64\n  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    out[i] = raw[i]\n    i += 1\n  end\n  Ok(out)\nend\n\ndef main -> Int64\n  mut seed = seed_from_hex(\"9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60\") or return 1\n  pub_key  = crypto.ed25519_public_key(seed)\n  payload  = \"release-v0.2.0:sha256=abcdef\"\n\n  sig = crypto.ed25519_sign(seed, payload.as_bytes)\n  assert crypto.ed25519_verify(pub_key, payload.as_bytes, sig)\n  assert !crypto.ed25519_verify(pub_key, \"tampered\".as_bytes, sig)\n\n  # Scrub secret key material with volatile writes\n  crypto.zeroize_fixed32!(mut seed)\n  0\nend"
              },
              {
                label: "4. task_scope + Channel",
                lang: "dm",
                title: "Structured parallel producer/consumer with `task_scope` & `Channel[T]`",
                intro: "Fan out work across real OS threads with `task_scope` (auto-joining before scope exit) and coordinate backpressure via a bounded generic `Channel[Int64]` (see [Structured Concurrency](#guide/concurrency-task-scope)). **Warning:** forgetting `ch.close!` — or returning early before closing — deadlocks the consumer waiting on `ch.recv!`; always pair with `defer { ch.close! }` in production.",
                code: "module RecipeTaskChannel\n\nimport std.sync.channel\n\ndef main -> Int64\n  ch = Channel[Int64].bounded(16)\n  total = task_scope do |s|\n    prod = s.spawn do\n      defer { ch.close! }\n      i = 1\n      while i <= 50\n        _ = ch.send!(i * i)\n        i += 1\n      end\n      0\n    end\n    cons = s.spawn do\n      acc = 0\n      while Some(item) = ch.recv!\n        acc += item\n      end\n      acc\n    end\n    _ = prod.join\n    cons.join\n  end\n  puts \"Sum of squares 1..50 = #{total}\"\n  0\nend"
              },
              {
                label: "5. Safe C FFI + Drop",
                lang: "dm",
                title: "Wrap a C library safely with `extern_spec`, `trusted(reason: ...)`, and `impl Drop`",
                intro: "Encapsulate an opaque C `RawPtr` inside an owning struct with null checks, idempotent `close!`, deterministic `impl Drop`, and module-scoped auto-linking (`link: \"m\"`) auditable via `dm audit` (see [C FFI & TCB Audit](#guide/c-ffi-and-audit)). In production, check `return None if ffi.null?(ptr)` to return `Option[SafeCounter]` on C allocation failure, and pass `--c-src counter.c` (or `link: \"counter_c\"`) when linking a real C library.",
                code: "module RecipeCFfiRaii\n\nimport std.os.ffi\n\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\nextern_spec(\"counter_c\")\n  def create(label: ffi.CStr, init: Int64) -> RawPtr as \"dm_counter_create\"\n  def inc!(handle: RawPtr) -> Int64                  as \"dm_counter_inc\"\n  def free!(handle: RawPtr)                          as \"dm_counter_free\"\nend\n\npub struct SafeCounter\n  raw: RawPtr\nend\n\nimpl Drop for SafeCounter\n  def drop!\n    close!\n  end\nend\n\nimpl SafeCounter\n  pub def open(label: StrView, init: Int64) -> SafeCounter\n    owned = label.to_string\n    ptr = trusted(reason: \"dm_counter_create copies NUL-terminated label and returns owned handle\") do\n      counter_c.create(owned.as_cstr, init)\n    end\n    SafeCounter.new(raw: ptr)\n  end\n\n  pub def inc! -> Int64\n    return 0 if ffi.null?(@raw)\n    trusted(reason: \"@raw is verified non-null before calling dm_counter_inc\") do\n      counter_c.inc!(@raw)\n    end\n  end\n\n  pub def close!\n    if !ffi.null?(@raw)\n      trusted(reason: \"dm_counter_free releases handle at most once\") do\n        counter_c.free!(@raw)\n      end\n      @raw = ffi.null\n    end\n  end\nend\n\npub def distance(a: Float64, b: Float64) -> Float64\n  trusted(reason: \"libm hypot is pure IEEE-754 math with no pointers\") do\n    libm.c_hypot(a, b)\n  end\nend"
              }
            ]
          }
        ]
      },
      {
        id: "eight-reference-examples",
        title: "Complete Architectural Map of All 8 `examples/` (52 Proved Theorems)",
        blocks: [
          {
            type: "p",
            text: "The `examples/` directory houses **8 complete reference architectures** spanning web servers, verified finance, UI scene graphs, `no_alloc` ARM firmware, zero-copy packet parsing, a verified slab allocator + FFI, full RSpec BDD/factories/mocks, and vendor-neutral GPU/LLM compute—proving **52 native formal theorems** with zero external SMT dependencies:"
          },
          {
            type: "table",
            caption: "Architectural map of all 8 official projects in `examples/`",
            headers: ["File", "Domain", "Mode", "Verification (`dm verify`)", "TCB (`dm audit`)", "Key Patterns Demonstrated"],
            rows: [
              ["`01_http_mini_server.dm`", "Web Backend", "Standard", "MVS checked", "0 entries", "Zero-copy `view struct HttpRequest`, `mut String <<`, `region`, `task_scope`, `spawn_detached`."],
              ["`02_verified_ledger.dm`", "Finance / Formal", "Standard", "**9/9 PROVED**", "**0 entries**", "`PositiveU64`, `BasisPoints`, MVS `transfer!`, `.to_u64_exact`, `spec def` + `proof` conservation."],
              ["`03_graph_and_ui_traits.dm`", "UI / Scene Graph", "Standard", "MVS checked", "0 entries", "`via @audit`, `delegate`, `enum via variants`, `any Drawable`, `Pool[T]`/`Handle[T]`, `uses(@config)`."],
              ["`04_baremetal_uart_ringbuf.dm`", "Embedded / Driver", "**`no_alloc`**", "**16/16 PROVED**", "3 (MMIO `trusted`)", "`FixedRingBuf[T: Copy, N]`, struct invariants, `#[repr(C)] Pl011Regs`, bounded `32.times` IRQ."],
              ["`05_zero_copy_packet_parser.dm`", "Network / Kernel", "**`no_alloc`**", "**7/7 PROVED**", "**0 entries**", "Chained `view struct`s (Ethernet → IPv4 → UDP), module `const`s, verified `read_be_u16/u32`."],
              ["`06_slab_allocator_and_ffi.dm`", "Systems / Allocator", "Standard", "**17/17 PROVED**", "6 (`libc` + `trusted`)", "`FixedSlab[BLOCK, CAP]`, linear `BlockToken` (`take`), `forall k in 0...i`, `with_cstr` + `defer`."],
              ["`07_rspec_factories_and_mocks_spec.dm`", "Production Testing", "`#[cfg(test)]`", "`dm test` PASS", "0 prod entries", "RSpec `describe`/`it`/`expect`, `factory` (`sequence`, `transient`, `trait`, `parent:`), `Clock` stubs, MVS instance mocks, `mock(BlockStore)`."],
              ["`gpu_llm_demo.dm`", "GPU / LLM Compute", "Single-Source GPU", "**3/3 PROVED**", "2 (GPU runtime)", "`verified gpu kernel def vec_saxpy`, `GpuSlice[Float32]`, capability `dispatch gpu`, `std.ml` (`matmul`, `swiglu`, `rms_norm`, `softmax`), `Float8E4M3`/`Float4x2`."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Validate, prove all 52 theorems, and run the spec & GPU demos",
            code: "# 1. Type-check all 8 reference architectures\ndm check examples/01_http_mini_server.dm examples/02_verified_ledger.dm \\\n         examples/03_graph_and_ui_traits.dm examples/04_baremetal_uart_ringbuf.dm \\\n         examples/05_zero_copy_packet_parser.dm examples/06_slab_allocator_and_ffi.dm \\\n         examples/gpu_llm_demo.dm\ndm check --test examples/07_rspec_factories_and_mocks_spec.dm\n\n# 2. Prove all 52 formal theorems (9 + 16 + 7 + 17 + 3)\ndm verify examples/02_verified_ledger.dm         # theorems=9/9,  verifier=PASS\ndm verify examples/04_baremetal_uart_ringbuf.dm  # theorems=16/16, verifier=PASS\ndm verify examples/05_zero_copy_packet_parser.dm # theorems=7/7,  verifier=PASS\ndm verify examples/06_slab_allocator_and_ffi.dm  # theorems=17/17, verifier=PASS\ndm verify examples/gpu_llm_demo.dm               # theorems=3/3,  verifier=PASS\n\n# 3. Execute the RSpec/Factories/Mocks spec and the vendor-neutral GPU demo\ndm test examples/07_rspec_factories_and_mocks_spec.dm\ndm run  examples/gpu_llm_demo.dm"
          },
          {
            type: "callout",
            kind: "info",
            title: "What if my machine has no GPU (or lacks C dev libraries)?",
            text: "`examples/gpu_llm_demo.dm` automatically executes on the **built-in CPU fallback** with zero GPU hardware or vendor drivers required. On Linux, only programs that explicitly link OpenSSL or SQLite (such as `programs/29_std_https_tls_gzip.dm` and `27_std_formats_compress_db.dm`) require `libssl-dev` / `libsqlite3-dev`; by contrast, `programs/33_std_native_tls13_test.dm` and `programs/31_std_compress_full_test.dm` run 100% in pure Demantoid with zero C dependencies."
          }
        ]
      },
      {
        id: "twenty-nine-programs-catalog",
        title: "Categorized Reference Table of All 32 `programs/`",
        blocks: [
          {
            type: "p",
            text: "Every one of the **32 runnable programs** in `programs/` exercises real end-to-end features across the compiler and all 67 `std/` modules. Run any program directly with `dm run` or benchmark it with `dm bench`:"
          },
          {
            type: "table",
            caption: "Complete catalog of the 32 runnable programs in `programs/`",
            headers: ["Category", "Program", "What It Demonstrates / Key Modules", "Recommended Command"],
            rows: [
              ["**Fundamentals**", "`01_hello_ruby_style.dm`", "Strings, `StrView`, interpolation, zero-GC blocks, and `defer`.", "`dm run programs/01_hello_ruby_style.dm`"],
              ["**Fundamentals**", "`03_traits_and_delegation.dm`", "`trait` + `impl` + `via` + `delegate` composition and monomorphization.", "`dm run programs/03_traits_and_delegation.dm`"],
              ["**Fundamentals**", "`04_collections_and_stats.dm`", "Ruby-style collections (`Array`, `map`, `select`, `count`, `sum`) + mutable `String <<`.", "`dm run programs/04_collections_and_stats.dm`"],
              ["**Fundamentals**", "`18_generics_option_result.dm`", "Generics, `Option[T]`/`T?`, `Result[T, E]`, and payload ADTs.", "`dm run programs/18_generics_option_result.dm`"],
              ["**MVS / RAII / Conc.**", "`05_graph_pool_handles.dm`", "Safe graphs and trees with `Pool[T]` + generational `Handle[T]` (0 cycles, 0 `<'a>`).", "`dm run programs/05_graph_pool_handles.dm`"],
              ["**MVS / RAII / Conc.**", "`08_region_arena_demo.dm`", "Lexical regions `region do |arena|` — phase-based allocation without GC.", "`dm run programs/08_region_arena_demo.dm`"],
              ["**MVS / RAII / Conc.**", "`19_raii_and_task_scope.dm`", "Deterministic LIFO `impl Drop` destructors and parallel `task_scope` on OS pthreads.", "`dm run programs/19_raii_and_task_scope.dm`"],
              ["**Verification / Perf**", "`02_verified_bank_and_math.dm`", "Native formal verification (`dm verify`) + LLVM execution.", "`dm run --verified programs/02_verified_bank_and_math.dm`"],
              ["**Verification / Perf**", "`06_lowlevel_ringbuf_packet.dm`", "`no_alloc` `FixedRingBuf` + cross-compilable zero-copy `view struct`.", "`dm run --verified programs/06_lowlevel_ringbuf_packet.dm`"],
              ["**Verification / Perf**", "`11_std_lowlevel_noalloc.dm`", "`no_alloc` suite: `std.core.bits`, `endian`, `checksum`, and `mem`.", "`dm run programs/11_std_lowlevel_noalloc.dm`"],
              ["**Verification / Perf**", "`12_std_lowlevel_mem.dm`", "`std.io.bytes`, `std.core.mem` (regions/pools), and `std.text.fmt`.", "`dm run programs/12_std_lowlevel_mem.dm`"],
              ["**Verification / Perf**", "`17_stdlib_benchmarks.dm`", "Multi-domain micro-benchmark suite with `Instant` and assertions.", "`dm bench --levels O0,O2,O3 programs/17_stdlib_benchmarks.dm`"],
              ["**Verification / Perf**", "`20_optimizer_simd_parallel_bench.dm`", "Optimizer passes, SIMD vectors, and LLVM 23 auto-parallelization.", "`dm bench --levels O0,O2,O3,Ofast programs/20_optimizer_simd_parallel_bench.dm`"],
              ["**FFI / OS / IO / CLI**", "`07_log_analyzer_cli.dm`", "CLI utility: reading and analyzing logs (`std.io.fs`, `std.text.string`).", "`dm run programs/07_log_analyzer_cli.dm`"],
              ["**FFI / OS / IO / CLI**", "`13_std_systems_devops.dm`", "14 systems/DevOps modules with NIST/RFC vectors (CLI, crypto, UUID, log, glob).", "`dm run programs/13_std_systems_devops.dm`"],
              ["**FFI / OS / IO / CLI**", "`16_c_ffi_library.dm`", "Real C11 library (`counter_c.c`) wrapped via `std.os.ffi`, `as` aliases, and `-lm`.", "`dm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm`"],
              ["**FFI / OS / IO / CLI**", "`21_std_fs_io_buf.dm`", "Filesystem, `Reader`/`Writer`/`Seeker`, `BufReader`/`BufWriter`, `ByteBuf`, `FilePath`.", "`dm run programs/21_std_fs_io_buf.dm`"],
              ["**FFI / OS / IO / CLI**", "`22_std_sys_os_kernel.dm`", "OS, POSIX syscalls, UTF-8 ANSI terminal, and bare-metal `std.core.mmio`/`mem`.", "`dm run programs/22_std_sys_os_kernel.dm`"],
              ["**FFI / OS / IO / CLI**", "`23_std_process_shell_cli.dm`", "Subprocesses, shell quoting, declarative CLI parsing, and TZif time zones.", "`dm run programs/23_std_process_shell_cli.dm`"],
              ["**Net / Crypto / Sync**", "`14_std_web_ruby_core.dm`", "Web & Ruby-style core, generic collections, JSON/URL/HTTP, and terminal UI.", "`dm run programs/14_std_web_ruby_core.dm`"],
              ["**Net / Crypto / Sync**", "`24_std_net_http_ws.dm`", "IPv4/IPv6 sockets, DNS, TLS, URL, HTTP/1.1 client+server, and WebSockets.", "`dm run programs/24_std_net_http_ws.dm`"],
              ["**Net / Crypto / Sync**", "`25_std_sync_crypto_uuid.dm`", "SHA3-256, AES-256-GCM, X25519, Ed25519, CSPRNG/UUID, `Mutex`/`Channel`/`PollSet`/`TimerQueue`.", "`dm run programs/25_std_sync_crypto_uuid.dm`"],
              ["**Net / Crypto / Sync**", "`29_std_https_tls_gzip.dm`", "Flagship demo: HTTPS (OpenSSL TLS 1.3) + Auto-Gzip, Ed25519+X25519+AES-GCM, and typed SQLite.", "`dm run programs/29_std_https_tls_gzip.dm`"],
              ["**Net / Crypto / Sync**", "`32_std_crypto_full_test.dm`", "Full `std.crypto` + `std.crypto.x509` suite: SHA-384, AES-128-GCM, NIST P-256 ECDH/ECDSA, RSA PKCS#1 v1.5 & RSA-PSS, DER/PEM.", "`dm run programs/32_std_crypto_full_test.dm`"],
              ["**Net / Crypto / Sync**", "`33_std_native_tls13_test.dm`", "100% pure-Demantoid native TLS 1.3 (`std.crypto.tls` + `std.crypto.x509`) client/server handshake with zero OpenSSL.", "`dm run programs/33_std_native_tls13_test.dm`"],
              ["**Data / Col / Math**", "`09_data_formats_csv_json.dm`", "Data formats: RFC 4180 CSV, JSON, and URLs.", "`dm run programs/09_data_formats_csv_json.dm`"],
              ["**Data / Col / Math**", "`10_configs_and_markdown.dm`", "Config loaders (`.env`/`.ini`/`.toml`/`.yaml`) and unified `std.data.value` DOM.", "`dm run programs/10_configs_and_markdown.dm`"],
              ["**Data / Col / Math**", "`15_std_datasci_algo.dm`", "Data science and algorithms: `std.math`, `stats`, `linalg`, `col.algo`, `col.array`, `csv`.", "`dm run programs/15_std_datasci_algo.dm`"],
              ["**Data / Col / Math**", "`26_std_collections_regex_unicode.dm`", "Generic collections, Unicode NFC/NFD/graphemes, formatting, Thompson NFA regex, and glob.", "`dm run programs/26_std_collections_regex_unicode.dm`"],
              ["**Data / Col / Math**", "`27_std_formats_compress_db.dm`", "Compression/TAR, unified `ValueArena` (JSON/TOML/YAML), CSV/Env, and SQLite (`SqlValue`, Blob, transactions).", "`dm run programs/27_std_formats_compress_db.dm`"],
              ["**Data / Col / Math**", "`28_std_numeric_simd_hashes.dm`", "LLVM SIMD, `std.math.decimal` (`no_alloc`), `BigInt`, `Complex`, `stats`, `linalg`, and Radix-2 FFT.", "`dm run programs/28_std_numeric_simd_hashes.dm`"],
              ["**Data / Col / Math**", "`31_std_compress_full_test.dm`", "Full pure-Demantoid `std.io.compress` suite: ZIP (`ZipEntry`), Bzip2 (`tarbz2_*`), Zstd (`tarzst_*`), and `xxh64`.", "`dm run programs/31_std_compress_full_test.dm`"]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Audit and explore the entire catalog in one command",
            text: "Run `dm check programs/*.dm` to validate all 32 programs at once, or `dm audit programs/29_std_https_tls_gzip.dm` to inspect its TCB entries and dynamic link dependencies (`-lssl`, `-lcrypto`, `-lsqlite3` — zero `-lz`, because `std.io.compress` implements DEFLATE and Gzip 100% in pure Demantoid with no `libz` dependency)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why can you parse TOML with `toml.parse(...)` and immediately serialize it as JSON with `json.stringify(...)` in Demantoid?",
        options: [
          "Because `toml.parse` invokes an external `jq` subprocess",
          "Because `std.data.json`, `std.data.toml`, and `std.data.yaml` all parse into the same unified O(1) `ValueArena` DOM",
          "Because TOML is a strict subset of JSON",
          "Because `json.stringify` re-parses the raw TOML string"
        ],
        answerIndex: 1,
        explanation:
          "`std.data.value` provides a single `ValueArena` representation shared by `json`, `toml`, and `yaml`, enabling zero-glue cross-format querying and serialization."
      },
      {
        question: "In the Ed25519 cookbook recipe, why do we call `crypto.zeroize_fixed32!(mut seed)` after signing?",
        options: [
          "Because Demantoid does not free `FixedArray` values at scope exit",
          "To scrub secret key bytes using volatile writes that LLVM will not optimize away as dead stores",
          "To convert the private seed into a public key",
          "To unlock the `std.crypto` mutex"
        ],
        answerIndex: 1,
        explanation:
          "Plain assignments to a local variable right before scope exit can be eliminated by dead-store optimization; `zeroize_fixed32!` uses volatile writes to guarantee the secret material is wiped."
      },
      {
        question: "How many total formal theorems are proved across the 8 official reference projects in `examples/`?",
        options: [
          "17 theorems",
          "49 theorems",
          "52 theorems (9 in ledger + 16 in UART + 7 in packet parser + 17 in slab allocator + 3 in GPU LLM demo)",
          "100 theorems"
        ],
        answerIndex: 2,
        explanation:
          "The 5 formally verified projects in `examples/` prove 9 + 16 + 7 + 17 + 3 = 52 native theorems with `dm verify`, with zero external SMT dependencies."
      }
    ]
  }
];
