# Demantoid Standard Library Expansion Master Plan (`std/` v0.3 → v1.0)

> [!NOTE]
> **Historical Engineering Log (Archived):** This expansion plan records the milestone that built out the initial OS, networking, crypto, concurrency, and data modules when the runtime lived in `runtime/demantoid_rt.c`. The runtime has since been migrated to **100% pure Rust (`crates/demantoid-rt`)**, strings were reengineered to the Option A 2-type model (`String` with COW+SSO mutability + `StrView`, plus `ffi.CStr`), and the flat modules were consolidated into the current **63 hierarchical `std/` modules** (45 formally verified, 319+ proved theorems). See [README.md](../README.md) and [docs/spec.md](spec.md) for the current layout.

> **Status:** **COMPLETED (Historical Milestone)** — Phase 0 compiler/runtime foundations + all 9 domains (8 parallel teams) implemented, formally verified by the native pure-Rust verifier, and tested E2E at `-O2` and `-O3`.
> **Audited baseline (before):** 38 modules in `std/` (**11,316 lines**), **104 `pub verified total def`** formally proved, 4 `no_alloc` modules (`bits`, `endian`, `checksum`, `ringbuf`), `runtime/demantoid_rt.c` (**1,913 lines**), 20 E2E programs (`programs/01..20`).  
> **Verified final result (after):** **76 modules in `std/`** (**38,675 lines**; **38 new** + **32 upgraded** + 6 existing untouched), **64 formally verified modules** (**281 `verified total def`**, **392 proved theorems**, `verifier=PASS`), **9 `no_alloc` modules** (`bits`, `checksum`, `complex`, `decimal`, `endian`, `mem`, `mmio`, `ringbuf`, `simd` — cross-compiling cleanly to `arm64` and `x86`), `runtime/demantoid_rt.c` (**5,148 lines**, +133 C11/POSIX/OS/net/sync shims), and **28 E2E programs** (`programs/01..28`).

---

## 1. Honest Diagnosis of the Baseline State

The baseline standard library (`std/`) had a strong foundation of pure in-memory utilities and formally verified kernels, but **almost completely lacked real interaction with the operating system, kernel, networking, processes/shells, synchronized concurrency, and generic collections**:

| Area | Baseline State | The Real Problem |
| :--- | :--- | :--- |
| **HTTP & Web (`std/http.dm`, `url.dm`, `html.dm`)** | 369 lines of string helpers (status codes, MIME, O(N) `HttpHeaders`, basic cookies). **Zero sockets.** | Cannot perform a `GET` or start a real server. No TCP/TLS, no chunked encoding, no streaming, no multi-value headers (`Set-Cookie`), no defense against CRLF injection / request smuggling, no WebSockets/SSE. |
| **Files & FS (`std/io.dm`, `path.dm`)** | Whole-file read/write only (`File.read`/`write`/`append`/`remove`/`exists?`/`size`), `puts`/`print`/`eputs`, lexical POSIX paths. | No streaming `File` handle (`open`/`read`/`write`/`seek`/`flush`/`Drop`), no `stdin`, no directories (`read_dir`/`walk_dir`/`mkdir_all`), no `stat`/`metadata`/`chmod`/`symlink`/`rename`/`copy`/`flock`/`tempfile`. In `demantoid_rt.c`, `dm_file_exists` uses `fopen` and `dm_file_read` fails on pipes and `/proc/*`. |
| **Networking & Kernel (`std.net`, `std.os`, `std.sys`)** | **0 modules.** Only `ffi_c_getpid` in `std/ffi.dm` and `Clock` (`now_ms`/`monotonic_ns`). | No TCP/UDP/Unix sockets, no DNS, no TLS, no `sleep`, no POSIX signals (`SIGINT`/`SIGTERM`), no `mmap`/`mprotect`, no `epoll`/`kqueue`/`poll`, no `pipe`/`fcntl`/`ioctl`, no `errno`, no `isatty`/`termios`, no `setenv`/`unsetenv`. |
| **CLI, Subprocesses & Shell (`std/cli.dm`)** | Schema-less heuristic parser (208 lines) + `Env.arg`/`get`/`has?`. **0 support for spawning processes/shells.** | `std/cli.dm` has greedy ambiguity (`--flag pos` consumes `pos`), does not support `-o val`, subcommands, repeated flags, auto `--help`, or typed errors. **No `std.process` or `std.shell`** for invoking commands or Bash/PowerShell with sanitization and pipes. |
| **Concurrency (`task_scope`, `demantoid_rt.c`)** | Only `task_scope` (`spawn`/`join` with raw pthreads) and a `dm_par_*` pool hidden from users (used only by the optimizer). | No `Mutex[T]`, `RwLock[T]`, `Condvar`, `Barrier`, `OnceLock`, `Semaphore`, `Atomic*`, `Channel[T]`, `sleep`, `ThreadPool`, or `std.par` (`par_for`/`par_map`/`par_reduce`) usable from `.dm`. |
| **Crypto & Randomness (`crypto.dm`, `rand.dm`)** | One-shot hex SHA-256 and HMAC-SHA256, FNV-1a, `ct_eq?`; `SplitMix64` PRNG (even `uuid_v4!` used `SplitMix64`). | **No OS CSPRNG** (`getrandom`/`/dev/urandom`), no streaming API or binary digest, no SHA-512/BLAKE3/HKDF/Argon2id/AES-GCM/ChaCha20-Poly1305/Ed25519/X25519, no secret zeroization. |
| **Collections & Formats (`map.dm`, `set.dm`, `json.dm`, etc.)** | Monomorphic `StrMap`, `IntMap`, `StrSet`, `IntSet` (unseeded FNV-1a, vulnerable to HashDoS); `json.dm` re-scans from byte 0 with no DOM; `yaml`/`toml` 1-level only; `string.dm` ASCII/bytes only. | No `Map[K, V]`/`Set[T]`/`Deque[T]`/`Heap[T]`/`BTreeMap`/`LruCache`, no `std.regex`, no `std.unicode`, no `std.compress` (`gzip`/`zstd`/`zip`/`tar`), no `std.xml`/`cbor`/`sqlite`, no adoption of `Option[T]`/`Result[T, E]`/`impl Drop`. |

---

## 2. 3-Tier Architecture (Preserving MVS, `no_alloc`, Native Formal Verification, and Minimal TCB)

To scale `std/` without compromising Demantoid's design (Ruby ergonomics, zero-GC, formal verification, `x86_64`/`x86`/`arm64`/`arm32`/`riscv64`/`wasm32` cross-compilation), every new module follows a strict 3-tier architecture:

```mermaid
flowchart TD
    A["Tier C: Ergonomic Ruby API + MVS + RAII<br/>(std.fs, std.net, std.http, std.process, std.shell, std.sync, std.cli v2, std.map[K,V])<br/>Handles with impl Drop · Result[T, E] · Option[T] · 0 leaks"]
    B["Tier B: Thin Syscall / OS ABI Layer<br/>(std.sys.* + minimal C11/POSIX/Win32 shims in demantoid_rt.c / extern_spec)<br/>All trusted(...) and extern_spec transitively audited by dm audit"]
    C["Tier A: Pure no_alloc + Formally Verified Kernels<br/>(HTTP/URL/JSON/DNS/CLI parsers, sanitizers, binary codecs, framing, ring buffers)<br/>0 TCB · 0 heap · Pure cross-target · specs.lock"]

    A --> B
    A --> C
```

1. **Tier A (`no_alloc` + Native Formal Verification):** All complex, vulnerability-prone logic (HTTP/1.1, WebSocket, DNS, URL, JSON, and CLI parsers, state machines, buffer arithmetic, argument/path/header sanitization, pure cryptography) lives in pure Demantoid, preferably `no_alloc` and with invariants proved by the native formal verifier.
2. **Tier B (Syscalls and Minimal Runtime):** Only the unavoidable kernel/OS boundaries live in thin shims (`demantoid_rt.c` or `extern_spec` with `trusted(reason: "...")`): variadic syscalls (`open`, `fcntl`, `ioctl`), safe `errno` capture, `sockaddr`, `posix_spawn`/`CreateProcess`, `epoll`/`kqueue`, `getrandom`, `pthread_mutex`/`condvar`/atomics.
3. **Tier C (Safe RAII Handles):** No user ever touches raw `fd`s or `RawPtr`s. `File`, `Dir`, `TcpStream`, `TcpListener`, `UdpSocket`, `Child`, `Mmap`, `Mutex[T]`, and `Channel[T]` implement `impl Drop` (idempotent close) and return `Result[T, Error]` / `Option[T]` composable with `try`, `or return`, `?.`, and `??`.

---

## 3. Compiler and Runtime Prerequisites (Before / In Parallel)

The compiler audit identified **9 exact gaps** that block or constrain a production-grade `std/` if not addressed first:

### P0 — Mandatory Before Adding OS/Net/FS Handles (Prevent Resource Leaks)
1. **Complete recursive drop glue in `demantoid-codegen-llvm` (~150–250 LOC):**
   - Previously, `drop!` was only invoked on local variables that directly declared `impl Drop` or were `String`/`Array`/`Pool`.
   - **Missing:** (a) recursive field drops on composite structs (e.g., `struct HttpClient { conn: TcpStream, buf: String }`), (b) tag-dispatched drops inside `Option[T]`, `Result[T, E]`, `PayloadEnum`, `Tuple`, and `FixedArray[T, N]`, (c) element-wise drop loop when destroying `Array[T]` / `Pool[T]`, (d) safe C-string ownership via `String.as_cstr -> ffi.CStr`.
2. **Transitive `dm audit` in `demantoid-verify` (~30 LOC):**
   - Previously, `audit_program` only inspected `checked.program.items` and ignored `imported_programs`. It must transitively audit every `extern_spec` and `trusted` block across `std/` so the TCB report is complete.
3. **Safe access to mutable byte buffers and typed FFI (~120 LOC in `typeck`/`codegen`/`rt.c`):**
   - Expose `Array[UInt8].as_mut_ptr`, `FixedArray[UInt8, N].as_mut_ptr`, `ByteBuf` (and mutable `String.reserve!`/`truncate!`), `Ffi.bytes_from_ptr(ptr, len)`, `Ffi.string_from_ptr(ptr, len)`, and `Ffi.errno` so `read`/`write`/`recv`/`send`/`getrandom` work without extra copies or dozens of C wrappers.
4. **Immediate fixes in `runtime/demantoid_rt.c` (~80 LOC):**
   - Replace `fopen` in `dm_file_exists` with `stat()`/`access()`, support non-seekable streams (pipes, `/proc/*`) in `dm_file_read`, check `fwrite`/`fclose` errors, use 64-bit `fseeko`/`ftello`, and add `dm_rt_sleep_ns` (`nanosleep`).

### P1 — Unlock Generic Collections (`Map[K, V]`) and Concurrency (`Mutex[T]`, `Channel[T]`)
5. **Struct generic substitution in `demantoid-typeck` (~120 LOC):**
   - Preserve `args: Vec<Ty>` on `Ty::Struct` so `Map[String, User].get(k)` resolves to `Option[User]` instead of losing `T`.
6. **`impl Trait` on primitives + structural equality (~150 LOC):**
   - Allow `impl Hashable for Int64/String/...` and `==`/`!=` on structs to enable true generic `Map[K, V]` and `Set[T]` (as well as `sort_by!`).
7. **Synchronization primitives and exposing `dm_par_*` (~200 LOC in `rt.c` + `codegen`):**
   - Add `DmMutex`, `DmRwLock`, `DmCondvar`, `DmChannel` (parameterized by `elem_size` like `DmArray`), `AtomicI64`/`AtomicU64`/`AtomicBool` (C11 `<stdatomic.h>`), and expose the existing `dm_par_for` / `dm_par_num_threads` in `demantoid_rt.c`.

### P2 — Ruby Ergonomics and C Callbacks
8. **Ruby blocks on user/stdlib methods (~200 LOC):**
   - Enable `File.open(p) do |f| ... end`, `mtx.lock do |v| ... end`, `dir.each_entry do |e| ... end` with zero-overhead inlining.
9. **Non-capturing C function pointers (`FnPtr[(A, B) -> R]`) and per-module mangling (~200 LOC):**
   - Required for callbacks in `extern_spec` (`sigaction`, `qsort`, `sqlite3_exec`, event loops) and to eliminate the burden of manually prefixing every top-level `def` once `std/` exceeds 50+ modules.

---

## 4. Complete Gap Inventory (9 Domains)

### Domain 1 — File Handling, Streams, and Paths (`std.fs`, `std.io` v2, `std.path` v2, `std.buf`)
**Priority: P0 (Critical)**

- **`std.fs` (NEW — Complete file and directory management):**
  - `enum OpenMode` / `struct OpenOptions` (`read`, `write`, `append`, `create`, `create_new`, `truncate`, `mode`).
  - `struct File` with `impl Drop` (automatic close): `open`, `create`, `open_with`, `read!(mut buf) -> Result[Size, IoError]`, `read_exact!`, `read_to_end!`, `read_to_string!`, `write!(bytes)`, `write_all!`, `flush!`, `sync_all!`, `sync_data!`, `seek!(SeekFrom)`, `tell -> Result[UInt64, IoError]`, `set_len!(size)`, `metadata -> Result[Metadata, IoError]`, `lock_shared!`, `lock_exclusive!`, `unlock!` (`flock`), `try_clone`, `close!`.
  - `struct BufReader` & `struct BufWriter` (configurable internal buffer, `read_line!`, `read_until!`, `lines`, `write_str!`, `flush!`).
  - `struct Metadata` & `enum FileType` (`File | Dir | Symlink | Fifo | Socket | CharDev | BlockDev`): `size`, `permissions` (`mode`), `is_file?`, `is_dir?`, `is_symlink?`, `readonly?`, `modified_ms`, `accessed_ms`, `created_ms`, `uid`, `gid`, `inode`, `nlink`.
  - **Directory and FS operations:** `fs_mkdir`, `fs_mkdir_all`, `fs_rmdir`, `fs_remove_file`, `fs_remove_dir_all`, `fs_rename`, `fs_copy`, `fs_symlink`, `fs_hard_link`, `fs_read_link`, `fs_stat`, `fs_lstat`, `fs_chmod`, `fs_chown`, `fs_exists?`, `fs_is_file?`, `fs_is_dir?`, `fs_canonicalize` (`realpath`), `fs_cwd`, `fs_chdir`.
  - **Iteration and temporaries:** `struct DirEntry` + `fs_read_dir(path) -> Result[Array[DirEntry], IoError]`, `fs_walk_dir(path, opts)` (with symlink-cycle protection and `max_depth`), `fs_glob(pattern)` (connecting `std.glob` to disk), `struct TempFile` and `struct TempDir` with `impl Drop` (safe creation via `mkstemp`/`mkdtemp`, automatic deletion on scope exit).
- **`std.io` (UPGRADE):**
  - `enum IoErrorKind` (`NotFound`, `PermissionDenied`, `AlreadyExists`, `WouldBlock`, `Interrupted`, `BrokenPipe`, `TimedOut`, `InvalidInput`, `UnexpectedEof`, `Other(Int32)`) + `struct IoError { kind, os_code, message }`.
  - Traits `Reader` (`read!`), `Writer` (`write!`, `flush!`), `Seeker` (`seek!`) + `io_copy(mut src, mut dst)`.
  - **Real standard input:** `stdin_read_line -> Result[String, IoError]`, `stdin_read_all`, `stdin_read_bytes(n)`, `eprint`, `stdout_flush!`, `stderr_flush!`.
  - One-shot binary read/write (`read_bytes`, `write_bytes`) and `*_result` variants returning `Result` (preserving backwards compatibility of `read_text`/`write_text`).
- **`std.path` (UPGRADE):**
  - Cross-platform support (`/` and `\`, Windows drive letters `C:\`, UNC), `path_join_all(parts)`, `path_relative_to(base)`, `path_expand_tilde`, `path_canonicalize`, `path_is_within_root?(base, target)` (formally verified *path traversal* prevention).
- **`std.buf` (NEW — Mutable binary buffers):**
  - `struct ByteBuf` (`Array[UInt8]` with BE/LE reads and writes, `push_u8/u16/u32/u64/i64/f32/f64/varint/bytes`, `as_bytes`, `clear!`, `reserve!`).
  - `struct ByteCursor` (read + write + `seek!` + `peek` returning `Option`/`Result` instead of `ByteReader`'s silent `0`).

---

### Domain 2 — Kernel, Operating System, and Low-Level (`std.os`, `std.sys`, `std.signal`, `std.env`, `std.term`, `std.mem`, `std.mmio`)
**Priority: P0–P1 (Critical for systems and low-level programming)**

- **`std.sys` (NEW — Audited low-level syscalls, Tier B):**
  - `struct OwnedFd { fd: Int32 }` with `impl Drop` (automatic `close`) and `try_clone` (`dup`/`fcntl(F_DUPFD_CLOEXEC)`).
  - `sys_errno() -> Int32`, `sys_strerror(code: Int32) -> String`.
  - Descriptor control: `sys_fcntl_set_nonblocking`, `sys_fcntl_set_cloexec`, `sys_ioctl`, `sys_dup2`, `sys_pipe() -> Result[(OwnedFd, OwnedFd), SysErr]`, `sys_mkfifo`.
  - **Virtual memory and kernel:** `struct Mmap` with `impl Drop` (`mmap`/`munmap`, `PROT_READ|WRITE|EXEC`, `MAP_PRIVATE|SHARED|ANONYMOUS`), `mprotect!`, `msync!`, `mlock!`, `madvise!`, shared memory (`shm_open`/`shm_unlink`).
  - **I/O multiplexing (core for high-performance servers):** `struct Poller` with `impl Drop` over `epoll` (Linux) / `kqueue` (macOS/BSD) / `poll` (portable fallback): `add!(fd, token, interest)`, `modify!`, `remove!`, `wait!(mut events, timeout_ms)`; support for `eventfd` and `timerfd` on Linux.
- **`std.os` (NEW — System and process information):**
  - Identity: `os_pid`, `os_ppid`, `os_uid`, `os_euid`, `os_gid`, `os_egid`, `os_setsid`, `os_umask`.
  - Sysinfo: `os_name` (`"linux"`/`"macos"`/`"windows"`), `os_arch` (`"x86_64"`/`"aarch64"`/...), `os_uname`, `os_hostname`, `os_cpu_count`, `os_page_size`, `os_total_memory`, `os_free_memory`, `os_uptime_secs`, `os_temp_dir`, `os_home_dir`, `os_current_exe`.
  - Resource limits and dynamic libraries: `os_rlimit_get`/`set`, `struct DynLib` with `impl Drop` (`dlopen`/`dlsym`/`dlclose` for dynamic C plugins).
- **`std.signal` (NEW — POSIX signals):**
  - `enum Signal` (`SIGINT`, `SIGTERM`, `SIGHUP`, `SIGQUIT`, `SIGUSR1`, `SIGUSR2`, `SIGPIPE`, `SIGCHLD`, `SIGWINCH`, `SIGKILL`).
  - `signal_ignore_sigpipe!`, `signal_trap_flag(sig)` (safe atomic flag for *graceful shutdown* without UB in signal handlers), `signal_send(pid, sig)` (`kill`), `signal_raise(sig)`.
- **`std.env` (NEW — Full environment API):**
  - `env_get(k) -> Option[String]`, `env_set!(k, v)`, `env_remove!(k)`, `env_vars() -> Array[(String, String)]`, `env_args() -> Array[String]` (including `argv[0]`), `env_split_paths(val)` (`PATH`).
- **`std.term` (NEW — Terminal and TTY):**
  - `term_isatty_stdin?`, `term_isatty_stdout?`, `term_isatty_stderr?`, `term_no_color?` (respects `NO_COLOR`), `term_size() -> Option[(Int64, Int64)]` (`TIOCGWINSZ`), `struct RawModeGuard` with `impl Drop` (`termios` raw mode that always restores the terminal on exit), `term_read_key`, `term_read_password` (no echo), cursor/alt-screen in `std.ansi` + 256/TrueColor RGB colors.
- **`std.mem` & `std.mmio` (NEW — `no_alloc` / Bare-Metal):**
  - `std.mem`: `mem_copy`, `mem_move`, `mem_set`, `mem_zero_secure` (volatile scrub), `mem_cmp`, `AlignedBuf`, `SlabAllocator`, `FixedPool[T, N]` (`no_alloc`), `f64_to_bits`/`f64_from_bits`.
  - `std.mmio` (`no_alloc`): `MmioReg32`/`MmioReg64` (`volatile` reads/writes), `compiler_fence`, `memory_barrier`, formally verified bitfield masks.

---

### Domain 3 — Subprocesses, Shells (Bash / PowerShell / Cmd), Advanced CLI, and Sanitization
**Priority: P0 (High-priority core systems requirement)**

- **`std.process` (NEW — Safe process execution WITHOUT a shell):**
  - `enum Stdio` (`Inherit | Piped | Null | File(File)`).
  - `struct Command`:
    - `Command.new(program: StrView)` — executes directly via `posix_spawn` / `fork`+`execve` (or `CreateProcessW` on Windows) **without invoking a shell interpreter**, eliminating command injection by design.
    - Fluent builder: `.arg(s)`, `.args(arr)`, `.env(k, v)`, `.env_remove(k)`, `.env_clear()`, `.cwd(dir)`, `.stdin(Stdio)`, `.stdout(Stdio)`, `.stderr(Stdio)`, `.timeout(Duration)`.
    - Execution: `.spawn! -> Result[Child, IoError]`, `.output! -> Result[Output, IoError]` (`status`, `stdout: Bytes`, `stderr: Bytes`, `stdout_str`, `stderr_str`), `.status! -> Result[ExitStatus, IoError]`.
  - `struct Child` with `impl Drop` (prevents zombie processes with safe `waitpid`): `.pid`, `.stdin`, `.stdout`, `.stderr`, `.wait!`, `.try_wait!`, `.wait_timeout!(dur)`, `.kill!`, `.send_signal!(sig)`.
  - **Pipelines:** `Pipeline.new.pipe(cmd1).pipe(cmd2).output!` (connects `cmd1`'s stdout to `cmd2`'s stdin via `pipe()`).
  - Current process control: `process_exit(code)`, `process_abort()`.
- **`std.shell` (NEW — Explicit Bash, `sh`, Zsh, PowerShell, and `cmd` invocation with strict sanitization):**
  - `enum ShellKind` (`PosixSh | Bash | Zsh | PowerShell | Pwsh | Cmd`).
  - `shell_detect() -> ShellKind` (detects the available system shell).
  - **Parameterized, safe execution:**
    - `shell_run(kind, script, args)` — passes positional arguments (`"$1"`, `"$2"` in `bash -euo pipefail -c <script> -- <args...>`; `-NoProfile -NonInteractive -Command` with parameters in `pwsh`/`powershell`) instead of concatenating unescaped strings.
    - `bash_exec(script)`, `sh_exec(script)`, `pwsh_exec(script)` returning `Result[Output, IoError]`.
    - `shell_which(bin_name) -> Option[String]` (safe `PATH` lookup).
  - **Per-dialect quoting and sanitization (pure Tier A):**
    - `shell_quote_posix(arg: StrView) -> Result[String, SanitizeError]` (rejects NUL bytes `\0`, wraps in `'...'` escaping `'` as `'\''`).
    - `shell_quote_powershell(arg: StrView) -> Result[String, SanitizeError]` (single quotes doubling `''`, blocks NUL and dangerous control characters).
    - `shell_quote_cmd(arg: StrView) -> Result[String, SanitizeError]` (escapes `^`, `"`, `%`, `!`, `&`, `|`, `<`, `>`, rejects `\r`/`\n`/`\0`).
    - `shell_split_posix(line: StrView) -> Result[Array[String], ParseError]` (`shlex.split`-style parsing respecting quotes and escapes).
- **`std.cli` (MAJOR UPGRADE — `clap`-grade declarative parser):**
  - `struct CliApp` (`name`, `version`, `about`, `subcommands`, `options`, `flags`, `positionals`).
  - Typed declarations:
    - `.flag(long, short, help)` (pure boolean — **fixes the greedy bug** where `--flag pos` consumed `pos`)
    - `.count_flag(long, short, help)` (`-v`, `-vv`, `-vvv`)
    - `.opt(long, short, value_name, default, env_var, help)` (supports `--opt val`, `--opt=val`, `-o val`, `-oval`, `-o=val`, automatic environment variable fallback)
    - `.multi_opt(...)` (repeatable: `-I dir1 -I dir2`)
    - `.pos(name, required, help)` and `.rest_pos(name)` (variadic after `--`)
    - `.subcommand(CliApp)` (nested subcommands: `app db migrate --dry-run`)
    - `.validator(...)` / allowed ranges / enum choices (`allowed_values`)
  - **Auto-generation:** column-aligned `--help`/`-h`, `--version`/`-V`, error messages with suggestions ("did you mean `--output`?" powered by `levenshtein_dist` from `std.algo`), unknown flag rejection, shell completion generation (`bash`, `zsh`, `fish`, `powershell`).
  - **Parsed `CliMatches`:** `.get_str`, `.get_i64 -> Result[Int64, CliError]`, `.get_f64`, `.get_bool`, `.get_all`, `.flag_count`, `.subcommand -> Option[(StrView, CliMatches)]`.
- **`std.sanitize` (NEW — Centralized defensive sanitization, Tier A):**
  - **CLI / Shell:** `sanitize_no_nul`, `sanitize_no_ctrl`, `sanitize_ident`, `sanitize_filename` (strips `/`, `\`, `..`, NUL, reserved Windows names `CON`/`NUL`), `sanitize_path_within(root, candidate)` (prevents *path traversal*).
  - **Web / HTTP / HTML:** `sanitize_header_value` (rejects `\r`/`\n` against *HTTP Response Splitting / CRLF injection*), `sanitize_url_safe_scheme` (strips embedded control bytes before validating `http:`/`https:`/`mailto:`), `sanitize_html(raw, policy)` (tag and attribute allowlist, strips `on*`, `javascript:`, `<script>`/`<style>`).
  - **SQL / Logs:** `sanitize_log_line` (prevents *log forging* via `\n`/`\r`/ANSI escapes), SQL parameterized placeholder helpers (`?`, `$1`).

---

### Domain 4 — Low-Level Networking, DNS, and TLS (`std.net`, `std.dns`, `std.tls`)
**Priority: P0–P1 (Mandatory foundation for real `std.http`)**

- **`std.net` (NEW — Real sockets with RAII `impl Drop`):**
  - **Addresses (Tier A `no_alloc`):** `struct Ipv4Addr` (`FixedArray[UInt8, 4]`), `struct Ipv6Addr` (`FixedArray[UInt8, 16]`), `enum IpAddr`, `struct SocketAddr`, `struct Cidr` (`contains?`), strict IPv4/IPv6 parsers and formatters.
  - **TCP:**
    - `struct TcpListener` (`impl Drop`): `bind(addr)`, `accept -> Result[(TcpStream, SocketAddr), NetError]`, `local_addr`, `set_nonblocking!`, `set_reuse_addr!`, `set_reuse_port!`.
    - `struct TcpStream` (`impl Drop`, implements `Reader` + `Writer`): `connect(addr)`, `connect_timeout(addr, dur)`, `read!`, `write!`, `write_all!`, `peek!`, `shutdown!(ShutdownMode)`, `set_read_timeout!`, `set_write_timeout!`, `set_nodelay!`, `set_keepalive!`, `set_nonblocking!`, `peer_addr`, `local_addr`, `fd`.
  - **UDP:** `struct UdpSocket` (`impl Drop`): `bind`, `connect`, `send_to`, `recv_from`, `set_broadcast!`, `join_multicast_v4!`, timeouts.
  - **Unix Domain Sockets (high-performance IPC):** `struct UnixListener`, `struct UnixStream`, `struct UnixDatagram` (`impl Drop`, supporting filesystem paths and Linux abstract sockets).
  - **`enum NetError`:** faithful mapping of `ECONNREFUSED`, `ECONNRESET`, `EADDRINUSE`, `EADDRNOTAVAIL`, `ETIMEDOUT`, `EHOSTUNREACH`, `ENETUNREACH`, `EPIPE`, `EAGAIN`/`EWOULDBLOCK`, `DnsFailure`.
- **`std.dns` (NEW):**
  - `dns_lookup_host(host: StrView) -> Result[Array[IpAddr], NetError]` (thread-safe `getaddrinfo`), `dns_resolve(host, port) -> Result[Array[SocketAddr], NetError]`, `dns_reverse_lookup(ip)` (`getnameinfo`).
  - DNS wire-format packet codec (RFC 1035, Tier A `no_alloc`) for direct UDP/DoH queries.
- **`std.tls` (NEW — HTTPS and encrypted sockets):**
  - Safe wrapper using `extern_spec` + `impl Drop` over OpenSSL 3 / mbedTLS / `rustls-ffi` (selectable via link backend, minimal auditable TCB).
  - `struct TlsClientConfig` (system CA roots, custom PEM certificates, SNI, ALPN `["h2", "http/1.1"]`, strict verification by default), `struct TlsServerConfig` (cert chain + private key).
  - `struct TlsStream` (`impl Drop`, implements `Reader` + `Writer`): `tls_connect(tcp, host, cfg)`, `tls_accept(tcp, cfg)`, `alpn_protocol`, `peer_cert_info`.

---

### Domain 5 — Production Web Stack (`std.http` v2, `std.ws`, `std.sse`, `std.url` v2, `std.html` v2)
**Priority: P1 (Flagship high-level networking stack)**

- **`std.http` (REAL REWRITE / EXPANSION over `std.net` + `std.tls`):**
  - **Pure protocol layer (Tier A, verified and I/O-free):**
    - `enum HttpMethod` (`Get | Post | Put | Patch | Delete | Head | Options | Connect | Trace | Custom(String)`).
    - `struct HttpHeaders` v2: **multi-value** support (`append!` vs `set!`, `get_all(name)`), efficient case-insensitive lookup, strict validation against **CRLF injection** (rejects `\r`/`\n`/`\0` in header names and values).
    - `struct Cookie` + `CookieJar`: full RFC 6265 support (`Domain`, `Path`, `Expires`, `Max-Age`, `HttpOnly`, `Secure`, `SameSite=Strict|Lax|None`, `Partitioned`).
    - Complete HTTP/1.1 parser/serializer (RFC 9110/9112): request line, status line, headers with size and count limits, `Content-Length` and `Transfer-Encoding: chunked` framing + trailers, *request smuggling* protection (rejects simultaneous `CL` + `TE`), `100-continue`.
    - Body codecs: `application/x-www-form-urlencoded`, `multipart/form-data` (file uploads), transparent `gzip`/`deflate`/`zstd` compression, `Range` requests.
  - **HTTP Client (`HttpClient`):**
    - Ergonomic API: `http_get(url)`, `http_post_json(url, body)`, `HttpClient.new` with keep-alive connection pooling, redirect following (301/302/303/307/308 with max hops and cross-host `Authorization` stripping), granular timeouts (`connect`, `read`, `write`, `total`), backoff retries, Basic/Bearer auth, HTTP/`CONNECT` proxies, streaming large responses directly to `File`/`Writer`.
  - **HTTP Server (`HttpServer` + `Router`):**
    - `HttpServer.bind("0.0.0.0:8080")` with worker pool over `std.sync`/`std.thread` (and future non-blocking `Reactor`), keep-alive, body/header/timeout limits against Slowloris, *graceful shutdown* via `std.signal`.
    - `struct Router`: per-method routes, path parameters (`/users/:id`), wildcards (`/static/*path`), route groups, middleware chains (logging, CORS, compression, rate limiting, auth), static file server with MIME + `ETag` + `If-None-Match` + *path traversal* protection.
    - `struct Request` & `struct Response` with helpers (`res.json(200, body)`, `res.html(200, ...)`, `res.file(path)`, `res.redirect(url)`, `req.param("id")`, `req.query("page")`, `req.json_body`).
  - **Subsequent phase:** HTTP/2 (binary framing, HPACK, multiplexing via ALPN).
- **`std.ws` (NEW — RFC 6455 WebSockets):**
  - HTTP `Upgrade: websocket` handshake (SHA-1 + Base64), framing (Text/Binary/Ping/Pong/Close), mandatory client→server masking, fragmentation, client and server `WsStream`.
- **`std.sse` (NEW — Server-Sent Events):**
  - Streaming `text/event-stream` parser and emitter (`id:`, `event:`, `data:`, `retry:`, reconnection via `Last-Event-ID`).
- **`std.url` (UPGRADE):**
  - `userinfo` support, authority-less schemes (`mailto:`, `data:`, `urn:`), scheme-relative URLs (`//cdn...`), `.`/`..` segment normalization (RFC 3986), strict separation between path percent-decoding (does not convert `+`) and `form_decode`, multi-value query params, `0..65535` port validation.
- **`std.html` (UPGRADE):**
  - Lightweight HTML tokenizer/parser (text/link/attribute extraction), allowlist HTML sanitizer (`html_sanitize`), full decoding of numeric Unicode entities and common HTML5 named entities, multi-attribute `HtmlBuilder` with tag/attribute name validation.

---

### Domain 6 — Concurrency, Synchronization, and Parallelism (`std.sync`, `std.atomic`, `std.channel`, `std.thread`, `std.par`, `std.async`)
**Priority: P1**

- **`std.atomic` (NEW — `no_alloc`):**
  - `enum Ordering` (`Relaxed | Acquire | Release | AcqRel | SeqCst`).
  - `AtomicI64`, `AtomicU64`, `AtomicI32`, `AtomicU32`, `AtomicBool`, `AtomicPtr`: `load`, `store`, `swap`, `compare_exchange`, `fetch_add`, `fetch_sub`, `fetch_and`, `fetch_or`, `fetch_xor`, `atomic_fence`, `spin_loop_hint`.
- **`std.sync` (NEW):**
  - `Mutex[T]` (`impl Drop`, `lock!`, `try_lock!`, and `lock do |v| ... end` in P2), `RwLock[T]` (`read_lock!`, `write_lock!`), `Condvar` (`wait!`, `wait_timeout!`, `notify_one!`, `notify_all!`), `Barrier`, `Once` / `OnceLock[T]`, `Semaphore`, `SpinLock[T]` (`no_alloc`), `Arc[T]` (atomic shared reference safe across `task_scope` tasks).
- **`std.channel` (NEW):**
  - Bounded/unbounded MPSC and MPMC `Channel[T]` (`send!`, `try_send!`, `recv!`, `try_recv!`, `recv_timeout!`, `close!`), `Oneshot[T]`, lock-free `SpscRing[T, N]` (`no_alloc` for audio/embedded), `channel_select` multiplexer.
- **`std.thread` (NEW):**
  - `thread_sleep_ms`, `thread_sleep_ns`, `thread_sleep(Duration)`, `thread_yield_now`, `thread_current_id`, `thread_available_parallelism`, configurable `ThreadPool` with work-stealing queue and clean shutdown.
- **`std.par` (NEW — High-level exposure of the existing parallel engine in `demantoid_rt.c`):**
  - `par_num_threads()`, `par_for(start, end, grain) { |lo, hi| ... }`, `par_map`, `par_reduce` (including `min`/`max`/custom combiners), `par_filter`, `par_sort!`.
- **`std.async` (NEW — Advanced phase):**
  - `CancellationToken`, `Deadline`/`TimerWheel`, event-driven `Reactor` over `std.sys.Poller` (`epoll`/`kqueue`) for thousands of concurrent connections without one thread per socket.

---

### Domain 7 — Security, Production Cryptography, and Identifiers (`std.crypto` v2, `std.rand` v2, `std.uuid`)
**Priority: P1**

- **`std.rand` (CRITICAL UPGRADE):**
  - **Kernel CSPRNG:** `csprng_fill!(mut buf)` and `csprng_u64()` backed by `getrandom(2)` / `/dev/urandom` / `arc4random_buf` / `BCryptGenRandom`.
  - Fix modulo bias in `next_i64_range!` (rejection sampling / Lemire's method), add `Xoshiro256++` / `Pcg64`, `next_bytes!`, distributions (Box-Muller Normal, Exponential, Poisson, Bernoulli, weighted sampling), and generic `shuffle!`.
- **`std.crypto` (MAJOR UPGRADE):**
  - **Streaming API** (`Sha256.new` → `update!(bytes)` → `finalize -> Digest32`) + raw binary digests alongside hex.
  - New hashes: `SHA-512`, `SHA-384`, `SHA-3 / Keccak`, `BLAKE3`, `SHA-1` (explicitly marked legacy/WebSocket-only).
  - MAC & KDF: `HMAC-SHA256`/`512` (streaming + raw), `HKDF-SHA256`, `PBKDF2-HMAC-SHA256`, `Argon2id` (secure password hashing).
  - Authenticated encryption (AEAD): `ChaCha20-Poly1305`, `XChaCha20-Poly1305`, `AES-256-GCM` (with AES-NI / ARMv8 Crypto support via LLVM).
  - Asymmetric cryptography and tokens: `Ed25519` (signatures), `X25519` (key exchange), `JWT`/`JWS`, basic PEM/DER parsing.
  - Cryptographic hygiene: `crypto_zeroize!(mut buf)` (volatile scrub on `drop!`) and optimizer barrier in `ct_eq?`.
- **`std.uuid` (NEW):**
  - Value type `struct Uuid { bytes: FixedArray[UInt8, 16] }`: `uuid_v4()` (**CSPRNG-backed**), `uuid_v5(ns, name)`, `uuid_v7()` (timestamp-sortable), `uuid_parse(s) -> Result[Uuid, ParseError]`, `to_string`, `to_urn`, plus `struct Ulid`.

---

### Domain 8 — Generic Collections, Text, Compression, Formats, Time, Logging, and Databases
**Priority: P1–P2**

- **Generic collections (UPGRADE `std.map`, `std.set`, `std.array`, `std.algo`, `std.range` + NEW):**
  - Generic `Map[K, V]` and `Set[T]` with **randomly seeded SipHash-2-4** (anti-HashDoS), `Option[V]` API, zero-copy iterators, `merge!`/`retain!`/`entry`.
  - New structures: `Deque[T]` (O(1) double-ended queue), `BinaryHeap[T]` / `PriorityQueue[T]`, `BTreeMap[K, V]` / `BTreeSet[T]` (ordered, range queries), `LruCache[K, V]`, `BitVec` (dynamic), `UnionFind` (DSU), `Trie`, `Graph` (BFS/DFS/Dijkstra/toposort).
  - `std.algo` v2: **introsort/timsort** (guaranteed O(N log N) and stable), `sort_by!`, generic `bsearch`, KMP/Aho-Corasick.
  - `std.array` v2: generic `Array[T]` (`zip`, `chunk`, `windows`, `flatten`, `partition`, `group_by`, `find -> Option[T]`, O(N) hash-based `uniq`).
  - `std.range` v2: `step`, reversed ranges, interval intersection/merging.
- **Text, Regex, Unicode, and Formatting (`std.regex`, `std.unicode`, `std.fmt`, `std.diff`, upgraded `std.string`):**
  - `std.regex` (NEW): linear-time Thompson NFA/DFA engine **O(N·M), 100% ReDoS-free** (match, find, find_all, captures, replace, split).
  - `std.unicode` (NEW): UTF-8 validation, codepoint (`Char`) and grapheme cluster iteration, Unicode case folding, display width (for `TableBuilder`), NFC/NFD normalization.
  - `std.fmt` (NEW): format specifiers (alignment, width, precision, hex/bin/oct, thousands separators, scientific notation) and `Display`/`Debug` traits.
  - `std.diff` (NEW): Myers line-by-line diff algorithm and *unified diff* output.
  - `std.string` (UPGRADE): make `str_reverse`/`str_truncate`/padding UTF-8-aware (retaining `*_bytes` variants), add `str_dedent`, `str_pascal_case`, `str_title_case`.
- **Compression and Archives (`std.compress`, `std.archive`):**
  - `std.compress`: `gzip`, `zlib`/`deflate`, `zstd`, `lz4` (streaming + one-shot; pure Demantoid for deflate/lz4 or audited `extern_spec` for `libz`/`libzstd`).
  - `std.archive`: `.tar` (POSIX ustar/pax) and `.zip` reading/writing (with *zip slip* and *zip bomb* protection).
- **Formats and Serialization (UPGRADE `json`/`yaml`/`toml`/`csv`/`conf`/`md`/`encoding` + NEW `std.xml`, `std.cbor`):**
  - `std.json` v2: `enum JsonValue` (single-pass O(N) typed DOM), `json_parse -> Result[JsonValue, JsonError]` (with line/column), pretty-printer, NDJSON streaming, UTF-16 surrogate pair (`\uD83D\uDE00`) and escaped-brace fixes, JSON Pointer (RFC 6901).
  - `std.toml` v2 (full TOML 1.0: `[[array_of_tables]]`, inline tables `{...}`, dotted keys, multiline `"""`, integers with `_`, `0x`/`0o`/`0b`, dates, typed errors).
  - `std.yaml` v2 (arbitrary nesting, lists of maps, `|`/`>` block scalars, `---` multi-document, escaping in `YamlBuilder`).
  - `std.csv` v2 (streaming over `BufReader`, configurable delimiter across all functions, UTF-8 BOM, typed errors).
  - `std.conf` v2 (`\"`/`\n` escapes, `conf_get_or` fix for `""`, `${VAR}` interpolation, last-wins semantics).
  - `std.md` v2 (nested inline spans, images, `\` escapes, GFM tables, task lists, nested lists, hardening of `md_is_safe_url?`).
  - `std.encoding` v2 (decoders returning `Result[ByteBuf, DecodeError]`, strict canonical Base64, Base32/Base58/Base85/Bech32, varint/LEB128, PEM).
  - New: `std.xml` (streaming parser + safe XXE-free builder) and `std.cbor` / `std.msgpack` (compact binary serialization).
- **Time, Logging, and Persistence (`std.time` v2, `std.log` v2, `std.sqlite`):**
  - `std.time` v2: nanosecond `Duration`, sub-second `DateTime`, **ISO-8601 / RFC-3339 parser**, `strftime`/`strptime`, date arithmetic, day of week, UTC offsets and IANA TZDB timezones, `Timer`/`Ticker`.
  - `std.log` v2: `Trace` and `Fatal` levels, ISO-8601 timestamps, multiple structured key-value fields (`info_kv!`), full JSON escaping for `< 0x20`, configurable sinks (file, size/date rotation, mutex-locked stdout/stderr with TTY color), level configuration via `LOG_LEVEL`.
  - `std.sqlite` (NEW): safe binding via `extern_spec("sqlite3", link: "sqlite3")` + `impl Drop`, parameterized *prepared statements* (0 SQL injection), RAII transactions, and typed row mapping.

---

### Domain 9 — Numerical Computing, Explicit SIMD, and High-Performance Data Structures
**Priority: P2–P3**

- **`std.simd` (NEW — `no_alloc`):** Portable vectors (`Vec4f64`, `Vec4f32`, `Vec8i32`, `Vec16u8`, `Vec32u8`) lowering to LLVM `<N x T>` vectors (AVX2/AVX-512 on x86_64, SSE4 on x86, NEON/SVE on ARM64, RVV on RISC-V, SIMD128 on WASM).
- **`std.decimal` (NEW):** Exact base-10 decimal arithmetic (128-bit) for finance/accounting (ideal for combining with `verified total def`).
- **`std.bigint` & `std.complex` (NEW):** Arbitrary-precision integers (`BigInt`/`BigUint`), `Rational`, `Complex64`.
- **Low-level and Data Science upgrades:**
  - `std.checksum` v2: **CRC32C** (hardware `crc32` instruction on x86_64/ARM64), **xxHash64 / XXH3**, **SipHash-2-4**, CRC-64, and streaming `Hasher` structs.
  - `std.math` v2: `asin`/`acos`/`atan`, hyperbolics (`sinh`/`cosh`/`tanh`), `hypot`, `expm1`, `ln1p`, `trunc`, `copysign`, `fma`, `is_inf?`, `mod_pow`, `ext_gcd`, `Float32`.
  - `std.stats` v2: distributions (Normal, Student-t, Chi2, Binomial, Poisson), hypothesis tests, Spearman/Kendall rank correlations, `NaN` handling.
  - `std.linalg` v2: `mat_sub`, NxN determinant/inverse, `solve(A, b)`, LU/QR/Cholesky/SVD decompositions, sparse matrices (CSR).
  - `std.pool` & `std.region` v2: O(1) freelist in `DmPool` (previously O(N)), `arena.alloc[T]`, and `reset!`/`checkpoint` in `DmRegion`.

---

## 5. Execution Roadmap (Phases and Multi-Agent Parallelization)

Implementation is structured into **5 incremental phases** with disjoint file ownership so multiple parallel teams can execute concurrently without conflicts:

| Phase | Primary Focus | Key Deliverables | Suggested Parallel Teams |
| :--- | :--- | :--- | :--- |
| **Phase 0 — Compiler Foundations** | Critical P0 + P1 prerequisites | Recursive drop glue (`Struct`/`Option`/`Result`/`Array`), transitive `dm audit`, `as_mut_ptr`/`Ffi.bytes_from_ptr`/`errno`, `demantoid_rt.c` fixes (`stat`, `nanosleep`, streams), generics in `typeck` | 3 agents (`codegen-raii`, `typeck-generics`, `rt-sys-core`) |
| **Phase 1 — Kernel, FS, Processes, Shell, and CLI** | High-priority systems core | `std.sys`, `std.os`, `std.signal`, `std.env`, `std.fs` (`File`/`Dir`/`TempFile`/`BufReader`), `std.io` v2 (`stdin`/`Result`), `std.process` (`Command`/`Child`/`Pipeline`), `std.shell` (`bash`/`sh`/`pwsh`/`cmd` + quoting), declarative `std.cli` v2, `std.sanitize`, `std.term` | 5 agents (`fs-io`, `sys-os-signal`, `process-shell`, `cli-sanitize`, `term-path`) |
| **Phase 2 — Real Networking, TLS, and Production Web** | From string helpers to production networking and HTTP | `std.net` (`Tcp`/`Udp`/`Unix`), `std.dns`, `std.tls`, `std.http` v2 (Client + Server + Router + Chunked + Cookies + Multipart), `std.ws`, `std.sse`, `std.url` v2, `std.html` v2 | 4 agents (`net-dns`, `tls-crypto-csprng`, `http-core-client`, `http-server-ws-sse`) |
| **Phase 3 — Concurrency and Production Cryptography** | Safe multithreading and real security | `std.atomic`, `std.sync` (`Mutex`/`RwLock`/`Condvar`/`Arc`), `std.channel`, `std.thread`, `std.par`, `std.crypto` v2 (CSPRNG, streaming SHA/BLAKE3, HKDF/Argon2, ChaCha20-Poly1305, AES-GCM, Ed25519), `std.uuid` | 4 agents (`atomic-sync`, `channel-thread-par`, `crypto-aead-kdf`, `rand-uuid`) |
| **Phase 4 — Generic Collections, Text, Compression, and Formats** | Parity with mature stdlibs (Rust/Go/Ruby) | `Map[K,V]`/`Set[T]`/`Deque`/`Heap`/`BTreeMap`/`LruCache`, `std.regex` (ReDoS-free), `std.unicode`, `std.fmt`, `std.compress` (`gzip`/`zstd`/`lz4`), `std.archive` (`tar`/`zip`), `std.json` DOM v2, `std.toml`/`yaml`/`csv`/`md` v2, `std.time` v2, `std.log` v2, `std.sqlite` | 5 agents (`collections`, `regex-unicode-fmt`, `compress-archive`, `formats-v2`, `time-log-sqlite`) |
| **Phase 5 — Advanced Compute, SIMD, and Async** | Extreme scale and bare-metal | `std.simd`, `std.mmio`, `std.decimal`, `std.bigint`, `std.checksum` v2 (CRC32C/xxHash/SipHash), `std.linalg`/`stats`/`math` v2, `std.async` (`Reactor` over `epoll`/`kqueue`) | 4 agents (`simd-mmio`, `decimal-bigint`, `hashes-datasci`, `async-reactor`) |

---

## 6. Quality and Verification Criteria for Every New Module

1. **Zero-Leak by construction:** Every OS handle (`File`, `Dir`, `OwnedFd`, `TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`, `Child`, `Mmap`, `TempFile`, `TempDir`, `TlsStream`, `Mutex`, `Channel`, `DynLib`) implements `impl Drop` and has E2E tests covering automatic cleanup on normal scope exit and early `return` (`try` / `or return`).
2. **Secure by default:** `Command` never invokes a shell; `std.shell` enforces explicit quoting and rejects `\0`; `std.http` rejects CRLF injection and request smuggling; `std.crypto` uses the kernel CSPRNG and zeroizes secrets; `std.regex` and `std.glob` guarantee linear/polynomial time (0 ReDoS).
3. **Formal verification + transparent TCB:** Every module includes `verified total def` functions for its arithmetic/state invariants (`dm verify` with `0 sorry`), clean `dm check`, and `dm audit` explicitly reporting every `extern_spec`/`trusted` boundary.
4. **Multi-architecture compatibility and `-O3`:** All new modules must compile with zero warnings under `-O0`..`-O3`, and Tier A (`no_alloc`) modules must cross-compile across all 6 architectures (`x86_64`, `x86`, `arm64`, `arm32`, `riscv64`, `wasm32`).

---

## 7. Completed Implementation and Verification Summary

### Phase 0 — Compiler and Runtime Foundations (Completed)
- **`runtime/demantoid_rt.c` (1,913 → 5,148 LOC):** +133 new OS/FS/kernel/proc/net/DNS/CSPRNG/C11 atomics/pthreads/channels/thread/crypto-zeroize shims, compiling with 0 warnings.
- **`demantoid-codegen-llvm`:** complete recursive drop glue (`Struct`, `Option`, `Result`, `Array`, `impl Drop`), `extern_spec("dm_rt")` ABI for `StrView`/`Bytes`, `%DmString` alignment (`[3 x {sz}]`), `FixedArray` clamping in struct-init, `.to_i8`/`.to_i16`/`.to_i32`/`.to_u16`/`.to_u32`/`.to_f32`/`.to_f64` casts.
- **`demantoid-typeck` & `demantoid-verify`:** coexistence of `struct File` with the 6 legacy builtins, new buffer/FFI/Clock methods, and transitive `dm audit` across all imported modules.

### Verified Deliverables by Team (8 Teams · 9 Domains)

| Team | Domains | New Modules (`std/`) | Upgraded Modules (`std/`) | E2E Program (`-O2` & `-O3`) | Verified Modules | Verified Theorems | Status |
| :--- | :--- | :---: | :---: | :--- | :---: | :---: | :---: |
| **`fs-io`** | Dom. 1 (FS, IO, Path, Buf) | 2 (`fs`, `buf`) | 2 (`io`, `path`) | `programs/21_std_fs_io_buf.dm` | 3 | **14 / 14** | Verified (#42) |
| **`sys-os`** | Dom. 2 (Sys, OS, Signal, Env, Term, Bare-Metal) | 7 (`sys`, `os`, `signal`, `env`, `term`, `mem`*, `mmio`*) | 1 (`ansi`) | `programs/22_std_sys_os_kernel.dm` | 7 | **53 / 53** | Verified (#41) |
| **`proc-cli`** | Dom. 3 (Process, Shell, CLI v2, Sanitize) | 3 (`process`, `shell`, `sanitize`) | 1 (`cli`) | `programs/23_std_process_shell_cli.dm` | 4 | **20 / 20** | Verified (#24) |
| **`net-web`** | Dom. 4 & 5 (Net, DNS, TLS, HTTP v2, WS, SSE) | 5 (`net`, `dns`, `tls`, `ws`, `sse`) | 3 (`http`, `url`, `html`) | `programs/24_std_net_http_ws.dm` | 8 | **34 / 34** | Verified (#45) |
| **`sync-crypto`** | Dom. 6 & 7 (Atomics, Sync, Channel, Par, Async, Crypto v2, UUID) | 7 (`atomic`, `sync`, `channel`, `thread`, `par`, `async`, `uuid`) | 2 (`crypto`, `rand`) | `programs/25_std_sync_crypto_uuid.dm` | 9 | **29 / 29** | Verified (#34) |
| **`collections-text`** | Dom. 8a (Regex, Unicode, Fmt, Diff, Collections) | 5 (`regex`, `unicode`, `fmt`, `diff`, `collections`) | 6 (`map`, `set`, `array`, `algo`, `range`, `string`) | `programs/26_std_collections_regex_unicode.dm` | 9 | **62 / 62** | Verified (#32) |
| **`formats-db`** | Dom. 8b (Compress, Archive, XML, CBOR, SQLite, Formats, Time, Log) | 5 (`compress`, `archive`, `xml`, `cbor`, `sqlite`) | 9 (`json`, `toml`, `yaml`, `csv`, `conf`, `md`, `encoding`, `time`, `log`) | `programs/27_std_formats_compress_db.dm` | 8 | **48 / 48** | Verified (#46) |
| **`numeric-simd`** | Dom. 9 (SIMD, Decimal, BigInt, Complex, Hashes, Math/Stats/Linalg) | 4 (`simd`*, `decimal`*, `bigint`, `complex`*) | 8 (`checksum`*, `math`, `stats`, `linalg`, `pool`, `region`, `endian`*, `bits`*) | `programs/28_std_numeric_simd_hashes.dm` | 12 | **111 / 111** | Verified (#40) |
| **8-team subtotal** | **Domains 1–9** | **38 new** | **32 upgraded** | **8 new (`21..28`)** | **60** | **371 / 371** | **100% PASS** |
| **Untouched base** | Unchanged modules (`bytes`, `ffi`, `glob`, `prelude`, `ringbuf`*, `semver`) | — | 6 untouched | 20 existing (`01..20`) | 4 | **21 / 21** | **20/20 PASS** |
| **TOTAL `std/`** | **Complete Standard Library** | **76 `std/*.dm` modules (38,675 LOC)** | **9 `no_alloc` modules*** | **28 E2E programs (`01..28`)** | **64** | **392 / 392** | **VERIFIED** |

> \* `no_alloc` modules (9 total: `std/bits.dm`, `std/checksum.dm`, `std/complex.dm`, `std/decimal.dm`, `std/endian.dm`, `std/mem.dm`, `std/mmio.dm`, `std/ringbuf.dm`, `std/simd.dm`), verified with clean cross-compilation (`dm build --target arm64` and `dm build --target x86`).

### Confirmed Quality Gates
- **`dm check` & `dm fmt --check`:** 100% PASS across all new and upgraded modules and `programs/01..28`.
- **`dm verify`:** **392/392 theorems natively proved** (281 `verified total def` across 64 `std/*.dm` modules, `verifier=PASS`).
- **`dm audit`:** Clean transitive TCB across all Tier B modules (`extern_spec("dm_rt")` / `extern_spec("sqlite3", link: "sqlite3")` + justified `trusted(reason: ...)` blocks + RAII `impl Drop` on all OS and DB handles).
- **Native execution (`-O2` and `-O3`):** all 8 new E2E programs (`programs/21..28`) pass at `-O2` and `-O3`; all 20 existing programs (`programs/01..20`) pass 20/20 at `-O2` (100% backwards compatibility).
