# Program 22: Standard Library Domain 2 — Kernel, OS, Signals, Env, Term, ANSI, Mem & MMIO
#
# Verifies:
#   - `std.sys`: Verified page/prot math, `OwnedFd` RAII, `Pipe` + `poll`, `Mmap` + `mprotect` RAII
#   - `std.os`: pid/ppid/uid/gid/page_size/cpu_count/hostname/cwd/chdir/temp_dir/home_dir
#   - `std.signal`: signal constants, SIGPIPE ignore, SIGUSR1/SIGUSR2 flag trap + self-signal
#   - `std.env`: env_set!/env_get/env_get_or/env_has?/env_remove!/env_args/env_split_paths
#   - `std.term`: TTY checks, NO_COLOR support, terminal dimensions, cursor/screen escapes
#   - `std.ansi`: backwards-compatible styling + 256-color, TrueColor RGB, italic/underline/bright
#   - `std.mem` (`no_alloc`): verified alignment/slab math, `FixedPool64`, `BumpArena256`, secure scrub
#   - `std.mmio` (`no_alloc`): verified bitfield bounds, 32/64-bit bitfield ops, `MmioReg32`/`MmioReg64`

module StdSysOsKernelSuite

import std.sys
import std.os
import std.signal
import std.env
import std.term
import std.ansi
import std.mem
import std.mmio

def test_sys_verified_and_pipe
  # Verified page & protection bitflag math
  assert sys_page_align_down(4097_u64, 4096_u64) == 4096_u64
  assert sys_page_align_up(1_u64, 4096_u64) == 4096_u64
  assert sys_page_align_up(4096_u64, 4096_u64) == 4096_u64
  assert sys_page4k_align_up(5000_u64) == 8192_u64
  assert sys_page_count(0_u64, 4096_u64) == 0_u64
  assert sys_page_count(4097_u64, 4096_u64) == 2_u64
  assert sys_prot_valid?(3)
  assert !sys_prot_valid?(8)
  assert sys_prot_flags(true, true, false) == 3
  assert !sys_prot_is_wx?(3)
  assert sys_prot_is_wx?(6)
  assert sys_prot_is_wx?(7)
  assert sys_mmap_span_valid?(128_u64, 256_u64, 4096_u64)
  assert !sys_mmap_span_valid?(4000_u64, 256_u64, 4096_u64)

  # Strerror for ENOENT (2) must return a non-empty message
  err_msg = sys_strerror(2_i32)
  assert !err_msg.empty?

  # Pipe + poll + read/write + non-blocking + RAII Drop
  if true
    p_res = sys_pipe
    assert p_res.ok?
    p = p_res.unwrap
    assert p.read_open?
    assert p.write_open?
    assert p.read_fd >= 0_i32
    assert p.write_fd >= 0_i32

    w_ready = p.poll_writable(100_i32)
    assert w_ready.ok?
    assert w_ready.unwrap

    r_before = p.poll_readable(0_i32)
    assert r_before.ok?
    assert !r_before.unwrap

    w_cnt = p.write_str!("hello-demantoid-pipe")
    assert w_cnt.ok?
    assert w_cnt.unwrap == 20

    r_after = p.poll_readable(100_i32)
    assert r_after.ok?
    assert r_after.unwrap

    got = p.read_string!(64)
    assert got.ok?
    assert got.unwrap == "hello-demantoid-pipe"

    # Non-blocking toggle succeeds on pipe descriptors
    nb = p.set_nonblocking!(true)
    assert nb.ok?
    # Pipe drops automatically at scope exit via OwnedFd impl Drop
  end

  puts "  [OK] std.sys: verified page/prot math, strerror, Pipe + poll + nonblock + RAII OwnedFd"
end

def test_sys_mmap
  page = os_page_size
  assert page >= 4096

  # Scope-managed RAII Mmap
  if true
    m_res = Mmap.anon_rw(page)
    assert m_res.ok?
    m = m_res.unwrap
    assert m.valid?
    assert m.size == page
    assert m.readable?
    assert m.writable?

    w = m.write_str!("Demantoid Mmap Region!")
    assert w.ok?
    assert w.unwrap == 22

    s = m.read_cstr
    assert s.ok?
    assert s.unwrap == "Demantoid Mmap Region!"
    assert m.equals_bytes?("Demantoid Mmap Region!".bytes)

    # Switch mapping to read-only via mprotect!
    ro = m.mprotect!(SYS_PROT_READ)
    assert ro.ok?
    assert m.readable?
    assert !m.writable?

    # Read still succeeds after mprotect(PROT_READ), write is cleanly rejected
    s2 = m.read_cstr
    assert s2.ok?
    assert s2.unwrap == "Demantoid Mmap Region!"
    denied = m.fill!(0xAA_u8)
    assert denied.err?

    # Restore RW and fill
    rw = m.mprotect!(SYS_PROT_READ | SYS_PROT_WRITE)
    assert rw.ok?
    assert m.writable?
    filled = m.fill!(0x5A_u8)
    assert filled.ok?
    assert m.equals_bytes?("\x5A\x5A\x5A\x5A".bytes)
    # Automatically unmapped by `impl Drop` when leaving block
  end

  # Explicit unmap! is idempotent with Drop
  m2_res = sys_mmap_anon_rw(page)
  assert m2_res.ok?
  m2 = m2_res.unwrap
  u1 = m2.unmap!
  assert u1.ok?
  assert u1.unwrap
  assert !m2.valid?
  u2 = m2.unmap!
  assert u2.ok?
  assert !u2.unwrap

  puts "  [OK] std.sys: Mmap anon RW, write/read, mprotect RO/RW, explicit & RAII Drop munmap"
end

def test_os
  assert os_clamp_exit_code(-5) == 0
  assert os_clamp_exit_code(42) == 42
  assert os_clamp_exit_code(999) == 255
  assert os_clamp_workers(0, 8) == 1
  assert os_clamp_workers(4, 8) == 4
  assert os_clamp_workers(64, 8) == 8

  pid = os_pid
  ppid = os_ppid
  uid = os_uid
  gid = os_gid
  page = os_page_size
  cpus = os_cpu_count
  host = os_hostname
  orig_cwd = os_cwd
  tmp = os_temp_dir
  home = os_home_dir

  assert pid > 0
  assert ppid > 0
  assert uid >= 0
  assert gid >= 0
  assert page >= 4096
  assert cpus >= 1
  assert !host.empty?
  assert !orig_cwd.empty?
  assert !tmp.empty?

  # chdir to temp_dir and back to orig_cwd
  c1 = os_chdir(tmp.as_str)
  assert c1.ok?
  new_cwd = os_cwd
  assert !new_cwd.empty?
  c2 = os_chdir(orig_cwd.as_str)
  assert c2.ok?
  assert os_cwd == orig_cwd

  # chdir to nonexistent path fails with Err
  bad = os_chdir("/demantoid_nonexistent_dir_xyz_99999")
  assert bad.err?

  puts "  [OK] std.os: pid=#{pid}, ppid=#{ppid}, cpus=#{cpus}, page=#{page}, host=#{host}, home_len=#{home.size}"
end

def test_signal
  assert sig_valid_num?(SIG_USR1)
  assert !sig_valid_num?(0)
  assert sig_catchable?(SIG_INT)
  assert sig_catchable?(SIG_TERM)
  assert sig_catchable?(SIG_USR1)
  assert !sig_catchable?(SIG_KILL)
  assert sig_name(SIG_USR1) == "SIGUSR1"
  assert sig_name(SIG_TERM) == "SIGTERM"

  # SIGKILL cannot be trapped
  kill_trap = sig_install_flag(SIG_KILL)
  assert kill_trap.err?

  # Ignore SIGPIPE safely
  ign = sig_ignore_pipe!
  assert ign.ok?

  # Install async-signal-safe flag handler for SIGUSR1 and self-signal
  inst1 = sig_install_flag(SIG_USR1)
  assert inst1.ok?
  sig_clear_flag!(SIG_USR1)
  assert !sig_check_flag?(SIG_USR1)

  raised = sig_raise(SIG_USR1)
  assert raised.ok?
  assert sig_check_flag?(SIG_USR1)
  sig_clear_flag!(SIG_USR1)
  assert !sig_check_flag?(SIG_USR1)

  # Test sig_send(os_pid, SIG_USR2) + sig_take_flag!
  inst2 = sig_install_flag(SIG_USR2)
  assert inst2.ok?
  sig_clear_flag!(SIG_USR2)
  sent = sig_send(os_pid, SIG_USR2)
  assert sent.ok?
  assert sig_take_flag!(SIG_USR2)
  assert !sig_check_flag?(SIG_USR2)

  puts "  [OK] std.signal: SIGPIPE ignore, SIGUSR1/SIGUSR2 flag trap + self-signal verified"
end

def test_env
  key = "DEMANTOID_TEST_SYS_OS_VAR"
  _rm0 = env_remove!(key)
  assert !env_has?(key)
  assert env_get(key).none?
  assert env_get_or(key, "fallback_val") == "fallback_val"

  s1 = env_set!(key, "emerald_42")
  assert s1.ok?
  assert env_has?(key)
  got = env_get(key)
  assert got.some?
  assert got.unwrap == "emerald_42"
  assert env_get_or(key, "fallback_val") == "emerald_42"

  rm1 = env_remove!(key)
  assert rm1.ok?
  assert !env_has?(key)
  assert env_get(key).none?

  # Process args and PATH splitting
  args = env_args
  assert args.size >= 1_u64
  assert env_arg0.some?

  parts = env_split_paths("/usr/local/bin::/usr/bin:/bin:")
  assert parts.size == 3_u64
  assert parts[0] == "/usr/local/bin"
  assert parts[1] == "/usr/bin"
  assert parts[2] == "/bin"

  puts "  [OK] std.env: env_set!/get/get_or/remove!, env_args (#{args.size}), env_split_paths"
end

def test_term
  assert term_clamp_coord(0) == 1
  assert term_clamp_coord(42) == 42
  assert term_clamp_coord(50000) == 9999
  assert term_effective_dim(0, 80) == 80
  assert term_effective_dim(120, 80) == 120

  # TTY probes run without crashing (may be true or false depending on runner)
  _t_in = term_isatty_stdin?
  _t_out = term_isatty_stdout?
  _t_err = term_isatty_stderr?

  cols = term_cols
  rows = term_rows
  assert cols > 0
  assert rows > 0

  # Verify NO_COLOR detection
  had_nc = env_has?("NO_COLOR")
  prev_nc = env_get_or("NO_COLOR", "")
  _set_nc = env_set!("NO_COLOR", "1")
  assert term_no_color?
  if had_nc
    _rest = env_set!("NO_COLOR", prev_nc.as_str)
  else
    _clr = env_remove!("NO_COLOR")
  end

  # Cursor & screen escape helpers
  assert term_cursor_to(5, 12) == "\x1b[5;12H"
  assert term_cursor_up(3) == "\x1b[3A"
  assert term_cursor_down(2) == "\x1b[2B"
  assert term_cursor_right(4) == "\x1b[4C"
  assert term_cursor_left(1) == "\x1b[1D"
  assert term_clear_screen == "\x1b[2J"
  assert term_clear_line == "\x1b[2K"
  assert term_cursor_home == "\x1b[H"
  assert term_cursor_hide == "\x1b[?25l"
  assert term_cursor_show == "\x1b[?25h"
  assert term_alt_screen_enter == "\x1b[?1049h"
  assert term_alt_screen_leave == "\x1b[?1049l"

  puts "  [OK] std.term: TTY probes, NO_COLOR, cols=#{cols}, rows=#{rows}, CSI cursor/screen helpers"
end

def test_ansi
  # Backwards-compatible APIs
  assert progress_percent(50, 200) == 25
  assert ansi_strip(ansi_bold("hello").as_str) == "hello"
  assert ansi_strip(ansi_red("err").as_str) == "err"
  bar = progress_bar(5, 10, 10)
  assert bar == "[#####-----] 50%"

  # New 256-color, TrueColor RGB, italic, underline & bright variants
  assert ansi_clamp_u8(-10) == 0
  assert ansi_clamp_u8(200) == 200
  assert ansi_clamp_u8(300) == 255

  fg256 = ansi_fg256(196, "alert")
  bg256 = ansi_bg256(21, "ocean")
  rgb = ansi_rgb(16, 185, 129, "emerald")
  bg_rgb = ansi_bg_rgb(30, 41, 59, "slate")
  ul = ansi_underline("link")
  it = ansi_italic("emphasis")
  br = ansi_bright_green("pass")

  assert fg256.contains?("38;5;196m")
  assert bg256.contains?("48;5;21m")
  assert rgb.contains?("38;2;16;185;129m")
  assert bg_rgb.contains?("48;2;30;41;59m")
  assert ul.contains?("[4m")
  assert it.contains?("[3m")
  assert br.contains?("[92m")

  assert ansi_strip(fg256.as_str) == "alert"
  assert ansi_strip(bg256.as_str) == "ocean"
  assert ansi_strip(rgb.as_str) == "emerald"
  assert ansi_strip(bg_rgb.as_str) == "slate"
  assert ansi_strip(ul.as_str) == "link"
  assert ansi_strip(it.as_str) == "emphasis"
  assert ansi_strip(br.as_str) == "pass"

  # TableBuilder remains ANSI-aware for TrueColor cells
  tb = TableBuilder.new
  hdr = Array[String].new
  hdr.push!("Key".to_string)
  hdr.push!("Val".to_string)
  tb.header!(hdr)
  row = Array[String].new
  row.push!(rgb)
  row.push!(fg256)
  tb.row!(row)
  rendered = tb.render
  assert rendered.contains?("emerald")
  assert rendered.contains?("alert")

  puts "  [OK] std.ansi: 256-color, TrueColor RGB, italic/underline/bright + backwards compat"
end

def test_mem_no_alloc
  # Verified alignment & slab math
  assert mem_align_down(100_u64, 16_u64) == 96_u64
  assert mem_align_up(100_u64, 16_u64) == 112_u64
  assert mem_is_aligned?(112_u64, 16_u64)
  assert !mem_is_aligned?(100_u64, 16_u64)
  assert mem_pad_for_align(100_u64, 16_u64) == 12_u64
  assert mem_pad_for_align(96_u64, 16_u64) == 0_u64
  assert mem_slab_slots(4096_u64, 64_u64) == 64_u64
  assert mem_slab_slot_offset(5_u64, 64_u64) == 320_u64
  assert mem_slab_remaining(64_u64, 10_u64) == 54_u64
  assert mem_bump_can_alloc?(200_u64, 56_u64, 256_u64)
  assert !mem_bump_can_alloc?(200_u64, 57_u64, 256_u64)

  # FixedPool64 O(1) bitmap allocation/free/reuse/clear_secure
  pool = FixedPool64.new
  assert pool.empty?
  assert pool.free_count == 64_u64

  s0 = pool.alloc!(1000)
  s1 = pool.alloc!(2000)
  s2 = pool.alloc!(3000)
  assert s0.some? && s0.unwrap == 0_u64
  assert s1.some? && s1.unwrap == 1_u64
  assert s2.some? && s2.unwrap == 2_u64
  assert pool.used_count == 3_u64
  assert pool.get(1_u64).unwrap == 2000
  assert pool.set!(1_u64, 2500)
  assert pool.get(1_u64).unwrap == 2500

  # Free slot 1 and verify next alloc reuses slot 1
  assert pool.free!(1_u64)
  assert pool.get(1_u64).none?
  s_reuse = pool.alloc!(9999)
  assert s_reuse.some? && s_reuse.unwrap == 1_u64
  assert pool.get(1_u64).unwrap == 9999

  # Fill all remaining slots and verify exhaustion returns None
  k = 0
  while k < 61
    assert pool.alloc!(k).some?
    k += 1
  end
  assert pool.full?
  assert pool.alloc!(123).none?
  assert pool.clear_secure! == 0
  assert pool.empty?

  # Secure zeroize & constant-time comparison
  secret: FixedArray[UInt8, 64] = FixedArray.filled(0xA5_u8)
  copy: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  mem_copy_64!(mut copy, secret, 64_u64)
  assert mem_ct_eq_64?(secret, copy)
  assert mem_zero_secure_64!(mut secret) == 0_u8
  assert !mem_ct_eq_64?(secret, copy)
  assert mem_zero_secure_64!(mut copy) == 0_u8
  assert mem_ct_eq_64?(secret, copy)

  # BumpArena256
  arena = BumpArena256.new
  a1 = arena.alloc_aligned!(5_u64, 1_u64)
  a2 = arena.alloc_aligned!(16_u64, 8_u64)
  assert a1.some? && a1.unwrap == 0_u64
  assert a2.some? && a2.unwrap == 8_u64
  assert arena.used == 24_u64
  assert arena.write_byte!(8_u64, 0x7F_u8)
  assert arena.read_byte(8_u64).unwrap == 0x7F_u8
  assert arena.reset_secure! == 0_u8
  assert arena.used == 0_u64
  assert arena.read_byte(8_u64).unwrap == 0_u8

  puts "  [OK] std.mem (no_alloc): alignment/slab math, FixedPool64, BumpArena256, secure zeroize"
end

def test_mmio_no_alloc
  # Verified bitfield & register address invariants
  assert mmio_field_valid_u32?(4_u64, 8_u64)
  assert !mmio_field_valid_u32?(28_u64, 8_u64)
  assert mmio_field_valid_u64?(56_u64, 8_u64)
  assert !mmio_field_valid_u64?(60_u64, 8_u64)
  assert mmio_aligned_u32?(0x40001004_u64)
  assert !mmio_aligned_u32?(0x40001002_u64)
  assert mmio_aligned_u64?(0x40001008_u64)
  assert mmio_reg_offset_valid?(0x40000000_u64, 0x10_u64, 0x100_u64, 4_u64)
  assert mmio_reg_addr(0x40000000_u64, 0x10_u64) == 0x40000010_u64

  # 32-bit bitfield mask/extract/insert/clear
  assert mmio_mask32(4_u32, 4_u32) == 0x000000F0_u32
  assert mmio_mask32(0_u32, 32_u32) == 0xFFFFFFFF_u32
  r32 = mmio_insert32(0x12345678_u32, 8_u32, 8_u32, 0xAB_u32)
  assert r32 == 0x1234AB78_u32
  assert mmio_extract32(r32, 8_u32, 8_u32) == 0xAB_u32
  r32 = mmio_set_bits32(r32, 0x00000001_u32)
  assert mmio_test_bit32?(r32, 0_u32)
  r32 = mmio_clear_bits32(r32, 0x00000001_u32)
  assert !mmio_test_bit32?(r32, 0_u32)

  # 64-bit bitfield mask/extract/insert/clear
  assert mmio_mask64(48_u64, 8_u64) == 0x00FF000000000000_u64
  r64 = mmio_insert64(0x0102030405060708_u64, 48_u64, 8_u64, 0xEE_u64)
  assert r64 == 0x01EE030405060708_u64
  assert mmio_extract64(r64, 48_u64, 8_u64) == 0xEE_u64

  # Typed MmioReg32 wrapper (with read-only high byte mask 0x00FFFFFF)
  ctrl = MmioReg32.with_mask(0x40020000_u64, 0xA5000000_u32, 0x00FFFFFF_u32)
  assert ctrl.aligned?
  assert ctrl.address == 0x40020000_u64
  ctrl.write_field!(4_u32, 8_u32, 0x3C_u32)
  assert ctrl.read_field(4_u32, 8_u32) == 0x3C_u32
  # Attempt to overwrite read-only top byte is ignored by write_mask
  ctrl.write!(0xFF0003C0_u32)
  assert ctrl.read == 0xA50003C0_u32
  ctrl.set_bits!(0x00000001_u32)
  assert ctrl.test_bit?(0_u32)
  ctrl.clear_bits!(0x00000001_u32)
  assert !ctrl.test_bit?(0_u32)

  # Typed MmioReg64 wrapper
  dma = MmioReg64.at(0x40020010_u64, 0_u64)
  assert dma.aligned?
  dma.write_field!(32_u64, 16_u64, 0xBEEF_u64)
  assert dma.read_field(32_u64, 16_u64) == 0xBEEF_u64
  assert dma.read == 0x0000BEEF00000000_u64

  puts "  [OK] std.mmio (no_alloc): verified bitfield bounds, 32/64-bit masks & MmioReg32/MmioReg64"
end

def main -> Int64
  puts "=== Program 22: Domain 2 (sys, os, signal, env, term, ansi, mem, mmio) ==="
  test_sys_verified_and_pipe
  test_sys_mmap
  test_os
  test_signal
  test_env
  test_term
  test_ansi
  test_mem_no_alloc
  test_mmio_no_alloc
  puts "ALL DOMAIN 2 SYS/OS/KERNEL TESTS PASSED!"
  0
end
