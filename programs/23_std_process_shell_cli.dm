# Program 23: Subprocess Execution, Shell Quoting/Splitting, Declarative CLI & Time/TZif TimeZones
#
# Showcases:
#   - `std.os.process`: Direct `execvp` `Command` (zero shell), cwd/env/stdin, timeouts,
#                       spawned RAII `Child` pipes (`write_stdin!`/`read_stdout_all!`/`wait!`/`Drop`),
#                       `process.which`, `process.quote_arg`, `process.join_command`, `process.split_shell`
#   - `std.os.cli`: Declarative `CliSpec` + `CliArgs` (non-greedy flags, count flags, multi opts,
#                   env & default fallbacks, subcommands, edit-distance suggestions, `--help`/`--version`)
#                   and ad-hoc `cli.parse`
#   - `std.os.time`: `Duration` (ns precision + `humanize`), monotonic `Instant`, `DateTime`
#                    (UTC + local offset, `parse_iso8601`, `parse`/`format`, RFC 2822),
#                    and pure-Demantoid RFC 8536 TZif binary `TimeZone` parser

module StdProcessShellCliTest

import std.os.process
import std.os.cli
import std.os.time

def make_nul_str(prefix: StrView, suffix: StrView) -> String
  mut buf = String.with_capacity(prefix.size + suffix.size + 1)
  buf << prefix
  buf.push_byte!(0_u8)
  buf << suffix
  buf
end

def test_process_and_shell
  puts "  -- Part 1: std.os.process (Command, RAII Child, quote_arg & split_shell) --"

  assert process.clamp_timeout_ms(-10) == 0
  assert process.clamp_timeout_ms(500) == 500

  # 1. Direct /bin/echo via process.run
  echo_args = Array[String].new
  echo_args.push!("demantoid")
  echo_args.push!("zero-shell")
  o1 = process.run("/bin/echo", echo_args) or return
  assert o1.success? && o1.exit_code == 0_i32
  assert o1.stdout == "demantoid zero-shell\n"

  # 2. Direct execvp injection resistance: shell metacharacters are pure data
  inj_payload = "; echo PWNED; $(id) | `uname`"
  cmd_inj = Command.new("/bin/echo")
  cmd_inj.arg!(inj_payload)
  o_inj = cmd_inj.output! or return
  assert o_inj.ok? && o_inj.stdout == "#{inj_payload}\n"

  # 3. Working directory, custom env var, and stdin_str!
  cmd_env = Command.new("sh")
  cmd_env.cwd!("/tmp")
  cmd_env.env!("DM_PROC_TEST_TOKEN", "emerald_77")
  cmd_env.arg!("-c")
  cmd_env.arg!("printf '%s|%s|' \"$DM_PROC_TEST_TOKEN\" \"$(pwd -P)\"; cat")
  cmd_env.stdin_str!("from_stdin")
  o_env = cmd_env.output! or return
  assert o_env.ok?
  assert o_env.stdout.starts_with?("emerald_77|")
  assert o_env.stdout.ends_with?("|from_stdin")

  # 4. Non-zero exit code via status!
  cmd_fail = Command.new("sh")
  cmd_fail.arg!("-c")
  cmd_fail.arg!("exit 7")
  assert cmd_fail.status!.unwrap_or(-1_i32) == 7_i32

  # 5. Timeout enforcement
  cmd_slow = Command.new("sleep")
  cmd_slow.arg!("5")
  cmd_slow.timeout_ms!(120)
  r_to = cmd_slow.output!
  assert r_to.err?

  # 6. Missing executable & NUL rejection
  cmd_missing = Command.new("/nonexistent_demantoid_binary_xyz_999")
  assert cmd_missing.output!.err?
  cmd_nul = Command.new("/bin/echo")
  cmd_nul.arg!(make_nul_str("bad", "arg"))
  assert cmd_nul.output!.err?

  # 7. Spawned Child interactive stdin/stdout pipes + wait!
  cmd_cat = Command.new("cat")
  child = cmd_cat.spawn! or return
  assert child.pid > 0
  assert child.write_stdin!("piped_line_1\npiped_line_2\n").unwrap_or(-1) == 26
  child.close_stdin!
  assert child.read_stdout_all!.unwrap_or("") == "piped_line_1\npiped_line_2\n"
  assert child.wait!.unwrap_or(-1_i32) == 0_i32

  # 8. Deterministic RAII Child.drop! on an abandoned background process
  if true
    cmd_bg = Command.new("sleep")
    cmd_bg.arg!("10")
    bg = cmd_bg.spawn! or return
    assert bg.pid > 0
    bg_wait = bg.try_wait! or return
    assert bg_wait.none?
    # Leaving block kills & reaps cleanly via Child.drop!
  end

  # 9. Shell quoting, joining, shlex splitting & PATH lookup
  assert process.safe_arg?("plain_arg-1.0/foo")
  assert !process.safe_arg?("hello world")
  assert process.quote_arg("") == "''"
  assert process.quote_arg("hello world") == "'hello world'"
  assert process.quote_arg("it's") == "'it'\\''s'"
  assert process.quote_arg("$(rm -rf /)") == "'$(rm -rf /)'"

  j_argv = Array[String].new
  j_argv.push!("echo")
  j_argv.push!("hello world")
  j_argv.push!("it's")
  assert process.join_command(j_argv) == "echo 'hello world' 'it'\\''s'"

  toks = process.split_shell("cmd --flag 'hello world' \"a\\\"b\\\\c\" '' foo\\ bar # trailing comment") or return
  assert toks.size == 6_u64
  assert toks[0] == "cmd"
  assert toks[1] == "--flag"
  assert toks[2] == "hello world"
  assert toks[3] == "a\"b\\c"
  assert toks[4] == ""
  assert toks[5] == "foo bar"

  assert process.split_shell("echo 'unterminated").err?
  assert process.split_shell("echo \"unterminated").err?
  assert process.split_shell("echo trailing\\").err?

  assert process.which("sh").some?
  assert process.which("nonexistent_demantoid_cmd_999").none?

  puts "  [OK] std.os.process: Command, Child RAII, timeouts, quote_arg, split_shell & which"
end

def test_cli
  puts "  -- Part 2: std.os.cli (Declarative CliSpec + CliArgs & Ad-Hoc cli.parse) --"

  # 1. Ad-hoc parser
  ad_argv = Array[String].new
  ad_argv.push!("--mode=fast")
  ad_argv.push!("-vq")
  ad_argv.push!("target.dm")
  ad = cli.parse(ad_argv) or return
  assert ad.get_opt("mode").unwrap_or("") == "fast"
  assert ad.has_flag?("v") && ad.has_flag?("q")
  assert ad.pos(0).unwrap_or("") == "target.dm"

  # 2. Declarative CliSpec
  spec = CliSpec.new("dmtool", "1.0.0", "Demantoid build & inspection CLI")
  spec.flag!("verbose", "v", "Enable verbose logging")
  spec.count_flag!("debug", "d", "Increase debug level (-d, -dd, -ddd)")
  spec.opt!("output", "o", "a.out", "", "Output artifact path")
  spec.opt!("jobs", "j", "4", "", "Parallel worker count")
  spec.opt!("path-env", "p", "fallback", "PATH", "Path inherited from PATH env")
  spec.multi_opt!("include", "I", "Add include search directory")
  spec.pos!("input", true, "Input source file")
  spec.pos!("extra", false, "Optional extra target")
  spec.subcommand!("build", "Compile project targets")
  spec.subcommand!("check", "Type-check without codegen")

  # 3. Non-greedy flags, count flags, multi opts, env fallback, subcommand
  argv1 = Array[String].new
  argv1.push!("build")
  argv1.push!("--verbose")
  argv1.push!("main.dm")
  argv1.push!("-ddd")
  argv1.push!("-o=dist/app")
  argv1.push!("-j")
  argv1.push!("8")
  argv1.push!("-I")
  argv1.push!("/usr/include")
  argv1.push!("--include=/opt/inc")
  argv1.push!("--include")
  argv1.push!("./inc")
  m1 = spec.parse(argv1) or return
  assert m1.subcommand.unwrap_or("") == "build"
  assert m1.has_flag?("verbose")
  assert m1.flag_count("debug") == 3
  assert m1.pos_count == 1
  assert m1.pos(0).unwrap_or("") == "main.dm"
  assert m1.pos_by_name("input").unwrap_or("") == "main.dm"
  assert m1.get_opt("output").unwrap_or("") == "dist/app"
  assert m1.get_opt_i64("jobs").unwrap_or(-1) == 8
  path_val = m1.get_opt("path-env") or return
  assert !path_val.empty? && path_val != "fallback"
  incs = m1.get_all("include")
  assert incs.size == 3_u64
  assert incs[0] == "/usr/include" && incs[1] == "/opt/inc" && incs[2] == "./inc"

  # 4. Defaults & `--` positional separator
  argv2 = Array[String].new
  argv2.push!("--")
  argv2.push!("-literal-name.dm")
  m2 = spec.parse(argv2) or return
  assert !m2.has_flag?("verbose")
  assert m2.flag_count("debug") == 0
  assert m2.get_opt("output").unwrap_or("") == "a.out"
  assert m2.get_opt_i64("jobs").unwrap_or(-1) == 4
  assert m2.pos(0).unwrap_or("") == "-literal-name.dm"

  # 5. --help & --version bypass required positionals
  argv_help = Array[String].new
  argv_help.push!("--help")
  mh = spec.parse(argv_help) or return
  assert mh.help_requested?
  help_s = spec.help_text
  assert help_s.contains?("dmtool 1.0.0")
  assert help_s.contains?("USAGE:")
  assert help_s.contains?("COMMANDS:")
  assert help_s.contains?("OPTIONS:")
  assert help_s.contains?("--verbose")
  assert help_s.contains?("[default: a.out]")
  assert help_s.contains?("[env: PATH]")

  argv_ver = Array[String].new
  argv_ver.push!("-V")
  mv = spec.parse(argv_ver) or return
  assert mv.version_requested?
  assert mv.version_text == "dmtool 1.0.0"

  # 6. Edit-distance suggestion on typo & missing required positional
  argv_typo = Array[String].new
  argv_typo.push!("--verbse")
  argv_typo.push!("main.dm")
  if Err(e_typo) = spec.parse(argv_typo)
    assert e_typo.message.contains?("did you mean '--verbose'?")
  else
    assert false
  end

  argv_missing = Array[String].new
  argv_missing.push!("--verbose")
  if Err(e_miss) = spec.parse(argv_missing)
    assert e_miss.message.contains?("missing required argument '<input>'")
  else
    assert false
  end

  # 7. Invalid integer parsing
  argv_bad_int = Array[String].new
  argv_bad_int.push!("--jobs=abc")
  argv_bad_int.push!("main.dm")
  m_bad = spec.parse(argv_bad_int) or return
  assert m_bad.get_opt_i64("jobs").err?

  puts "  [OK] std.os.cli: CliSpec + CliArgs (flags, counts, multi, env, subcommands, suggestions)"
end

def test_time_and_tzif
  puts "  -- Part 3: std.os.time (Duration, Instant, DateTime & TZif TimeZone) --"

  # Verified calendar & unit kernels
  assert time.is_leap_year?(2024) && !time.is_leap_year?(2025) && !time.is_leap_year?(1900) && time.is_leap_year?(2000)
  assert time.days_in_month(2024, 2) == 29 && time.days_in_month(2025, 2) == 28
  assert time.secs_to_ns(5) == 5000000000
  assert time.clamp_tz_offset(99999) == 86400

  # Duration & Instant
  d1 = Duration.from_ms(1500)
  d2 = Duration.from_secs(2)
  assert d1.as_ms == 1500 && d1.humanize == "1s 500ms"
  assert d2.sub(d1).equals?(Duration.from_ms(500))
  assert d1.compare(d2) == -1

  t0 = Instant.now
  time.sleep_ms(10)
  assert t0.elapsed.as_ms >= 5

  # DateTime ISO-8601, strftime format/parse, RFC 2822, UTC/offset conversions
  dt = DateTime.parse_iso8601("2026-04-01T12:30:45Z") or return
  assert dt.year == 2026 && dt.month == 4 && dt.day == 1 && dt.hour == 12 && dt.min == 30 && dt.sec == 45
  assert dt.to_iso8601 == "2026-04-01T12:30:45Z"
  assert dt.weekday_name == "Wednesday"
  assert dt.day_of_year == 91

  dt_tz = DateTime.parse_iso8601("2026-04-01T14:30:45+02:00") or return
  assert dt_tz.equals?(dt)
  assert dt_tz.to_utc.to_iso8601 == "2026-04-01T12:30:45Z"
  assert DateTime.parse_iso8601("2025-02-29T00:00:00Z").err?

  fmt_s = dt.format("%Y/%m/%d %H:%M:%S %Z")
  assert fmt_s == "2026/04/01 12:30:45 UTC"
  parsed_fmt = DateTime.parse(fmt_s, "%Y/%m/%d %H:%M:%S %Z") or return
  assert parsed_fmt.equals?(dt)
  assert dt.to_rfc2822 == "Wed, 01 Apr 2026 12:30:45 +0000"

  epoch = DateTime.from_unix(0)
  assert epoch.weekday == 4 && epoch.weekday_name == "Thursday"
  assert epoch.add_secs(86400).to_iso8601 == "1970-01-02T00:00:00Z"

  # now_utc & now_local sanity
  now_u = DateTime.now_utc
  now_l = DateTime.now_local
  assert now_u.year >= 2025 && now_l.year >= 2025

  # Pure RFC 8536 TZif TimeZone parser!
  tz_utc = TimeZone.utc
  assert tz_utc.offset_at(dt.to_unix) == 0_i32 && tz_utc.abbrev_at(dt.to_unix) == "UTC"

  # Load real system TZif file if /usr/share/zoneinfo/America/New_York exists
  if Ok(ny) = TimeZone.load("America/New_York")
    # Jan 15, 2026 12:00:00 UTC -> EST (-05:00 = -18000s, non-DST)
    winter_dt = DateTime.parse_iso8601("2026-01-15T12:00:00Z") or return
    winter = winter_dt.to_unix
    assert ny.offset_at(winter) == -18000_i32
    assert !ny.is_dst_at?(winter)
    assert ny.abbrev_at(winter) == "EST"
    ny_w = ny.to_local(winter)
    assert ny_w.hour == 7 && ny_w.tz_name == "EST"

    # Jul 15, 2026 12:00:00 UTC -> EDT (-04:00 = -14400s, DST)
    summer_dt = DateTime.parse_iso8601("2026-07-15T12:00:00Z") or return
    summer = summer_dt.to_unix
    assert ny.offset_at(summer) == -14400_i32
    assert ny.is_dst_at?(summer)
    assert ny.abbrev_at(summer) == "EDT"
    ny_s = ny.to_local(summer)
    assert ny_s.hour == 8 && ny_s.tz_name == "EDT"
  end
  # Reject path traversal in IANA timezone name
  assert TimeZone.load("../../etc/passwd").err?

  puts "  [OK] std.os.time: Duration, Instant, DateTime format/parse & TZif TimeZone"
end

def main -> Int64
  puts "=== Program 23: std.os.process, std.os.cli & std.os.time ==="
  test_process_and_shell
  test_cli
  test_time_and_tzif
  puts "ALL PROGRAM 23 (PROCESS / SHELL / CLI / TIME) TESTS PASSED!"
  0
end
