# Program 22: OS, Low-Level POSIX Syscalls, Terminal/ANSI UTF-8, & Bare-Metal `no_alloc` Mem/MMIO
#
# Showcases:
#   - `std.os`: consolidated env (`os.env`/`os.set_env!`/`os.remove_env!`), `os.args`/`os.split_paths`,
#               `os.pid`/`os.ppid`/`os.uid`/`os.gid`/`os.page_size`/`os.cpu_count`/`os.hostname`/
#               `os.cwd`/`os.chdir!`/`os.temp_dir`/`os.home_dir`
#   - `std.os.sys`: verified page/prot math, `OwnedFd` (RAII + `Reader`/`Writer`), `Pipe` + `poll`,
#                   `Mmap` + `mprotect!` RAII, and async-signal-safe POSIX signals (`SIGUSR1`/`SIGUSR2`/`SIGPIPE`)
#   - `std.os.term`: TTY checks, `NO_COLOR`, terminal dims, CSI cursor escapes, 256/TrueColor ANSI styling,
#                    progress bar, and Unicode-width-aware `TableBuilder`
#   - `std.core.mem` (`no_alloc`): verified alignment/size math, `FixedPool64`, `BumpArena256`,
#                                  `RingBuf64`, `PoolStats`, secure zeroize & constant-time compare
#   - `std.core.mmio` (`no_alloc`): verified register alignment/offset math, 32/64-bit bitfield ops,
#                                   `MmioReg32` & `MmioReg64`

module StdSysOsKernelSuite

import std.os
import std.os.sys
import std.os.term
import std.core.mem
import std.core.mmio

def test_sys_verified_and_pipe
  # Verified page & protection bitflag math
  assert sys.page_align_down(4097_u64, 4096_u64) == 4096_u64
  assert sys.page_align_up(1_u64, 4096_u64) == 4096_u64
  assert sys.page_align_up(4096_u64, 4096_u64) == 4096_u64
  assert sys.page4k_align_up(5000_u64) == 8192_u64
  assert sys.page_count(0_u64, 4096_u64) == 0_u64
  assert sys.page_count(4097_u64, 4096_u64) == 2_u64
  assert sys.prot_valid?(3_i32)
  assert !sys.prot_valid?(8_i32)
  assert sys.prot_flags(true, true, false) == 3
  assert !sys.prot_is_wx?(3_i32)
  assert sys.prot_is_wx?(6_i32)
  assert sys.prot_is_wx?(7_i32)
  assert sys.mmap_span_valid?(128_u64, 256_u64, 4096_u64)
  assert !sys.mmap_span_valid?(4000_u64, 256_u64, 4096_u64)

  # Strerror for ENOENT (2) returns non-empty message
  err_msg = sys.strerror(2_i32)
  assert !err_msg.empty?

  # Pipe + poll + read/write + non-blocking + RAII OwnedFd Drop
  if true
    p = sys.pipe or return
    assert p.read_open? && p.write_open?
    assert p.read_fd >= 0_i32 && p.write_fd >= 0_i32

    assert p.poll_writable(100_i32).unwrap_or(false)
    assert !p.poll_readable(0_i32).unwrap_or(true)

    assert p.write_str!("hello-demantoid-pipe").unwrap_or(-1) == 20
    assert p.poll_readable(100_i32).unwrap_or(false)
    assert p.read_string!(64).unwrap_or("") == "hello-demantoid-pipe"

    assert p.set_nonblocking!(true).ok?
    # OwnedFd impl Drop closes both pipe ends deterministically on scope exit
  end

  puts "  [OK] std.os.sys: verified page/prot math, strerror, Pipe + poll + RAII OwnedFd"
end

def test_sys_mmap_and_signals
  page = os.page_size
  assert page >= 4096

  # Scope-managed RAII Mmap
  if true
    m = Mmap.anon_rw(page) or return
    assert m.valid? && m.size == page
    assert m.readable? && m.writable?

    assert m.write_str!("Demantoid Mmap Region!").unwrap_or(-1) == 22
    assert m.read_cstr.unwrap_or("") == "Demantoid Mmap Region!"
    assert m.equals_bytes?("Demantoid Mmap Region!".as_bytes)

    # Switch mapping to read-only via mprotect!
    assert m.mprotect!(PROT_READ).ok?
    assert m.readable? && !m.writable?

    assert m.read_cstr.unwrap_or("") == "Demantoid Mmap Region!"
    assert m.fill!(0xAA_u8).err?

    # Restore RW and fill
    assert m.mprotect!(PROT_READ | PROT_WRITE).ok?
    assert m.writable?
    assert m.fill!(0x5A_u8).ok?
    assert m.equals_bytes?("\x5A\x5A\x5A\x5A".as_bytes)
  end

  # Explicit unmap! is idempotent with Drop
  m2 = sys.mmap_anon_rw(page) or return
  assert m2.unmap!.ok?
  assert !m2.valid?
  assert m2.unmap!.ok?

  # POSIX signals consolidated into std.os.sys
  assert sys.valid_signal?(SIGUSR1)
  assert !sys.valid_signal?(0_i32)
  assert sys.catchable_signal?(SIGINT)
  assert sys.catchable_signal?(SIGTERM)
  assert sys.catchable_signal?(SIGUSR1)
  assert !sys.catchable_signal?(SIGKILL)
  assert sys.signal_name(SIGUSR1) == "SIGUSR1"
  assert sys.signal_name(SIGTERM) == "SIGTERM"

  assert sys.install_flag!(SIGKILL).err?
  assert sys.ignore_pipe!.ok?

  assert sys.install_flag!(SIGUSR1).ok?
  sys.clear_flag!(SIGUSR1)
  assert !sys.check_flag?(SIGUSR1)

  assert sys.raise_signal!(SIGUSR1).ok?
  assert sys.check_flag?(SIGUSR1)
  sys.clear_flag!(SIGUSR1)
  assert !sys.check_flag?(SIGUSR1)

  assert sys.install_flag!(SIGUSR2).ok?
  sys.clear_flag!(SIGUSR2)
  assert sys.send_signal!(os.pid, SIGUSR2).ok?
  assert sys.take_flag!(SIGUSR2)
  assert !sys.check_flag?(SIGUSR2)

  puts "  [OK] std.os.sys: Mmap RW/RO mprotect + RAII Drop & SIGPIPE/SIGUSR1/SIGUSR2 traps"
end

def test_os_and_env
  assert os.clamp_exit_code(-5) == 0
  assert os.clamp_exit_code(42) == 42
  assert os.clamp_exit_code(999) == 255
  assert os.clamp_workers(0, 8) == 1
  assert os.clamp_workers(4, 8) == 4
  assert os.clamp_workers(64, 8) == 8

  pid = os.pid
  ppid = os.ppid
  uid = os.uid
  gid = os.gid
  page = os.page_size
  cpus = os.cpu_count
  host = os.hostname
  orig_cwd = os.cwd or return
  tmp = os.temp_dir
  home = os.home_dir

  assert pid > 0 && ppid > 0 && uid >= 0 && gid >= 0
  assert page >= 4096 && cpus >= 1
  assert !host.empty? && !orig_cwd.empty? && !tmp.empty?

  # chdir! to temp_dir and back
  assert os.chdir!(tmp).ok?
  assert !os.cwd.unwrap_or("").empty?
  assert os.chdir!(orig_cwd).ok?
  assert os.cwd.unwrap_or("") == orig_cwd
  assert os.chdir!("/demantoid_nonexistent_dir_xyz_99999").err?

  # Consolidated env & args API
  key = "DEMANTOID_TEST_P22_VAR"
  _ = os.remove_env!(key)
  assert !os.env_has?(key)
  assert os.env(key).none?
  assert os.env_or(key, "fallback_val") == "fallback_val"

  assert os.set_env!(key, "emerald_42").ok?
  assert os.env_has?(key)
  assert os.env(key).unwrap_or("") == "emerald_42"
  assert os.env_or(key, "fallback_val") == "emerald_42"
  assert os.remove_env!(key).ok?
  assert !os.env_has?(key)

  argv = os.args
  assert argv.size >= 1_u64
  assert os.arg0.some?

  parts = os.split_paths("/usr/local/bin::/usr/bin:/bin:")
  assert parts.size == 3_u64
  assert parts[0] == "/usr/local/bin" && parts[1] == "/usr/bin" && parts[2] == "/bin"

  puts "  [OK] std.os: pid=#{pid}, cpus=#{cpus}, host=#{host}, home_some=#{home.some?}, env/args/cwd"
end

def test_term_and_utf8_table
  assert term.clamp_coord(0) == 1
  assert term.clamp_coord(42) == 42
  assert term.clamp_coord(50000) == 9999
  assert term.effective_dim(0, 80) == 80
  assert term.effective_dim(120, 80) == 120
  assert term.clamp_u8(-10) == 0 && term.clamp_u8(300) == 255
  assert term.progress_percent(50, 200) == 25

  _t_in = term.isatty_stdin?
  _t_out = term.isatty_stdout?
  _t_err = term.isatty_stderr?
  c, r = term.size
  assert c > 0 && r > 0

  # Verify NO_COLOR detection
  had_nc = os.env_has?("NO_COLOR")
  prev_nc = os.env_or("NO_COLOR", "")
  _ = os.set_env!("NO_COLOR", "1")
  assert term.no_color?
  if had_nc
    _ = os.set_env!("NO_COLOR", prev_nc)
  else
    _ = os.remove_env!("NO_COLOR")
  end

  # Cursor & screen CSI escapes
  assert term.cursor_to(5, 12) == "\x1b[5;12H"
  assert term.cursor_up(3) == "\x1b[3A"
  assert term.cursor_down(2) == "\x1b[2B"
  assert term.cursor_right(4) == "\x1b[4C"
  assert term.cursor_left(1) == "\x1b[1D"
  assert term.clear_screen == "\x1b[2J"
  assert term.clear_line == "\x1b[2K"
  assert term.cursor_home == "\x1b[H"
  assert term.cursor_hide == "\x1b[?25l"
  assert term.cursor_show == "\x1b[?25h"
  assert term.alt_screen_enter == "\x1b[?1049h"
  assert term.alt_screen_leave == "\x1b[?1049l"

  # ANSI styling, TrueColor RGB & progress bar
  assert term.strip(term.bold("hello")) == "hello"
  assert term.progress_bar(5, 10, 10) == "[#####-----] 50%"

  fg256 = term.fg256(196, "alert")
  bg256 = term.bg256(21, "ocean")
  rgb_s = term.rgb(16, 185, 129, "emerald")
  bg_rgb = term.bg_rgb(30, 41, 59, "slate")
  ul = term.underline("link")
  it = term.italic("emphasis")
  br = term.bright_green("pass")

  assert fg256.contains?("38;5;196m") && term.strip(fg256) == "alert"
  assert bg256.contains?("48;5;21m") && term.strip(bg256) == "ocean"
  assert rgb_s.contains?("38;2;16;185;129m") && term.strip(rgb_s) == "emerald"
  assert bg_rgb.contains?("48;2;30;41;59m") && term.strip(bg_rgb) == "slate"
  assert ul.contains?("[4m") && it.contains?("[3m") && br.contains?("[92m")

  # UTF-8 display-width awareness (CJK chars = 2 cols each, ANSI escapes = 0 cols)
  assert term.visible_width(rgb_s) == 7
  assert term.visible_width(term.bold("日本語")) == 6

  # TableBuilder with UTF-8 CJK + TrueColor cells
  tb = TableBuilder.new
  hdr = Array[String].new
  hdr.push!("Key")
  hdr.push!("Label")
  tb.header!(hdr)

  row1 = Array[String].new
  row1.push!(rgb_s)
  row1.push!(term.cyan("日本語"))
  tb.row!(row1)

  row2 = Array[String].new
  row2.push!(fg256)
  row2.push!("ASCII")
  tb.row!(row2)

  rendered = tb.render
  assert rendered.contains?("emerald")
  assert rendered.contains?("日本語")
  assert rendered.contains?("alert")

  puts "  [OK] std.os.term: TTY/NO_COLOR (#{c}x#{r}), CSI, TrueColor & UTF-8 TableBuilder"
end

def test_mem_no_alloc
  # Verified alignment, size & ring math
  assert mem.align_down(100_u64, 16_u64) == 96_u64
  assert mem.align_up(100_u64, 16_u64) == 112_u64
  assert mem.align16_up(100_u64) == 112_u64
  assert mem.align_page_up(4097_u64) == 8192_u64
  assert mem.aligned?(112_u64, 16_u64) && !mem.aligned?(100_u64, 16_u64)
  assert mem.pad_bytes(100_u64, 16_u64) == 12_u64
  assert mem.pad_bytes(96_u64, 16_u64) == 0_u64
  assert mem.kb(4_u64) == 4096_u64 && mem.mb(2_u64) == 2097152_u64 && mem.gb(2_u64) == 2147483648_u64
  assert mem.slab_slots(4096_u64, 64_u64) == 64_u64
  assert mem.bump_can_alloc?(200_u64, 56_u64, 256_u64)
  assert !mem.bump_can_alloc?(200_u64, 57_u64, 256_u64)
  assert mem.pool_next_gen(1_u64) == 2_u64
  assert mem.ring_next_idx(63_u64, 64_u64) == 0_u64

  # PoolStats
  ps = PoolStats.from_counts(25_u64, 100_u64, 40_u64, 15_u64)
  assert ps.utilization_pct == 25 && ps.free_pct == 75

  # FixedPool64 O(1) bitmap allocation/free/reuse/clear_secure
  pool = FixedPool64.new
  assert pool.empty? && pool.free_count == 64_u64
  s0 = pool.alloc!(1000)
  s1 = pool.alloc!(2000)
  s2 = pool.alloc!(3000)
  assert s0.unwrap_or(999_u64) == 0_u64 && s1.unwrap_or(999_u64) == 1_u64 && s2.unwrap_or(999_u64) == 2_u64
  assert pool.used_count == 3_u64
  assert pool.set!(1_u64, 2500) && pool.get(1_u64).unwrap_or(-1) == 2500
  assert pool.free!(1_u64) && pool.get(1_u64).none?
  assert pool.alloc!(9999).unwrap_or(999_u64) == 1_u64
  assert pool.get(1_u64).unwrap_or(-1) == 9999

  k = 0
  while k < 61
    assert pool.alloc!(k).some?
    k += 1
  end
  assert pool.full? && pool.alloc!(123).none?
  assert pool.clear_secure! == 0 && pool.empty?

  # Secure zeroize & constant-time comparison
  secret: FixedArray[UInt8, 64] = FixedArray.filled(0xA5_u8)
  copy: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  mem.copy_64!(mut copy, secret, 64_u64)
  assert mem.ct_eq_64?(secret, copy)
  assert mem.zero_secure_64!(mut secret) == 0_u8
  assert !mem.ct_eq_64?(secret, copy)
  assert mem.zero_secure_64!(mut copy) == 0_u8
  assert mem.ct_eq_64?(secret, copy)

  # BumpArena256 & RingBuf64
  arena = BumpArena256.new
  assert arena.alloc_aligned!(5_u64, 1_u64).unwrap_or(999_u64) == 0_u64
  assert arena.alloc_aligned!(16_u64, 8_u64).unwrap_or(999_u64) == 8_u64
  assert arena.used == 24_u64
  assert arena.write_byte!(8_u64, 0x7F_u8)
  assert arena.read_byte(8_u64).unwrap_or(0_u8) == 0x7F_u8
  assert arena.reset_secure! == 0_u8 && arena.used == 0_u64

  rb = RingBuf64.new
  assert rb.push!(11_u8) && rb.push!(22_u8) && rb.size == 2_u64
  assert rb.peek_or_zero == 11_u8
  assert rb.pop_or_zero! == 11_u8 && rb.pop_or_zero! == 22_u8 && rb.empty?

  puts "  [OK] std.core.mem (no_alloc): alignment/slab math, FixedPool64, BumpArena256, RingBuf64, zeroize"
end

def test_mmio_no_alloc
  assert mmio.align_reg32_up(0x40001001_u64) == 0x40001004_u64
  assert mmio.align_reg64_up(0x40001001_u64) == 0x40001008_u64
  assert mmio.reg32_offset(0x40000000_u64, 4_u64) == 0x40000010_u64
  assert mmio.reg64_offset(0x40000000_u64, 2_u64) == 0x40000010_u64
  assert mmio.field_high_bit(4_u64, 8_u64) == 11_u64
  assert mmio.field_valid_u32?(4_u64, 8_u64) && !mmio.field_valid_u32?(28_u64, 8_u64)
  assert mmio.field_valid_u64?(56_u64, 8_u64) && !mmio.field_valid_u64?(60_u64, 8_u64)
  assert mmio.aligned_u32?(0x40001004_u64) && !mmio.aligned_u32?(0x40001002_u64)
  assert mmio.aligned_u64?(0x40001008_u64)
  assert mmio.reg_offset_valid?(0x40000000_u64, 0x10_u64, 0x100_u64, 4_u64)

  # 32-bit & 64-bit bitfield ops
  assert mmio.mask32(4_u32, 4_u32) == 0x000000F0_u32
  assert mmio.mask32(0_u32, 32_u32) == 0xFFFFFFFF_u32
  r32 = mmio.insert32(0x12345678_u32, 8_u32, 8_u32, 0xAB_u32)
  assert r32 == 0x1234AB78_u32
  assert mmio.extract32(r32, 8_u32, 8_u32) == 0xAB_u32
  r32 = mmio.set_bits32(r32, 1_u32)
  assert mmio.test_bit32?(r32, 0_u32)
  r32 = mmio.clear_bits32(r32, 1_u32)
  assert !mmio.test_bit32?(r32, 0_u32)

  assert mmio.mask64(48_u64, 8_u64) == 0x00FF000000000000_u64
  r64 = mmio.insert64(0x0102030405060708_u64, 48_u64, 8_u64, 0xEE_u64)
  assert r64 == 0x01EE030405060708_u64
  assert mmio.extract64(r64, 48_u64, 8_u64) == 0xEE_u64

  # Typed MmioReg32 & MmioReg64
  ctrl = MmioReg32.with_mask(0x40020000_u64, 0xA5000000_u32, 0x00FFFFFF_u32)
  assert ctrl.aligned? && ctrl.address == 0x40020000_u64
  ctrl.write_field!(4_u32, 8_u32, 0x3C_u32)
  assert ctrl.read_field(4_u32, 8_u32) == 0x3C_u32
  ctrl.write!(0xFF0003C0_u32)
  assert ctrl.read == 0xA50003C0_u32
  ctrl.set_bits!(1_u32)
  assert ctrl.test_bit?(0_u32)
  ctrl.clear_bits!(1_u32)
  assert !ctrl.test_bit?(0_u32)

  dma = MmioReg64.at(0x40020010_u64, 0_u64)
  assert dma.aligned?
  dma.write_field!(32_u64, 16_u64, 0xBEEF_u64)
  assert dma.read_field(32_u64, 16_u64) == 0xBEEF_u64
  assert dma.read == 0x0000BEEF00000000_u64

  puts "  [OK] std.core.mmio (no_alloc): verified offsets, 32/64-bit fields & MmioReg32/MmioReg64"
end

def main -> Int64
  puts "=== Program 22: std.os, std.os.sys, std.os.term, std.core.mem & std.core.mmio ==="
  test_sys_verified_and_pipe
  test_sys_mmap_and_signals
  test_os_and_env
  test_term_and_utf8_table
  test_mem_no_alloc
  test_mmio_no_alloc
  puts "ALL PROGRAM 22 (OS / SYS / TERM / MEM / MMIO) TESTS PASSED!"
  0
end
