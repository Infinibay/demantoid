# Program 23: std.sanitize, std.process, std.shell & Declarative std.cli Test Suite
#
# Tests:
#   1. std.sanitize: Lean-4 verified byte kernels, NUL/CRLF/control guards,
#      filename & path-traversal defense, HTTP header/log/URL/SQL/HTML sanitizers
#   2. std.process: direct execvp (zero shell), cwd/env/stdin, timeouts,
#      spawned Child pipes (`write_stdin!`/`read_stdout_all!`/`try_wait!`/`wait!`),
#      and deterministic RAII `impl Drop` reaping of abandoned children
#   3. std.shell: POSIX/PowerShell/cmd quoting, shlex splitting, `shell_which`,
#      and parameterized `bash_run`/`sh_run` immune to shell injection
#   4. std.cli: declarative `CliApp` (non-greedy flags, count flags, single/multi
#      options, env & default fallbacks, subcommands, edit-distance suggestions,
#      `--help`/`--version`, plus 100% backwards-compatible `cli_parse`)

module StdProcessShellCliTest

import std.sanitize
import std.process
import std.shell
import std.cli

def make_nul_str(prefix: Str, suffix: Str) -> String
  buf = StringBuf.with_capacity(prefix.size + suffix.size + 1)
  buf << prefix
  buf.push_byte!(0_u8)
  buf << suffix
  buf.freeze
end

def make_esc_log -> String
  buf = StringBuf.with_capacity(64)
  buf.push_byte!(27_u8)
  buf << "[31mALERT"
  buf.push_byte!(27_u8)
  buf << "[0m\r\nforged_line"
  buf.freeze
end

def test_sanitize
  puts "  -- Part 1: std.sanitize (Tier A + Lean 4 Verified) --"

  # Verified kernels
  assert sanitize_is_nul?(0_u8)
  assert !sanitize_is_nul?(65_u8)
  assert sanitize_is_crlf?(10_u8)
  assert sanitize_is_crlf?(13_u8)
  assert !sanitize_is_crlf?(32_u8)
  assert sanitize_is_ctrl?(27_u8)
  assert sanitize_is_ctrl?(127_u8)
  assert !sanitize_is_ctrl?(65_u8)
  assert sanitize_ascii_lower(65_u8) == 97_u8
  assert sanitize_ascii_lower(90_u8) == 122_u8
  assert sanitize_ascii_lower(48_u8) == 48_u8

  # NUL & CRLF detection
  nul_s = make_nul_str("hello", "world")
  assert sanitize_has_nul?(nul_s)
  assert !sanitize_has_nul?("clean_string")
  assert sanitize_no_nul(nul_s).err?
  assert sanitize_no_nul("clean").unwrap == "clean"

  assert sanitize_has_crlf?("line1\r\nline2")
  assert sanitize_has_crlf?("line1\n")
  assert !sanitize_has_crlf?("single line")

  # Control stripping
  ctrl_buf = StringBuf.with_capacity(16)
  ctrl_buf << "ab"
  ctrl_buf.push_byte!(1_u8)
  ctrl_buf.push_byte!(27_u8)
  ctrl_buf << "cd"
  ctrl_buf.push_byte!(127_u8)
  assert sanitize_no_ctrl(ctrl_buf.freeze) == "abcd"

  # Identifiers & SQL identifiers
  assert sanitize_ident("valid_name_42").unwrap == "valid_name_42"
  assert sanitize_ident("_priv").ok?
  assert sanitize_ident("9bad").err?
  assert sanitize_ident("bad-dash").err?
  assert sanitize_ident("").err?

  assert sanitize_sql_ident("users_table").unwrap == "users_table"
  assert sanitize_sql_ident("users; DROP TABLE x").err?
  assert sanitize_sql_quote_ident("orders_2026").unwrap == "\"orders_2026\""

  # Filename sanitization & Windows reserved device names
  assert sanitize_filename("../../../etc/passwd").unwrap == "etcpasswd"
  assert sanitize_filename("..\\bad:name*?.txt").unwrap == "badname.txt"
  assert sanitize_filename("  report_v1.pdf  ").unwrap == "report_v1.pdf"
  assert sanitize_filename("...").err?
  assert sanitize_filename("///").err?
  assert sanitize_filename("CON").err?
  assert sanitize_filename("nul.txt").err?
  assert sanitize_filename("COM1.log").err?
  assert sanitize_filename("lpt9").err?

  # Strict path-traversal guard
  assert sanitize_path_within?("/srv/www", "assets/app.js")
  assert sanitize_path_within?("/srv/www", "a/b/../c.txt")
  assert sanitize_path_within?("/srv/www", ".")
  assert !sanitize_path_within?("/srv/www", "../etc/passwd")
  assert !sanitize_path_within?("/srv/www", "a/../../etc/passwd")
  assert !sanitize_path_within?("/srv/www", "/etc/passwd")
  assert !sanitize_path_within?("/srv/www", "a\\..\\secret")
  assert !sanitize_path_within?("/srv/www", "C:windows")
  assert !sanitize_path_within?("/srv/www", nul_s)

  # HTTP header CRLF / NUL injection guard
  assert sanitize_header_value("application/json; charset=utf-8").ok?
  assert sanitize_header_value("foo\tbar").ok?
  assert sanitize_header_value("ok\r\nSet-Cookie: evil=1").err?
  assert sanitize_header_value("ok\nX-Injected: 1").err?
  assert sanitize_header_value(nul_s).err?

  # Log line sanitizer (strips ANSI CSI & neutralizes CR/LF)
  cleaned_log = sanitize_log_line(make_esc_log)
  assert cleaned_log == "ALERT  forged_line"
  assert !sanitize_has_crlf?(cleaned_log)

  # URL safe scheme guard (strips control bytes before checking)
  assert sanitize_url_safe_scheme?("https://example.com/path")
  assert sanitize_url_safe_scheme?("HTTP://example.com")
  assert sanitize_url_safe_scheme?("mailto:user@example.com")
  assert !sanitize_url_safe_scheme?("javascript:alert(1)")
  assert !sanitize_url_safe_scheme?("\tjava\nscript:alert(1)")
  assert !sanitize_url_safe_scheme?("data:text/html,<script>x</script>")
  assert !sanitize_url_safe_scheme?("ftp://example.com")

  # HTML text escaping
  esc = sanitize_html_text("<script>alert(\"x\") & 'y'</script>")
  assert esc == "&lt;script&gt;alert(&quot;x&quot;) &amp; &#39;y&#39;&lt;/script&gt;"

  puts "  [OK] std.sanitize: all 12 sanitizers & Lean 4 byte kernels passed"
end

def test_process
  puts "  -- Part 2: std.process (Zero-Shell execvp, Pipes, Timeouts & RAII Child) --"

  # 1. Real /bin/echo via proc_run
  echo_args = Array[String].new
  echo_args.push!("demantoid")
  echo_args.push!("zero-shell")
  r1 = proc_run("/bin/echo", echo_args)
  assert r1.ok?
  o1 = r1.unwrap
  assert o1.ok
  assert o1.exit_code == 0
  assert o1.stdout == "demantoid zero-shell\n"

  # 2. Direct execvp injection resistance: shell metacharacters are pure data
  inj_payload = "; echo PWNED; $(id) | `uname`"
  cmd_inj = Command.new("/bin/echo")
  cmd_inj.arg!(inj_payload)
  o_inj = cmd_inj.output!.unwrap
  assert o_inj.ok
  assert o_inj.stdout == "#{inj_payload}\n"

  # 3. Working directory, custom env var, and stdin_str!
  cmd_env = Command.new("sh")
  cmd_env.cwd!("/tmp")
  cmd_env.env!("DM_PROC_TEST_TOKEN", "emerald_77")
  cmd_env.arg!("-c")
  cmd_env.arg!("printf '%s|%s|' \"$DM_PROC_TEST_TOKEN\" \"$(pwd -P)\"; cat")
  cmd_env.stdin_str!("from_stdin")
  o_env = cmd_env.output!.unwrap
  assert o_env.ok
  assert o_env.stdout.starts_with?("emerald_77|")
  assert o_env.stdout.ends_with?("|from_stdin")

  # 4. Non-zero exit code via status!
  cmd_fail = Command.new("sh")
  cmd_fail.arg!("-c")
  cmd_fail.arg!("exit 7")
  st = cmd_fail.status!.unwrap
  assert st == 7

  # 5. Timeout enforcement
  cmd_slow = Command.new("sleep")
  cmd_slow.arg!("5")
  cmd_slow.timeout_ms!(120)
  r_to = cmd_slow.output!
  assert r_to.err?
  assert r_to.unwrap_err.contains?("timed out")

  # 6. Missing executable & NUL rejection
  cmd_missing = Command.new("/nonexistent_demantoid_binary_xyz_999")
  assert cmd_missing.output!.err?

  cmd_nul = Command.new("/bin/echo")
  cmd_nul.arg!(make_nul_str("bad", "arg"))
  assert cmd_nul.output!.err?

  # 7. Spawned Child interactive stdin/stdout pipes + wait!
  cmd_cat = Command.new("cat")
  child = cmd_cat.spawn!.unwrap
  assert child.pid > 0
  nw = child.write_stdin!("piped_line_1\npiped_line_2\n").unwrap
  assert nw == 26
  child.close_stdin!
  out_s = child.read_stdout_all!.unwrap
  assert out_s == "piped_line_1\npiped_line_2\n"
  ec = child.wait!.unwrap
  assert ec == 0

  # 8. Deterministic RAII Child.drop! on an abandoned background process
  if true
    cmd_bg = Command.new("sleep")
    cmd_bg.arg!("10")
    bg = cmd_bg.spawn!.unwrap
    assert bg.pid > 0
    tw = bg.try_wait!.unwrap
    assert tw.none?
    # Leaving block without calling wait!/kill! -> Child.drop! kills & reaps cleanly
  end

  puts "  [OK] std.process: /bin/echo, injection immunity, env/cwd/stdin, timeout, pipes & RAII Drop passed"
end

def test_shell
  puts "  -- Part 3: std.shell (Quoting, Shlex Splitting, shell_which & Parameterized Runners) --"

  # 1. POSIX quoting
  assert shell_quote_posix("").unwrap == "''"
  assert shell_quote_posix("hello world").unwrap == "'hello world'"
  assert shell_quote_posix("it's").unwrap == "'it'\\''s'"
  assert shell_quote_posix("$(rm -rf /)").unwrap == "'$(rm -rf /)'"
  assert shell_quote_posix(make_nul_str("a", "b")).err?

  # 2. PowerShell quoting
  assert shell_quote_powershell("it's $env:PATH").unwrap == "'it''s $env:PATH'"
  assert shell_quote_powershell(make_nul_str("a", "b")).err?

  # 3. cmd.exe quoting
  assert shell_quote_cmd("").unwrap == "\"\""
  assert shell_quote_cmd("a&b|c%PATH%").unwrap == "a^&b^|c^%PATH^%"
  assert shell_quote_cmd("bad\nline").err?
  assert shell_quote_cmd("bad\rline").err?

  # 4. POSIX shlex splitting
  toks = shell_split_posix("cmd --flag 'hello world' \"a\\\"b\\\\c\" '' foo\\ bar # trailing comment").unwrap
  assert toks.size.to_int == 6
  assert toks[0] == "cmd"
  assert toks[1] == "--flag"
  assert toks[2] == "hello world"
  assert toks[3] == "a\"b\\c"
  assert toks[4] == ""
  assert toks[5] == "foo bar"

  assert shell_split_posix("echo 'unterminated").err?
  assert shell_split_posix("echo \"unterminated").err?
  assert shell_split_posix("echo trailing\\").err?

  # 5. shell_which
  sh_path = shell_which("sh")
  assert sh_path.some?
  assert shell_which("bash").some?
  assert shell_which("nonexistent_demantoid_cmd_999").none?

  # 6. Safe parameterized bash_run (immune to command injection!)
  b_args = Array[String].new
  b_args.push!("$(echo INJECTED); rm -rf /")
  b_args.push!("it's safe & clean")
  b_out = bash_run("printf '%s||%s' \"$1\" \"$2\"", b_args).unwrap
  assert b_out.ok
  assert b_out.stdout == "$(echo INJECTED); rm -rf /||it's safe & clean"

  # 7. Safe parameterized sh_run
  s_args = Array[String].new
  s_args.push!("alpha")
  s_args.push!("beta")
  s_out = sh_run("printf '%s:%s' \"$1\" \"$2\"", s_args).unwrap
  assert s_out.ok
  assert s_out.stdout == "alpha:beta"

  # 8. shell_run with ShellKind::Bash
  k_out = shell_run(ShellKind::Bash, "printf '%s' \"$1\"", s_args).unwrap
  assert k_out.ok
  assert k_out.stdout == "alpha"

  puts "  [OK] std.shell: POSIX/PowerShell/cmd quoting, shlex split, shell_which & bash_run passed"
end

def test_cli
  puts "  -- Part 4: std.cli (Declarative CliApp + Backwards-Compatible cli_parse) --"

  # 1. Backwards-compatibility check for legacy cli_parse
  legacy_argv = Array[String].new
  legacy_argv.push!("--mode=fast")
  legacy_argv.push!("-vh")
  legacy_argv.push!("target.dm")
  legacy = cli_parse(legacy_argv)
  assert legacy.get_opt("mode") == "fast"
  assert legacy.has_flag?("v")
  assert legacy.has_flag?("h")
  assert legacy.positional(0) == "target.dm"

  # 2. Declarative CliApp setup
  app = CliApp.new("dmtool", "1.0.0", "Demantoid build & inspection CLI")
  app.flag!("verbose", "v", "Enable verbose logging")
  app.count_flag!("debug", "d", "Increase debug level (-d, -dd, -ddd)")
  app.opt!("output", "o", "a.out", "", "Output artifact path")
  app.opt!("jobs", "j", "4", "", "Parallel worker count")
  app.opt!("path-env", "p", "fallback", "PATH", "Path inherited from PATH env")
  app.multi_opt!("include", "I", "Add include search directory")
  app.pos!("input", true, "Input source file")
  app.pos!("extra", false, "Optional extra target")
  app.subcommand!("build", "Compile project targets")
  app.subcommand!("check", "Type-check without codegen")

  # 3. Non-greedy flag test! `--verbose input.dm` MUST NOT swallow `input.dm`!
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
  m1 = app.parse(argv1).unwrap
  assert m1.subcommand.unwrap == "build"
  assert m1.flag?("verbose")
  assert m1.flag_count("debug") == 3
  assert m1.pos_count == 1
  assert m1.pos(0).unwrap == "main.dm"
  assert m1.pos_by_name("input").unwrap == "main.dm"
  assert m1.get_str("output").unwrap == "dist/app"
  assert m1.get_i64("jobs").unwrap == 8
  # Env fallback picked up real PATH (not "fallback")
  path_val = m1.get_str("path-env").unwrap
  assert !path_val.empty? && path_val != "fallback"
  incs = m1.get_all("include")
  assert incs.size.to_int == 3
  assert incs[0] == "/usr/include"
  assert incs[1] == "/opt/inc"
  assert incs[2] == "./inc"

  # 4. Defaults & `--` positional separator
  argv2 = Array[String].new
  argv2.push!("--")
  argv2.push!("-literal-name.dm")
  m2 = app.parse(argv2).unwrap
  assert !m2.flag?("verbose")
  assert m2.flag_count("debug") == 0
  assert m2.get_str("output").unwrap == "a.out"
  assert m2.get_i64("jobs").unwrap == 4
  assert m2.pos(0).unwrap == "-literal-name.dm"

  # 5. `--help` and `--version` bypass required positional validation
  argv_help = Array[String].new
  argv_help.push!("--help")
  mh = app.parse(argv_help).unwrap
  assert mh.help_requested?
  help_s = app.render_help
  assert help_s.contains?("dmtool 1.0.0")
  assert help_s.contains?("USAGE:")
  assert help_s.contains?("COMMANDS:")
  assert help_s.contains?("ARGS:")
  assert help_s.contains?("OPTIONS:")
  assert help_s.contains?("--verbose")
  assert help_s.contains?("[default: a.out]")
  assert help_s.contains?("[env: PATH]")

  argv_ver = Array[String].new
  argv_ver.push!("-V")
  mv = app.parse(argv_ver).unwrap
  assert mv.version_requested?
  assert mv.version_text == "dmtool 1.0.0"

  # 6. Error diagnostics: unknown flag with edit-distance suggestion
  argv_typo = Array[String].new
  argv_typo.push!("--verbse")
  argv_typo.push!("main.dm")
  r_typo = app.parse(argv_typo)
  assert r_typo.err?
  assert r_typo.unwrap_err.contains?("did you mean '--verbose'?")

  # 7. Missing required positional
  argv_missing = Array[String].new
  argv_missing.push!("--verbose")
  r_miss = app.parse(argv_missing)
  assert r_miss.err?
  assert r_miss.unwrap_err.contains?("missing required argument '<input>'")

  # 8. Invalid integer parsing in get_i64
  argv_bad_int = Array[String].new
  argv_bad_int.push!("--jobs=abc")
  argv_bad_int.push!("main.dm")
  m_bad = app.parse(argv_bad_int).unwrap
  assert m_bad.get_i64("jobs").err?

  puts "  [OK] std.cli: CliApp non-greedy flags, count/multi/env/default opts, subcommands, suggestions & --help passed"
end

def main -> Int64
  puts "=== Program 23: std.sanitize, std.process, std.shell & std.cli ==="
  test_sanitize
  test_process
  test_shell
  test_cli
  puts "ALL PROCESS, SHELL, SANITIZE & CLI TESTS PASSED!"
  0
end
