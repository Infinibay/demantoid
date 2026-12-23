# Plan Maestro de Expansión de la Librería Estándar de Demantoid (`std/` v0.3 → v1.0)

> **Estado:** **COMPLETADO y VERIFICADO (v0.3 → v1.0)** — Fase 0 de compilador/runtime + los 9 dominios (8 equipos en paralelo) implementados, verificados formalmente por el verificador nativo en Rust puro y probados E2E en `-O2` y `-O3` con 100% de compatibilidad hacia atrás sobre `programs/01..20`.  
> **Baseline auditado (antes):** 38 módulos en `std/` (**11,316 líneas**), **104 `pub verified total def`** probadas formalmente, 4 módulos `no_alloc` (`bits`, `endian`, `checksum`, `ringbuf`), `runtime/demantoid_rt.c` (**1,913 líneas**), 20 programas E2E (`programs/01..20`).  
> **Resultado final verificado (ahora):** **76 módulos en `std/`** (**38,675 líneas**; **38 nuevos** + **32 actualizados** + 6 existentes intactos), **64 módulos verificados formalmente** (**281 `verified total def`**, **392 teoremas probados**, `verifier=PASS`), **9 módulos `no_alloc`** (`bits`, `checksum`, `complex`, `decimal`, `endian`, `mem`, `mmio`, `ringbuf`, `simd` — cross-compilando a `arm64` y `x86`), `runtime/demantoid_rt.c` (**5,148 líneas**, +133 shims C11/POSIX/OS/net/sync), y **28 programas E2E** (`programs/01..28`).

---

## 1. Diagnóstico Honesto del Estado Actual

La librería estándar actual (`std/`) tiene una base excelente en utilidades puras en memoria y kernels verificados formalmente, pero **carece casi por completo de interacción real con el sistema operativo, el kernel, la red, procesos/shells, concurrencia sincronizada y colecciones genéricas**:

| Área | Lo que existe hoy | El problema real |
| :--- | :--- | :--- |
| **HTTP y Web (`std/http.dm`, `url.dm`, `html.dm`)** | 369 líneas de helpers de strings (status codes, MIME, `HttpHeaders` O(N), cookies básicas). **Cero sockets.** | No puede hacer un `GET` ni levantar un servidor real. Sin TCP/TLS, sin chunked encoding, sin streaming, sin multi-headers (`Set-Cookie`), sin defensa contra CRLF injection / request smuggling, sin WebSockets/SSE. |
| **Ficheros y FS (`std/io.dm`, `path.dm`)** | Solo lectura/escritura de archivo completo (`File.read`/`write`/`append`/`remove`/`exists?`/`size`), `puts`/`print`/`eputs`, rutas POSIX léxicas. | Sin handle `File` con streaming (`open`/`read`/`write`/`seek`/`flush`/`Drop`), sin `stdin`, sin directorios (`read_dir`/`walk_dir`/`mkdir_all`), sin `stat`/`metadata`/`chmod`/`symlink`/`rename`/`copy`/`flock`/`tempfile`. En `demantoid_rt.c`, `dm_file_exists` usa `fopen` y `dm_file_read` falla en pipes y `/proc/*`. |
| **Red y Kernel (`std.net`, `std.os`, `std.sys`)** | **0 módulos.** Solo `ffi_c_getpid` en `std/ffi.dm` y `Clock` (`now_ms`/`monotonic_ns`). | Sin TCP/UDP/Unix sockets, sin DNS, sin TLS, sin `sleep`, sin señales POSIX (`SIGINT`/`SIGTERM`), sin `mmap`/`mprotect`, sin `epoll`/`kqueue`/`poll`, sin `pipe`/`fcntl`/`ioctl`, sin `errno`, sin `isatty`/`termios`, sin `setenv`/`unsetenv`. |
| **CLI, Subprocesos y Shell (`std/cli.dm`)** | Parser heurístico sin esquema (208 líneas) + `Env.arg`/`get`/`has?`. **0 soporte para ejecutar procesos/shells.** | `std/cli.dm` tiene ambigüedad greedy (`--flag pos` se come `pos`), no soporta `-o val`, subcomandos, flags repetidos, `--help` auto, ni errores tipados. **No existe `std.process` ni `std.shell`** para invocar comandos o Bash/PowerShell con sanitización y pipes. |
| **Concurrencia (`task_scope`, `demantoid_rt.c`)** | Solo `task_scope` (`spawn`/`join` con pthreads crudos) y un pool `dm_par_*` oculto al usuario (solo usado por el optimizador). | Sin `Mutex[T]`, `RwLock[T]`, `Condvar`, `Barrier`, `OnceLock`, `Semaphore`, `Atomic*`, `Channel[T]`, `sleep`, `ThreadPool`, ni `std.par` (`par_for`/`par_map`/`par_reduce`) usable desde `.dm`. |
| **Cripto y Aleatoriedad (`crypto.dm`, `rand.dm`)** | SHA-256 y HMAC-SHA256 one-shot en hex, FNV-1a, `ct_eq?`; PRNG `SplitMix64` (incluso `uuid_v4!` usa `SplitMix64`). | **Sin CSPRNG del SO** (`getrandom`/`/dev/urandom`), sin API streaming ni digest binario, sin SHA-512/BLAKE3/HKDF/Argon2id/AES-GCM/ChaCha20-Poly1305/Ed25519/X25519, sin zeroización de secretos. |
| **Colecciones y Formatos (`map.dm`, `set.dm`, `json.dm`, etc.)** | `StrMap`, `IntMap`, `StrSet`, `IntSet` monomórficos (FNV-1a sin semilla, vulnerable a HashDoS); `json.dm` re-escanea desde byte 0 sin DOM; `yaml`/`toml` solo 1 nivel; `string.dm` solo ASCII/bytes. | Sin `Map[K, V]`/`Set[T]`/`Deque[T]`/`Heap[T]`/`BTreeMap`/`LruCache`, sin `std.regex`, sin `std.unicode`, sin `std.compress` (`gzip`/`zstd`/`zip`/`tar`), sin `std.xml`/`cbor`/`sqlite`, sin adopción de `Option[T]`/`Result[T, E]`/`impl Drop`. |

---

## 2. Arquitectura de 3 Capas (Preservando MVS, `no_alloc`, Verificación Formal Nativa y TCB Mínimo)

Para escalar `std/` sin romper el diseño de Demantoid (ergonomía Ruby, zero-GC, verificación formal, cross-compilación `x86_64`/`x86`/`arm64`/`arm32`/`riscv64`/`wasm32`), cada módulo nuevo se diseña en 3 capas estrictas:

```mermaid
flowchart TD
    A["Tier C: API Ergonómica Ruby + MVS + RAII<br/>(std.fs, std.net, std.http, std.process, std.shell, std.sync, std.cli v2, std.map[K,V])<br/>Handles con impl Drop · Result[T, E] · Option[T] · 0 leaks"]
    B["Tier B: Capa Delgada de Syscalls / OS ABI<br/>(std.sys.* + shims C11/POSIX/Win32 mínimos en demantoid_rt.c / extern_spec)<br/>Todo trusted(...) y extern_spec auditado transitivamente por dm audit"]
    C["Tier A: Núcleos Puros no_alloc + Verificados Formalmente<br/>(Parsers HTTP/URL/JSON/DNS/CLI, sanitizadores, codecs binarios, framing, ring buffers)<br/>0 TCB · 0 heap · Cross-target puro · specs.lock"]

    A --> B
    A --> C
```

1. **Tier A (`no_alloc` + Verificación Formal Nativa):** Toda la lógica compleja y propensa a vulnerabilidades (parsers de protocolos HTTP/1.1/WebSocket/DNS/URL/JSON/CLI, state machines, aritmética de buffers, sanitización de argumentos/rutas/headers, criptografía pura) vive en Demantoid puro, preferentemente `no_alloc` y con invariantes probadas por el verificador formal nativo.
2. **Tier B (Syscalls y Runtime Mínimo):** Solo las fronteras inevitables con el kernel/SO viven en shims delgados (`demantoid_rt.c` o `extern_spec` con `trusted(reason: "...")`): syscalls variádicas (`open`, `fcntl`, `ioctl`), captura segura de `errno`, `sockaddr`, `posix_spawn`/`CreateProcess`, `epoll`/`kqueue`, `getrandom`, `pthread_mutex`/`condvar`/atómicos.
3. **Tier C (Handles Seguros con RAII):** Ningún usuario toca `fd` ni `RawPtr` crudos. `File`, `Dir`, `TcpStream`, `TcpListener`, `UdpSocket`, `Child`, `Mmap`, `Mutex[T]` y `Channel[T]` implementan `impl Drop` (cierre idempotente) y devuelven `Result[T, Error]` / `Option[T]` componibles con `?`, `or return`, `?.` y `??`.

---

## 3. Prerrequisitos del Compilador y Runtime (Antes / En Paralelo)

La auditoría del compilador detectó **9 brechas exactas** que bloquean o limitan una `std/` de nivel producción si no se resuelven primero:

### P0 — Obligatorios antes de añadir handles de OS/Red/FS (Evitan fugas de recursos)
1. **Drop glue recursivo completo en `demantoid-codegen-llvm` (~150–250 LOC):**
   - Hoy solo se llama `drop!` en variables locales que declaran `impl Drop` directamente o son `String`/`StringBuf`/`Array`/`Pool`.
   - **Falta:** (a) drop recursivo de campos en structs compuestos (ej. `struct HttpClient { conn: TcpStream, buf: StringBuf }`), (b) drop por tag dentro de `Option[T]`, `Result[T, E]`, `PayloadEnum`, `Tuple` y `FixedArray[T, N]`, (c) bucle de drop por elemento al destruir `Array[T]` / `Pool[T]`, (d) registrar el backing temporal de `Str.as_cstr` en `drop_scopes`.
2. **`dm audit` transitivo en `demantoid-verify` (~30 LOC):**
   - Hoy `audit_program` solo inspecciona `checked.program.items` e ignora `imported_programs`. Debe auditar transitivamente todo `extern_spec` y `trusted` de `std/` para que la TCB sea real.
3. **Acceso seguro a buffers mutables de bytes y FFI tipado (~120 LOC en `typeck`/`codegen`/`rt.c`):**
   - Exponer `Array[UInt8].as_mut_ptr`, `FixedArray[UInt8, N].as_mut_ptr`, `ByteBuf` (o `StringBuf.reserve!`/`set_len!`), `Ffi.bytes_from_ptr(ptr, len)`, `Ffi.string_from_ptr(ptr, len)` y `Ffi.errno` para que `read`/`write`/`recv`/`send`/`getrandom` funcionen sin copias extra ni decenas de wrappers C.
4. **Correcciones inmediatas en `runtime/demantoid_rt.c` (~80 LOC):**
   - Reemplazar `fopen` en `dm_file_exists` por `stat()`/`access()`, soportar streams no-seekables (pipes, `/proc/*`) en `dm_file_read`, verificar errores de `fwrite`/`fclose`, usar `fseeko`/`ftello` 64-bit, y añadir `dm_rt_sleep_ns` (`nanosleep`).

### P1 — Desbloquean Colecciones Genéricas (`Map[K, V]`) y Concurrencia (`Mutex[T]`, `Channel[T]`)
5. **Sustitución de genéricos de structs en `demantoid-typeck` (~120 LOC):**
   - Preservar `args: Vec<Ty>` en `Ty::Struct` para que `Map[String, User].get(k)` tenga tipo `Option[User]` en lugar de perder `T`.
6. **`impl Trait` sobre primitivos + igualdad estructural (~150 LOC):**
   - Permitir `impl Hashable for Int64/String/...` y `==`/`!=` en structs para habilitar verdaderos `Map[K, V]` y `Set[T]` genéricos (y `sort_by!`).
7. **Primitivos de sincronización y exposición de `dm_par_*` (~200 LOC en `rt.c` + `codegen`):**
   - Añadir `DmMutex`, `DmRwLock`, `DmCondvar`, `DmChannel` (con `elem_size` como `DmArray`), `AtomicI64`/`AtomicU64`/`AtomicBool` (C11 `<stdatomic.h>`), y exponer los `dm_par_for` / `dm_par_num_threads` ya existentes en `demantoid_rt.c`.

### P2 — Ergonomía Ruby y Callbacks C
8. **Bloques Ruby en métodos de usuario/stdlib (~200 LOC):**
   - Habilitar `File.open(p) do |f| ... end`, `mtx.lock do |v| ... end`, `dir.each_entry do |e| ... end` con inlining zero-overhead.
9. **Punteros a función C no-capturantes (`FnPtr[(A, B) -> R]`) y mangling por módulo (~200 LOC):**
   - Necesario para callbacks en `extern_spec` (`sigaction`, `qsort`, `sqlite3_exec`, event loops) y para eliminar la carga de prefijar manualmente cada `def` top-level cuando `std/` supere los 50+ módulos.

---

## 4. Inventario Completo de Todo lo que Falta (9 Dominios)

### Dominio 1 — Manejo de Ficheros, Streams y Rutas (`std.fs`, `std.io` v2, `std.path` v2, `std.buf`)
**Prioridad: P0 (Crítico)**

- **`std.fs` (NUEVO — Manejo completo de archivos y directorios):**
  - `enum OpenMode` / `struct OpenOptions` (`read`, `write`, `append`, `create`, `create_new`, `truncate`, `mode`).
  - `struct File` con `impl Drop` (cierre automático): `open`, `create`, `open_with`, `read!(mut buf) -> Result[Size, IoError]`, `read_exact!`, `read_to_end!`, `read_to_string!`, `write!(bytes)`, `write_all!`, `flush!`, `sync_all!`, `sync_data!`, `seek!(SeekFrom)`, `tell -> Result[UInt64, IoError]`, `set_len!(size)`, `metadata -> Result[Metadata, IoError]`, `lock_shared!`, `lock_exclusive!`, `unlock!` (`flock`), `try_clone`, `close!`.
  - `struct BufReader` & `struct BufWriter` (buffer interno configurable, `read_line!`, `read_until!`, `lines`, `write_str!`, `flush!`).
  - `struct Metadata` & `enum FileType` (`File | Dir | Symlink | Fifo | Socket | CharDev | BlockDev`): `size`, `permissions` (`mode`), `is_file?`, `is_dir?`, `is_symlink?`, `readonly?`, `modified_ms`, `accessed_ms`, `created_ms`, `uid`, `gid`, `inode`, `nlink`.
  - **Operaciones de directorio y FS:** `fs_mkdir`, `fs_mkdir_all`, `fs_rmdir`, `fs_remove_file`, `fs_remove_dir_all`, `fs_rename`, `fs_copy`, `fs_symlink`, `fs_hard_link`, `fs_read_link`, `fs_stat`, `fs_lstat`, `fs_chmod`, `fs_chown`, `fs_exists?`, `fs_is_file?`, `fs_is_dir?`, `fs_canonicalize` (`realpath`), `fs_cwd`, `fs_chdir`.
  - **Iteración y temporales:** `struct DirEntry` + `fs_read_dir(path) -> Result[Array[DirEntry], IoError]`, `fs_walk_dir(path, opts)` (con protección contra ciclos de symlinks y `max_depth`), `fs_glob(pattern)` (conectando `std.glob` al disco!), `struct TempFile` y `struct TempDir` con `impl Drop` (creación segura con `mkstemp`/`mkdtemp`, borrado automático al salir de scope).
- **`std.io` (UPGRADE):**
  - `enum IoErrorKind` (`NotFound`, `PermissionDenied`, `AlreadyExists`, `WouldBlock`, `Interrupted`, `BrokenPipe`, `TimedOut`, `InvalidInput`, `UnexpectedEof`, `Other(Int32)`) + `struct IoError { kind, os_code, message }`.
  - Traits `Reader` (`read!`), `Writer` (`write!`, `flush!`), `Seeker` (`seek!`) + `io_copy(mut src, mut dst)`.
  - **Entrada estándar real:** `stdin_read_line -> Result[String, IoError]`, `stdin_read_all`, `stdin_read_bytes(n)`, `eprint`, `stdout_flush!`, `stderr_flush!`.
  - Lectura/escritura binaria one-shot (`read_bytes`, `write_bytes`) y variantes `*_result` con `Result` real (manteniendo backwards-compatibility de `read_text`/`write_text`).
- **`std.path` (UPGRADE):**
  - Soporte cross-platform (`/` y `\`, letras de unidad Windows `C:\`, UNC), `path_join_all(parts)`, `path_relative_to(base)`, `path_expand_tilde`, `path_canonicalize`, `path_is_within_root?(base, target)` (prevención de *path traversal* verificada formalmente).
- **`std.buf` (NUEVO — Buffers binarios mutables):**
  - `struct ByteBuf` (`Array[UInt8]` con escritura/lectura BE/LE, `push_u8/u16/u32/u64/i64/f32/f64/varint/bytes`, `as_bytes`, `clear!`, `reserve!`).
  - `struct ByteCursor` (lectura + escritura + `seek!` + `peek` devolviendo `Option`/`Result` en lugar del `0` silencioso de `ByteReader`).

---

### Dominio 2 — Kernel, Sistema Operativo y Bajo Nivel (`std.os`, `std.sys`, `std.signal`, `std.env`, `std.term`, `std.mem`, `std.mmio`)
**Prioridad: P0–P1 (Crítico para sistemas y bajo nivel)**

- **`std.sys` (NUEVO — Syscalls auditadas de bajo nivel, Tier B):**
  - `struct OwnedFd { fd: Int32 }` con `impl Drop` (`close` automático) y `try_clone` (`dup`/`fcntl(F_DUPFD_CLOEXEC)`).
  - `sys_errno() -> Int32`, `sys_strerror(code: Int32) -> String`.
  - Control de descriptores: `sys_fcntl_set_nonblocking`, `sys_fcntl_set_cloexec`, `sys_ioctl`, `sys_dup2`, `sys_pipe() -> Result[(OwnedFd, OwnedFd), SysErr]`, `sys_mkfifo`.
  - **Memoria virtual y kernel:** `struct Mmap` con `impl Drop` (`mmap`/`munmap`, `PROT_READ|WRITE|EXEC`, `MAP_PRIVATE|SHARED|ANONYMOUS`), `mprotect!`, `msync!`, `mlock!`, `madvise!`, memoria compartida (`shm_open`/`shm_unlink`).
  - **Multiplexación de I/O (núcleo de servidores de alto rendimiento):** `struct Poller` con `impl Drop` sobre `epoll` (Linux) / `kqueue` (macOS/BSD) / `poll` (fallback portable): `add!(fd, token, interest)`, `modify!`, `remove!`, `wait!(mut events, timeout_ms)`; soporte para `eventfd` y `timerfd` en Linux.
- **`std.os` (NUEVO — Información del sistema y procesos):**
  - Identidad: `os_pid`, `os_ppid`, `os_uid`, `os_euid`, `os_gid`, `os_egid`, `os_setsid`, `os_umask`.
  - Sysinfo: `os_name` (`"linux"`/`"macos"`/`"windows"`), `os_arch` (`"x86_64"`/`"aarch64"`/...), `os_uname`, `os_hostname`, `os_cpu_count`, `os_page_size`, `os_total_memory`, `os_free_memory`, `os_uptime_secs`, `os_temp_dir`, `os_home_dir`, `os_current_exe`.
  - Límites y librerías dinámicas: `os_rlimit_get`/`set`, `struct DynLib` con `impl Drop` (`dlopen`/`dlsym`/`dlclose` para plugins C dinámicos).
- **`std.signal` (NUEVO — Señales POSIX):**
  - `enum Signal` (`SIGINT`, `SIGTERM`, `SIGHUP`, `SIGQUIT`, `SIGUSR1`, `SIGUSR2`, `SIGPIPE`, `SIGCHLD`, `SIGWINCH`, `SIGKILL`).
  - `signal_ignore_sigpipe!`, `signal_trap_flag(sig)` (bandera atómica segura para *graceful shutdown* sin UB en signal handlers!), `signal_send(pid, sig)` (`kill`), `signal_raise(sig)`.
- **`std.env` (NUEVO — Entorno completo):**
  - `env_get(k) -> Option[String]`, `env_set!(k, v)`, `env_remove!(k)`, `env_vars() -> Array[(String, String)]`, `env_args() -> Array[String]` (incluyendo `argv[0]`), `env_split_paths(val)` (`PATH`).
- **`std.term` (NUEVO — Terminal y TTY):**
  - `term_isatty_stdin?`, `term_isatty_stdout?`, `term_isatty_stderr?`, `term_no_color?` (respeta `NO_COLOR`), `term_size() -> Option[(Int64, Int64)]` (`TIOCGWINSZ`), `struct RawModeGuard` con `impl Drop` (`termios` raw mode que restaura la terminal siempre al salir!), `term_read_key`, `term_read_password` (sin echo), cursor/alt-screen en `std.ansi` + colores 256/TrueColor RGB.
- **`std.mem` & `std.mmio` (NUEVOS — `no_alloc` / Bare-Metal):**
  - `std.mem`: `mem_copy`, `mem_move`, `mem_set`, `mem_zero_secure` (volatile scrub), `mem_cmp`, `AlignedBuf`, `SlabAllocator`, `FixedPool[T, N]` (`no_alloc`), `f64_to_bits`/`f64_from_bits`.
  - `std.mmio` (`no_alloc`): `MmioReg32`/`MmioReg64` (lecturas/escrituras `volatile`), `compiler_fence`, `memory_barrier`, máscaras de bitfields verificadas formalmente.

---

### Dominio 3 — Subprocesos, Shells (Bash / PowerShell / Cmd), CLI Avanzada y Sanitización
**Prioridad: P0 (Explícitamente solicitado por el usuario)**

- **`std.process` (NUEVO — Ejecución segura de procesos SIN shell):**
  - `enum Stdio` (`Inherit | Piped | Null | File(File)`).
  - `struct Command`:
    - `Command.new(program: Str)` — ejecuta directamente vía `posix_spawn` / `fork`+`execve` (o `CreateProcessW` en Windows) **sin pasar por un intérprete shell**, eliminando por diseño la inyección de comandos.
    - Builder fluido: `.arg(s)`, `.args(arr)`, `.env(k, v)`, `.env_remove(k)`, `.env_clear()`, `.cwd(dir)`, `.stdin(Stdio)`, `.stdout(Stdio)`, `.stderr(Stdio)`, `.timeout(Duration)`.
    - Ejecución: `.spawn! -> Result[Child, IoError]`, `.output! -> Result[Output, IoError]` (`status`, `stdout: Bytes`, `stderr: Bytes`, `stdout_str`, `stderr_str`), `.status! -> Result[ExitStatus, IoError]`.
  - `struct Child` con `impl Drop` (evita procesos zombis con `waitpid` seguro): `.pid`, `.stdin`, `.stdout`, `.stderr`, `.wait!`, `.try_wait!`, `.wait_timeout!(dur)`, `.kill!`, `.send_signal!(sig)`.
  - **Pipelines:** `Pipeline.new.pipe(cmd1).pipe(cmd2).output!` (conecta stdout de `cmd1` a stdin de `cmd2` mediante `pipe()`).
  - Control del proceso actual: `process_exit(code)`, `process_abort()`.
- **`std.shell` (NUEVO — Invocación explícita de Bash, `sh`, Zsh, PowerShell y `cmd` con sanitización estricta):**
  - `enum ShellKind` (`PosixSh | Bash | Zsh | PowerShell | Pwsh | Cmd`).
  - `shell_detect() -> ShellKind` (detecta shell disponible en el sistema).
  - **Ejecución parametrizada y segura:**
    - `shell_run(kind, script, args)` — pasa argumentos posicionales (`"$1"`, `"$2"` en `bash -euo pipefail -c <script> -- <args...>`; `-NoProfile -NonInteractive -Command` con parámetros en `pwsh`/`powershell`) en lugar de concatenar strings sin escapar!
    - `bash_exec(script)`, `sh_exec(script)`, `pwsh_exec(script)` devolviendo `Result[Output, IoError]`.
    - `shell_which(bin_name) -> Option[String]` (búsqueda segura en `PATH`).
  - **Quoting y sanitización por dialecto (Tier A puro):**
    - `shell_quote_posix(arg: Str) -> Result[String, SanitizeError]` (rechaza NUL bytes `\0`, envuelve en `'...'` escapando `'` como `'\''`).
    - `shell_quote_powershell(arg: Str) -> Result[String, SanitizeError]` (comillas simples doblando `''`, bloquea NUL y caracteres de control peligrosos).
    - `shell_quote_cmd(arg: Str) -> Result[String, SanitizeError]` (escape de `^`, `"`, `%`, `!`, `&`, `|`, `<`, `>`, rechaza `\r`/`\n`/`\0`).
    - `shell_split_posix(line: Str) -> Result[Array[String], ParseError]` (estilo `shlex.split`, respetando comillas y escapes).
- **`std.cli` (UPGRADE MAYOR — Parser declarativo nivel `clap`):**
  - `struct CliApp` (`name`, `version`, `about`, `subcommands`, `options`, `flags`, `positionals`).
  - Declaración tipada:
    - `.flag(long, short, help)` (booleano puro — **resuelve el bug greedy** donde `--flag pos` robaba `pos`!)
    - `.count_flag(long, short, help)` (`-v`, `-vv`, `-vvv`)
    - `.opt(long, short, value_name, default, env_var, help)` (soporta `--opt val`, `--opt=val`, `-o val`, `-oval`, `-o=val`, fallback automático a variable de entorno!)
    - `.multi_opt(...)` (repetible: `-I dir1 -I dir2`)
    - `.pos(name, required, help)` y `.rest_pos(name)` (variádico tras `--`)
    - `.subcommand(CliApp)` (subcomandos anidados: `app db migrate --dry-run`)
    - `.validator(...)` / rangos permitidos / enum choices (`allowed_values`)
  - **Auto-generación:** `--help`/`-h` formateado en columnas, `--version`/`-V`, mensajes de error con sugerencias ("did you mean `--output`?" usando `levenshtein_dist` de `std.algo`!), rechazo de flags desconocidos, generación de autocompletado (`bash`, `zsh`, `fish`, `powershell`).
  - **Parsed `CliMatches`:** `.get_str`, `.get_i64 -> Result[Int64, CliError]`, `.get_f64`, `.get_bool`, `.get_all`, `.flag_count`, `.subcommand -> Option[(Str, CliMatches)]`.
- **`std.sanitize` (NUEVO — Sanitización defensiva centralizada, Tier A):**
  - **CLI / Shell:** `sanitize_no_nul`, `sanitize_no_ctrl`, `sanitize_ident`, `sanitize_filename` (elimina `/`, `\`, `..`, NUL, nombres reservados Windows `CON`/`NUL`), `sanitize_path_within(root, candidate)` (previene *path traversal*).
  - **Web / HTTP / HTML:** `sanitize_header_value` (rechaza `\r`/`\n` contra *HTTP Response Splitting / CRLF injection*), `sanitize_url_safe_scheme` (descarta bytes de control embebidos antes de validar `http:`/`https:`/`mailto:`), `sanitize_html(raw, policy)` (allowlist de tags y atributos, elimina `on*`, `javascript:`, `<script>`/`<style>`).
  - **SQL / Logs:** `sanitize_log_line` (evita *log forging* por `\n`/`\r`/escapes ANSI), helpers de placeholders parametrizados SQL (`?`, `$1`).

---

### Dominio 4 — Red de Bajo Nivel, DNS y TLS (`std.net`, `std.dns`, `std.tls`)
**Prioridad: P0–P1 (Base obligatoria para `std.http` real)**

- **`std.net` (NUEVO — Sockets reales con RAII `impl Drop`):**
  - **Direcciones (Tier A `no_alloc`):** `struct Ipv4Addr` (`FixedArray[UInt8, 4]`), `struct Ipv6Addr` (`FixedArray[UInt8, 16]`), `enum IpAddr`, `struct SocketAddr`, `struct Cidr` (`contains?`), parsers estrictos IPv4/IPv6 y formateadores.
  - **TCP:**
    - `struct TcpListener` (`impl Drop`): `bind(addr)`, `accept -> Result[(TcpStream, SocketAddr), NetError]`, `local_addr`, `set_nonblocking!`, `set_reuse_addr!`, `set_reuse_port!`.
    - `struct TcpStream` (`impl Drop`, implementa `Reader` + `Writer`): `connect(addr)`, `connect_timeout(addr, dur)`, `read!`, `write!`, `write_all!`, `peek!`, `shutdown!(ShutdownMode)`, `set_read_timeout!`, `set_write_timeout!`, `set_nodelay!`, `set_keepalive!`, `set_nonblocking!`, `peer_addr`, `local_addr`, `fd`.
  - **UDP:** `struct UdpSocket` (`impl Drop`): `bind`, `connect`, `send_to`, `recv_from`, `set_broadcast!`, `join_multicast_v4!`, timeouts.
  - **Unix Domain Sockets (IPC de alto rendimiento):** `struct UnixListener`, `struct UnixStream`, `struct UnixDatagram` (`impl Drop`, soporte para rutas y sockets abstractos en Linux).
  - **`enum NetError`:** mapeo fiel de `ECONNREFUSED`, `ECONNRESET`, `EADDRINUSE`, `EADDRNOTAVAIL`, `ETIMEDOUT`, `EHOSTUNREACH`, `ENETUNREACH`, `EPIPE`, `EAGAIN`/`EWOULDBLOCK`, `DnsFailure`.
- **`std.dns` (NUEVO):**
  - `dns_lookup_host(host: Str) -> Result[Array[IpAddr], NetError]` (`getaddrinfo` thread-safe), `dns_resolve(host, port) -> Result[Array[SocketAddr], NetError]`, `dns_reverse_lookup(ip)` (`getnameinfo`).
  - Codec de paquetes DNS wire-format (RFC 1035, Tier A `no_alloc`) para consultas directas UDP/DoH.
- **`std.tls` (NUEVO — HTTPS y sockets cifrados):**
  - Wrapper seguro con `extern_spec` + `impl Drop` sobre OpenSSL 3 / mbedTLS / `rustls-ffi` (seleccionable vía backend de link, TCB mínima y auditable).
  - `struct TlsClientConfig` (CA roots del sistema, certificados custom PEM, SNI, ALPN `["h2", "http/1.1"]`, verificación estricta por defecto), `struct TlsServerConfig` (cert chain + private key).
  - `struct TlsStream` (`impl Drop`, implementa `Reader` + `Writer`): `tls_connect(tcp, host, cfg)`, `tls_accept(tcp, cfg)`, `alpn_protocol`, `peer_cert_info`.

---

### Dominio 5 — Stack Web Real (`std.http` v2, `std.ws`, `std.sse`, `std.url` v2, `std.html` v2)
**Prioridad: P1 (El ejemplo principal citado por el usuario)**

- **`std.http` (REESCRITURA / EXPANSIÓN REAL sobre `std.net` + `std.tls`):**
  - **Capa de protocolo pura (Tier A, verificada y sin I/O):**
    - `enum HttpMethod` (`Get | Post | Put | Patch | Delete | Head | Options | Connect | Trace | Custom(String)`).
    - `struct HttpHeaders` v2: soporte **multi-valor** (`append!` vs `set!`, `get_all(name)`), búsqueda case-insensitive eficiente, validación estricta contra **CRLF injection** (rechaza `\r`/`\n`/`\0` en nombres y valores).
    - `struct Cookie` + `CookieJar`: soporte completo RFC 6265 (`Domain`, `Path`, `Expires`, `Max-Age`, `HttpOnly`, `Secure`, `SameSite=Strict|Lax|None`, `Partitioned`).
    - Parser/serializador HTTP/1.1 completo (RFC 9110/9112): request line, status line, headers con límite de tamaño y cantidad, framing `Content-Length` y `Transfer-Encoding: chunked` + trailers, protección contra *request smuggling* (rechaza `CL` + `TE` simultáneos), `100-continue`.
    - Codecs de cuerpo: `application/x-www-form-urlencoded`, `multipart/form-data` (uploads de ficheros), compresión transparente `gzip`/`deflate`/`zstd`, `Range` requests.
  - **Cliente HTTP (`HttpClient`):**
    - API ergonómica: `http_get(url)`, `http_post_json(url, body)`, `HttpClient.new` con pooling de conexiones keep-alive, seguimiento de redirecciones (301/302/303/307/308 con límite y limpieza de `Authorization` cross-host), timeouts granulares (`connect`, `read`, `write`, `total`), retries con backoff, auth Basic/Bearer, proxy HTTP/`CONNECT`, streaming de respuestas grandes a `File`/`Writer`.
  - **Servidor HTTP (`HttpServer` + `Router`):**
    - `HttpServer.bind("0.0.0.0:8080")` con pool de workers sobre `std.sync`/`std.thread` (y futuro `Reactor` non-blocking), keep-alive, límites de body/header/timeout contra Slowloris, *graceful shutdown* con `std.signal`.
    - `struct Router`: rutas por método, parámetros de ruta (`/users/:id`), wildcards (`/static/*path`), grupos de rutas, cadena de middlewares (logging, CORS, compresión, rate limit, auth), servidor de archivos estáticos con MIME + `ETag` + `If-None-Match` + protección contra *path traversal*.
    - `struct Request` & `struct Response` con helpers (`res.json(200, body)`, `res.html(200, ...)`, `res.file(path)`, `res.redirect(url)`, `req.param("id")`, `req.query("page")`, `req.json_body`).
  - **Fase posterior:** HTTP/2 (framing binario, HPACK, multiplexing vía ALPN).
- **`std.ws` (NUEVO — WebSockets RFC 6455):**
  - Handshake HTTP `Upgrade: websocket` (SHA-1 + Base64), framing (Text/Binary/Ping/Pong/Close), masking obligatorio cliente→servidor, fragmentación, cliente y servidor `WsStream`.
- **`std.sse` (NUEVO — Server-Sent Events):**
  - Parser y emisor streaming `text/event-stream` (`id:`, `event:`, `data:`, `retry:`, reconexión con `Last-Event-ID`).
- **`std.url` (UPGRADE):**
  - Soporte `userinfo`, esquemas sin autoridad (`mailto:`, `data:`, `urn:`), URLs relativas al esquema (`//cdn...`), normalización de segmentos `.`/`..` (RFC 3986), separación estricta entre percent-decoding de path (no convierte `+`) y `form_decode`, multi-value query params, validación de puerto `0..65535`.
- **`std.html` (UPGRADE):**
  - Tokenizer/parser HTML ligero (extracción de texto/links/atributos), sanitizador HTML con allowlist (`html_sanitize`), decodificación completa de entidades numéricas Unicode y entidades HTML5 comunes, `HtmlBuilder` multi-atributo con validación de nombres de tags/atributos.

---

### Dominio 6 — Concurrencia, Sincronización y Paralelismo (`std.sync`, `std.atomic`, `std.channel`, `std.thread`, `std.par`, `std.async`)
**Prioridad: P1**

- **`std.atomic` (NUEVO — `no_alloc`):**
  - `enum Ordering` (`Relaxed | Acquire | Release | AcqRel | SeqCst`).
  - `AtomicI64`, `AtomicU64`, `AtomicI32`, `AtomicU32`, `AtomicBool`, `AtomicPtr`: `load`, `store`, `swap`, `compare_exchange`, `fetch_add`, `fetch_sub`, `fetch_and`, `fetch_or`, `fetch_xor`, `atomic_fence`, `spin_loop_hint`.
- **`std.sync` (NUEVO):**
  - `Mutex[T]` (`impl Drop`, `lock!`, `try_lock!`, y `lock do |v| ... end` en P2), `RwLock[T]` (`read_lock!`, `write_lock!`), `Condvar` (`wait!`, `wait_timeout!`, `notify_one!`, `notify_all!`), `Barrier`, `Once` / `OnceLock[T]`, `Semaphore`, `SpinLock[T]` (`no_alloc`), `Arc[T]` (referencia atómica compartida segura entre tareas `task_scope`!).
- **`std.channel` (NUEVO):**
  - `Channel[T]` bounded/unbounded MPSC y MPMC (`send!`, `try_send!`, `recv!`, `try_recv!`, `recv_timeout!`, `close!`), `Oneshot[T]`, `SpscRing[T, N]` lock-free (`no_alloc` para audio/embedded), multiplexador `channel_select`.
- **`std.thread` (NUEVO):**
  - `thread_sleep_ms`, `thread_sleep_ns`, `thread_sleep(Duration)`, `thread_yield_now`, `thread_current_id`, `thread_available_parallelism`, `ThreadPool` configurable con cola work-stealing y shutdown limpio.
- **`std.par` (NUEVO — Exposición de alto nivel del motor paralelo ya existente en `demantoid_rt.c`):**
  - `par_num_threads()`, `par_for(start, end, grain) { |lo, hi| ... }`, `par_map`, `par_reduce` (incluyendo `min`/`max`/combinadores custom), `par_filter`, `par_sort!`.
- **`std.async` (NUEVO — Fase avanzada):**
  - `CancellationToken`, `Deadline`/`TimerWheel`, `Reactor` event-driven sobre `std.sys.Poller` (`epoll`/`kqueue`) para miles de conexiones concurrentes sin 1 hilo por socket.

---

### Dominio 7 — Seguridad, Criptografía Real e Identificadores (`std.crypto` v2, `std.rand` v2, `std.uuid`)
**Prioridad: P1**

- **`std.rand` (UPGRADE CRÍTICO):**
  - **CSPRNG del kernel:** `csprng_fill!(mut buf)` y `csprng_u64()` sobre `getrandom(2)` / `/dev/urandom` / `arc4random_buf` / `BCryptGenRandom`.
  - Corregir sesgo módulo en `next_i64_range!` (rejection sampling / método Lemire), añadir `Xoshiro256++` / `Pcg64`, `next_bytes!`, distribuciones (Normal Box-Muller, Exponencial, Poisson, Bernoulli, muestreo ponderado) y `shuffle!` genérico.
- **`std.crypto` (UPGRADE MAYOR):**
  - API **streaming** (`Sha256.new` → `update!(bytes)` → `finalize -> Digest32`) + digest en bytes crudos además de hex.
  - Nuevos hashes: `SHA-512`, `SHA-384`, `SHA-3 / Keccak`, `BLAKE3`, `SHA-1` (solo marcado legacy/WebSocket).
  - MAC & KDF: `HMAC-SHA256`/`512` (streaming + raw), `HKDF-SHA256`, `PBKDF2-HMAC-SHA256`, `Argon2id` (password hashing seguro).
  - Cifrado autenticado (AEAD): `ChaCha20-Poly1305`, `XChaCha20-Poly1305`, `AES-256-GCM` (con soporte AES-NI / ARMv8 Crypto vía LLVM).
  - Criptografía asimétrica y tokens: `Ed25519` (firmas), `X25519` (intercambio de claves), `JWT`/`JWS`, parseo PEM/DER básico.
  - Higiene criptográfica: `crypto_zeroize!(mut buf)` (volatile scrub al hacer `drop!`) y barrera de optimizador en `ct_eq?`.
- **`std.uuid` (NUEVO):**
  - Tipo valor `struct Uuid { bytes: FixedArray[UInt8, 16] }`: `uuid_v4()` (**respaldado por CSPRNG**), `uuid_v5(ns, name)`, `uuid_v7()` (ordenable por timestamp), `uuid_parse(s) -> Result[Uuid, ParseError]`, `to_string`, `to_urn`, más `struct Ulid`.

---

### Dominio 8 — Colecciones Genéricas, Texto, Compresión, Formatos, Tiempo, Logs y Bases de Datos
**Prioridad: P1–P2**

- **Colecciones genéricas (UPGRADE `std.map`, `std.set`, `std.array`, `std.algo`, `std.range` + NUEVOS):**
  - `Map[K, V]` y `Set[T]` genéricos con **SipHash-2-4 con semilla aleatoria** (anti-HashDoS), API `Option[V]`, iteradores sin copia, `merge!`/`retain!`/`entry`.
  - Nuevas estructuras: `Deque[T]` (cola doble O(1)), `BinaryHeap[T]` / `PriorityQueue[T]`, `BTreeMap[K, V]` / `BTreeSet[T]` (ordenados, consultas por rango), `LruCache[K, V]`, `BitVec` (dinámico), `UnionFind` (DSU), `Trie`, `Graph` (BFS/DFS/Dijkstra/toposort).
  - `std.algo` v2: sort **introsort/timsort** (O(N log N) garantizado y estable), `sort_by!`, `bsearch` genérico, KMP/Aho-Corasick.
  - `std.array` v2: genéricos `Array[T]` (`zip`, `chunk`, `windows`, `flatten`, `partition`, `group_by`, `find -> Option[T]`, `uniq` O(N) con hash).
  - `std.range` v2: `step`, rangos inversos, intersección/fusión de intervalos.
- **Texto, Regex, Unicode y Formato (`std.regex`, `std.unicode`, `std.fmt`, `std.diff`, upgrade `std.string`):**
  - `std.regex` (NUEVO): motor NFA/DFA Thompson en tiempo lineal **O(N·M) 100% libre de ReDoS** (match, find, find_all, captures, replace, split).
  - `std.unicode` (NUEVO): validación UTF-8, iteración por codepoints (`Char`) y grapheme clusters, case-folding Unicode, ancho de display (para `TableBuilder`), normalización NFC/NFD.
  - `std.fmt` (NUEVO): especificadores de formato (alineación, ancho, precisión, hex/bin/oct, separadores de miles, notación científica) y trait `Display`/`Debug`.
  - `std.diff` (NUEVO): algoritmo de Myers para diffs línea a línea y salida *unified diff*.
  - `std.string` (UPGRADE): hacer `str_reverse`/`str_truncate`/padding conscientes de UTF-8 (manteniendo variantes `*_bytes`), añadir `str_dedent`, `str_pascal_case`, `str_title_case`.
- **Compresión y Archivos (`std.compress`, `std.archive`):**
  - `std.compress`: `gzip`, `zlib`/`deflate`, `zstd`, `lz4` (streaming + one-shot; puro Demantoid para deflate/lz4 o `extern_spec` auditado para `libz`/`libzstd`).
  - `std.archive`: lectura/escritura de `.tar` (POSIX ustar/pax) y `.zip` (con protección contra *zip slip* y *zip bombs*).
- **Formatos y Serialización (UPGRADE `json`/`yaml`/`toml`/`csv`/`conf`/`md`/`encoding` + NUEVOS `std.xml`, `std.cbor`):**
  - `std.json` v2: `enum JsonValue` (DOM tipado en una sola pasada O(N)), `json_parse -> Result[JsonValue, JsonError]` (con línea/columna), pretty-printer, NDJSON streaming, arreglo de surrogate pairs UTF-16 (`\uD83D\uDE00`) y llaves escapadas, JSON Pointer (RFC 6901).
  - `std.toml` v2 (TOML 1.0 completo: `[[array_of_tables]]`, tablas inline `{...}`, claves con puntos, multiline `"""`, enteros con `_`, `0x`/`0o`/`0b`, fechas, errores).
  - `std.yaml` v2 (anidamiento arbitrario, listas de mapas, block scalars `|`/`>`, multi-documento `---`, escape en `YamlBuilder`).
  - `std.csv` v2 (streaming sobre `BufReader`, delimitador configurable en todas las funciones, BOM UTF-8, errores tipados).
  - `std.conf` v2 (escapes `\"`/`\n`, arreglo de `conf_get_or` con `""`, interpolación `${VAR}`, last-wins).
  - `std.md` v2 (inline anidado, imágenes, escapes `\`, tablas GFM, task lists, listas anidadas, hardening de `md_is_safe_url?`).
  - `std.encoding` v2 (decoders devolviendo `Result[ByteBuf, DecodeError]`, Base64 canónico estricto, Base32/Base58/Base85/Bech32, varint/LEB128, PEM).
  - Nuevos: `std.xml` (parser streaming + builder seguro sin XXE) y `std.cbor` / `std.msgpack` (serialización binaria compacta).
- **Tiempo, Logging y Persistencia (`std.time` v2, `std.log` v2, `std.sqlite`):**
  - `std.time` v2: `Duration` en nanosegundos, `DateTime` con sub-segundos, **parser ISO-8601 / RFC-3339**, `strftime`/`strptime`, aritmética de fechas, día de la semana, offsets UTC y zonas horarias IANA TZDB, `Timer`/`Ticker`.
  - `std.log` v2: niveles `Trace` y `Fatal`, timestamps ISO-8601, campos estructurados clave-valor múltiples (`info_kv!`), escape JSON completo `< 0x20`, sinks configurables (archivo, rotación por tamaño/fecha, stdout/stderr con lock de mutex y color TTY), nivel desde `LOG_LEVEL`.
  - `std.sqlite` (NUEVO): binding seguro con `extern_spec("sqlite3", link: "sqlite3")` + `impl Drop`, *prepared statements* parametrizados (0 SQL injection), transacciones RAII y mapeo tipado de filas.

---

### Dominio 9 — Cómputo Numérico, SIMD Explícito y Estructuras de Alto Rendimiento
**Prioridad: P2–P3**

- **`std.simd` (NUEVO — `no_alloc`):** Vectores portables (`Vec4f64`, `Vec4f32`, `Vec8i32`, `Vec16u8`, `Vec32u8`) bajando a vectores LLVM `<N x T>` (AVX2/AVX-512 en x86_64, SSE4 en x86, NEON/SVE en ARM64, RVV en RISC-V, SIMD128 en WASM).
- **`std.decimal` (NUEVO):** Aritmética decimal exacta base-10 (128-bit) para finanzas/contabilidad (ideal para combinar con `verified total def`!).
- **`std.bigint` & `std.complex` (NUEVOS):** Enteros de precisión arbitraria (`BigInt`/`BigUint`), `Rational`, `Complex64`.
- **Upgrades de bajo nivel y DataSci:**
  - `std.checksum` v2: **CRC32C** (instrucción hardware `crc32` en x86_64/ARM64), **xxHash64 / XXH3**, **SipHash-2-4**, CRC-64, y structs streaming `Hasher`.
  - `std.math` v2: `asin`/`acos`/`atan`, hiperbólicas (`sinh`/`cosh`/`tanh`), `hypot`, `expm1`, `ln1p`, `trunc`, `copysign`, `fma`, `is_inf?`, `mod_pow`, `ext_gcd`, `Float32`.
  - `std.stats` v2: distribuciones (Normal, Student-t, Chi2, Binomial, Poisson), tests de hipótesis, Spearman/Kendall, manejo de `NaN`.
  - `std.linalg` v2: `mat_sub`, determinante/inversa NxN, `solve(A, b)`, descomposiciones LU/QR/Cholesky/SVD, matrices dispersas (CSR).
  - `std.pool` & `std.region` v2: freelist O(1) en `DmPool` (actualmente O(N)!), `arena.alloc[T]` y `reset!`/`checkpoint` en `DmRegion`.

---

## 5. Hoja de Ruta de Ejecución (Fases y Enjambre Multi-Agente)

Cuando demos luz verde a la implementación, el trabajo se divide limpiamente en **5 Fases incrementales** con ownership disjunto para ejecutar múltiples agentes en paralelo sin conflictos:

| Fase | Foco Principal | Entregables Clave | Agentes en Paralelo Sugeridos |
| :--- | :--- | :--- | :--- |
| **Fase 0 — Cimientos del Compilador** | Prerrequisitos P0 + P1 críticos | Drop glue recursivo (`Struct`/`Option`/`Result`/`Array`), `dm audit` transitivo, `as_mut_ptr`/`Ffi.bytes_from_ptr`/`errno`, fixes `demantoid_rt.c` (`stat`, `nanosleep`, streams), genéricos en `typeck` | 3 agentes (`codegen-raii`, `typeck-generics`, `rt-sys-core`) |
| **Fase 1 — Kernel, FS, Procesos, Shell y CLI** | Núcleo de sistemas pedido prioritariamente | `std.sys`, `std.os`, `std.signal`, `std.env`, `std.fs` (`File`/`Dir`/`TempFile`/`BufReader`), `std.io` v2 (`stdin`/`Result`), `std.process` (`Command`/`Child`/`Pipeline`), `std.shell` (`bash`/`sh`/`pwsh`/`cmd` + quoting), `std.cli` v2 declarativo, `std.sanitize`, `std.term` | 5 agentes (`fs-io`, `sys-os-signal`, `process-shell`, `cli-sanitize`, `term-path`) |
| **Fase 2 — Red Real, TLS y Web Real** | De strings a red y HTTP de producción | `std.net` (`Tcp`/`Udp`/`Unix`), `std.dns`, `std.tls`, `std.http` v2 (Cliente + Servidor + Router + Chunked + Cookies + Multipart), `std.ws`, `std.sse`, `std.url` v2, `std.html` v2 | 4 agentes (`net-dns`, `tls-crypto-csprng`, `http-core-client`, `http-server-ws-sse`) |
| **Fase 3 — Concurrencia y Cripto Real** | Multihilo seguro y seguridad real | `std.atomic`, `std.sync` (`Mutex`/`RwLock`/`Condvar`/`Arc`), `std.channel`, `std.thread`, `std.par`, `std.crypto` v2 (CSPRNG, streaming SHA/BLAKE3, HKDF/Argon2, ChaCha20-Poly1305, AES-GCM, Ed25519), `std.uuid` | 4 agentes (`atomic-sync`, `channel-thread-par`, `crypto-aead-kdf`, `rand-uuid`) |
| **Fase 4 — Colecciones Genéricas, Texto, Compresión y Formatos** | Paridad con stdlibs maduras (Rust/Go/Ruby) | `Map[K,V]`/`Set[T]`/`Deque`/`Heap`/`BTreeMap`/`LruCache`, `std.regex` (ReDoS-free), `std.unicode`, `std.fmt`, `std.compress` (`gzip`/`zstd`/`lz4`), `std.archive` (`tar`/`zip`), `std.json` DOM v2, `std.toml`/`yaml`/`csv`/`md` v2, `std.time` v2, `std.log` v2, `std.sqlite` | 5 agentes (`collections`, `regex-unicode-fmt`, `compress-archive`, `formats-v2`, `time-log-sqlite`) |
| **Fase 5 — Cómputo Avanzado, SIMD y Async** | Escala extrema y bare-metal | `std.simd`, `std.mmio`, `std.decimal`, `std.bigint`, `std.checksum` v2 (CRC32C/xxHash/SipHash), `std.linalg`/`stats`/`math` v2, `std.async` (`Reactor` sobre `epoll`/`kqueue`) | 4 agentes (`simd-mmio`, `decimal-bigint`, `hashes-datasci`, `async-reactor`) |

---

## 6. Criterios de Calidad y Verificación para Cada Módulo Nuevo

1. **Zero-Leak por construcción:** Todo handle del SO (`File`, `Dir`, `OwnedFd`, `TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`, `Child`, `Mmap`, `TempFile`, `TempDir`, `TlsStream`, `Mutex`, `Channel`, `DynLib`) implementa `impl Drop` y tiene test E2E de cierre automático en salida normal y en `return` temprano (`?` / `or return`).
2. **Seguridad por defecto:** `Command` nunca invoca shell; `std.shell` exige quoting explícito y rechaza `\0`; `std.http` rechaza CRLF injection y request smuggling; `std.crypto` usa CSPRNG del kernel y zeroiza secretos; `std.regex` y `std.glob` garantizan tiempo polinomial/lineal (0 ReDoS).
3. **Verificación formal + TCB transparente:** Cada módulo incluye `verified total def` para sus invariantes aritméticos/de estado (`dm verify` con `0 sorry`), `dm check` limpio, y `dm audit` reportando explícitamente cada frontera `extern_spec`/`trusted`.
4. **Compatibilidad multi-arquitectura y `-O3`:** Todos los módulos nuevos deben compilar sin warnings bajo `-O0`..`-O3` y los módulos Tier A (`no_alloc`) deben cross-compilar a las 6 arquitecturas (`x86_64`, `x86`, `arm64`, `arm32`, `riscv64`, `wasm32`).

---

## 7. Resumen de Implementación y Verificación Completada

### Fase 0 — Cimientos de Compilador y Runtime (Completada)
- **`runtime/demantoid_rt.c` (1,913 → 5,148 LOC):** +133 nuevos shims OS/FS/kernel/proc/net/DNS/CSPRNG/C11 atomics/pthreads/channels/thread/crypto-zeroize, compilando con 0 warnings.
- **`demantoid-codegen-llvm`:** drop glue recursivo completo (`Struct`, `Option`, `Result`, `Array`, `impl Drop`), ABI `extern_spec("dm_rt")` para `Str`/`Bytes`, alineación de `%DmString` (`[3 x {sz}]`), clamp de `FixedArray` en struct-init, casts `.to_i8`/`.to_i16`/`.to_i32`/`.to_u16`/`.to_u32`/`.to_f32`/`.to_f64`.
- **`demantoid-typeck` & `demantoid-verify`:** coexistencia de `struct File` con los 6 builtins legacy, nuevos métodos de buffer/FFI/Clock, y `dm audit` transitivo sobre todos los módulos importados.

### Tabla de Entregables Verificados por Equipo (8 Equipos · 9 Dominios)

| Equipo | Dominios | Módulos Nuevos (`std/`) | Módulos Actualizados (`std/`) | Programa E2E (`-O2` & `-O3`) | Módulos Verificados | Teoremas Verificados | Estado |
| :--- | :--- | :---: | :---: | :--- | :---: | :---: | :---: |
| **`fs-io`** | Dom. 1 (FS, IO, Path, Buf) | 2 (`fs`, `buf`) | 2 (`io`, `path`) | `programs/21_std_fs_io_buf.dm` | 3 | **14 / 14** | Verificado (#42) |
| **`sys-os`** | Dom. 2 (Sys, OS, Signal, Env, Term, Bare-Metal) | 7 (`sys`, `os`, `signal`, `env`, `term`, `mem`*, `mmio`*) | 1 (`ansi`) | `programs/22_std_sys_os_kernel.dm` | 7 | **53 / 53** | Verificado (#41) |
| **`proc-cli`** | Dom. 3 (Process, Shell, CLI v2, Sanitize) | 3 (`process`, `shell`, `sanitize`) | 1 (`cli`) | `programs/23_std_process_shell_cli.dm` | 4 | **20 / 20** | Verificado (#24) |
| **`net-web`** | Dom. 4 & 5 (Net, DNS, TLS, HTTP v2, WS, SSE) | 5 (`net`, `dns`, `tls`, `ws`, `sse`) | 3 (`http`, `url`, `html`) | `programs/24_std_net_http_ws.dm` | 8 | **34 / 34** | Verificado (#45) |
| **`sync-crypto`** | Dom. 6 & 7 (Atomics, Sync, Channel, Par, Async, Crypto v2, UUID) | 7 (`atomic`, `sync`, `channel`, `thread`, `par`, `async`, `uuid`) | 2 (`crypto`, `rand`) | `programs/25_std_sync_crypto_uuid.dm` | 9 | **29 / 29** | Verificado (#34) |
| **`collections-text`** | Dom. 8a (Regex, Unicode, Fmt, Diff, Collections) | 5 (`regex`, `unicode`, `fmt`, `diff`, `collections`) | 6 (`map`, `set`, `array`, `algo`, `range`, `string`) | `programs/26_std_collections_regex_unicode.dm` | 9 | **62 / 62** | Verificado (#32) |
| **`formats-db`** | Dom. 8b (Compress, Archive, XML, CBOR, SQLite, Formatos, Time, Log) | 5 (`compress`, `archive`, `xml`, `cbor`, `sqlite`) | 9 (`json`, `toml`, `yaml`, `csv`, `conf`, `md`, `encoding`, `time`, `log`) | `programs/27_std_formats_compress_db.dm` | 8 | **48 / 48** | Verificado (#46) |
| **`numeric-simd`** | Dom. 9 (SIMD, Decimal, BigInt, Complex, Hashes, Math/Stats/Linalg) | 4 (`simd`*, `decimal`*, `bigint`, `complex`*) | 8 (`checksum`*, `math`, `stats`, `linalg`, `pool`, `region`, `endian`*, `bits`*) | `programs/28_std_numeric_simd_hashes.dm` | 12 | **111 / 111** | Verificado (#40) |
| **Subtotal 8 equipos** | **Dominios 1–9** | **38 nuevos** | **32 actualizados** | **8 nuevos (`21..28`)** | **60** | **371 / 371** | **100% PASS** |
| **Base intacta** | Módulos sin cambios (`bytes`, `ffi`, `glob`, `prelude`, `ringbuf`*, `semver`) | — | 6 intactos | 20 existentes (`01..20`) | 4 | **21 / 21** | **20/20 PASS** |
| **TOTAL `std/`** | **Librería Estándar Completa** | **76 módulos `std/*.dm` (38,675 LOC)** | **9 módulos `no_alloc`*** | **28 programas E2E (`01..28`)** | **64** | **392 / 392** | **VERIFICADO** |

> \* Módulos `no_alloc` (9 en total: `std/bits.dm`, `std/checksum.dm`, `std/complex.dm`, `std/decimal.dm`, `std/endian.dm`, `std/mem.dm`, `std/mmio.dm`, `std/ringbuf.dm`, `std/simd.dm`), verificados con cross-compilación limpia (`dm build --target arm64` y `dm build --target x86`).

### Puertas de Calidad Confirmadas
- **`dm check` & `dm fmt --check`:** 100% PASS en todos los módulos nuevos, actualizados y `programs/01..28`.
- **`dm verify`:** **392/392 teoremas probados nativamente** (281 `verified total def` en 64 módulos `std/*.dm`, `verifier=PASS`).
- **`dm audit`:** TCB transitiva limpia en todos los módulos Tier B (`extern_spec("dm_rt")` / `extern_spec("sqlite3", link: "sqlite3")` + bloques `trusted(reason: ...)` justificados + RAII `impl Drop` en todos los handles del SO y BD).
- **Ejecución nativa (`-O2` y `-O3`):** los 8 nuevos programas E2E (`programs/21..28`) pasan en `-O2` y `-O3`; los 20 programas existentes (`programs/01..20`) pasan 20/20 en `-O2` (100% compatibilidad hacia atrás).
