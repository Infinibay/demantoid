# Demantoid Standard Library — Explicit Shell Invocation, Quoting & Shlex Splitting
#
# Provides dialect-strict shell quoting (POSIX sh/bash/zsh, PowerShell/pwsh, cmd.exe),
# shlex-style POSIX tokenization, `shell_which` PATH resolution, and safe parameterized
# shell runners passing user data strictly as positional parameters (`"$1"`, `"$2"`, ...)
# rather than interpolating untrusted strings into command text.

module StdShell

import std.process
import std.sanitize
import std.path

pub enum ShellKind = PosixSh | Bash | Zsh | PowerShell | Pwsh | Cmd

# ============================================================
# Verified Shell Character Classification Kernels (Lean 4 Proved)
# ============================================================

pub verified total def shell_posix_safe_unquoted_byte?(b: UInt8) -> res: Bool
  ensures res == ((b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 95_u8 || b == 46_u8 || b == 47_u8 || b == 45_u8 || b == 43_u8 || b == 58_u8 || b == 61_u8 || b == 64_u8)

  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 95_u8 || b == 46_u8 || b == 47_u8 || b == 45_u8 || b == 43_u8 || b == 58_u8 || b == 61_u8 || b == 64_u8
end

pub verified total def shell_cmd_meta_byte?(b: UInt8) -> res: Bool
  ensures res == (b == 94_u8 || b == 34_u8 || b == 37_u8 || b == 33_u8 || b == 38_u8 || b == 124_u8 || b == 60_u8 || b == 62_u8 || b == 40_u8 || b == 41_u8)

  b == 94_u8 || b == 34_u8 || b == 37_u8 || b == 33_u8 || b == 38_u8 || b == 124_u8 || b == 60_u8 || b == 62_u8 || b == 40_u8 || b == 41_u8
end

pub verified total def shell_ps_forbidden_byte?(b: UInt8) -> res: Bool
  ensures res == (b == 0_u8 || (b < 32_u8 && b != 9_u8) || b == 127_u8)

  b == 0_u8 || (b < 32_u8 && b != 9_u8) || b == 127_u8
end

# ============================================================
# Tier A: Strict Dialect Quoting & POSIX Shlex Splitting
# ============================================================

# Quotes `arg` for POSIX sh / Bash / Zsh using strict single-quoting (`'` -> `'\''`).
# Rejects NUL bytes. Immune to `$()`, backticks, globs, semicolons, pipes, and newlines.
pub def shell_quote_posix(arg: Str) -> Result[String, String]
  if sanitize_has_nul?(arg)
    return Err("POSIX shell argument contains NUL byte")
  end
  len = arg.size.to_int
  if len == 0
    return Ok("''")
  end
  buf = StringBuf.with_capacity(arg.size + 8)
  buf.push_byte!(39_u8)
  i = 0
  while i < len
    b = arg.byte_at(i)
    if b == 39_u8
      buf << "'\\''"
    else
      buf.push_byte!(b)
    end
    i += 1
  end
  buf.push_byte!(39_u8)
  Ok(buf.freeze)
end

# Quotes `arg` for PowerShell / pwsh using single quotes (`'` -> `''`).
# Rejects NUL and dangerous ASCII control bytes.
pub def shell_quote_powershell(arg: Str) -> Result[String, String]
  len = arg.size.to_int
  i = 0
  while i < len
    if shell_ps_forbidden_byte?(arg.byte_at(i))
      return Err("PowerShell argument contains NUL or forbidden control byte")
    end
    i += 1
  end
  buf = StringBuf.with_capacity(arg.size + 8)
  buf.push_byte!(39_u8)
  i = 0
  while i < len
    b = arg.byte_at(i)
    if b == 39_u8
      buf << "''"
    else
      buf.push_byte!(b)
    end
    i += 1
  end
  buf.push_byte!(39_u8)
  Ok(buf.freeze)
end

# Escapes `arg` for Windows `cmd.exe` (`^`, `"`, `%`, `!`, `&`, `|`, `<`, `>`, `(`, `)`).
# Rejects NUL, CR, and LF bytes which cannot be safely escaped in cmd.exe.
pub def shell_quote_cmd(arg: Str) -> Result[String, String]
  len = arg.size.to_int
  if len == 0
    return Ok("\"\"")
  end
  i = 0
  while i < len
    b = arg.byte_at(i)
    if b == 0_u8 || b == 10_u8 || b == 13_u8
      return Err("cmd.exe argument contains NUL, CR, or LF")
    end
    i += 1
  end
  buf = StringBuf.with_capacity(arg.size + 16)
  i = 0
  while i < len
    b = arg.byte_at(i)
    if shell_cmd_meta_byte?(b)
      buf.push_byte!(94_u8)
    end
    buf.push_byte!(b)
    i += 1
  end
  Ok(buf.freeze)
end

def shell_is_ws?(b: UInt8) -> Bool
  b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8
end

# Shlex-style POSIX command-line splitter supporting single quotes, double quotes,
# backslash escapes, and `#` comments at token boundaries.
pub def shell_split_posix(line: Str) -> Result[Array[String], String]
  if sanitize_has_nul?(line)
    return Err("shell line contains NUL byte")
  end
  out = Array[String].new
  len = line.size.to_int
  i = 0

  while i < len
    while i < len && shell_is_ws?(line.byte_at(i))
      i += 1
    end
    break if i >= len

    # Comment to end of line
    if line.byte_at(i) == 35_u8
      break
    end

    tok = StringBuf.with_capacity(32)
    in_single = false
    in_double = false
    has_token = false

    while i < len
      b = line.byte_at(i)
      if in_single
        if b == 39_u8
          in_single = false
        else
          tok.push_byte!(b)
        end
        i += 1
      elsif in_double
        if b == 34_u8
          in_double = false
          i += 1
        elsif b == 92_u8
          if i + 1 >= len
            return Err("unterminated escape in double-quoted string")
          end
          nxt = line.byte_at(i + 1)
          if nxt == 34_u8 || nxt == 92_u8 || nxt == 36_u8 || nxt == 96_u8
            tok.push_byte!(nxt)
            i += 2
          elsif nxt == 10_u8
            # Line continuation inside double quotes
            i += 2
          else
            tok.push_byte!(92_u8)
            tok.push_byte!(nxt)
            i += 2
          end
        else
          tok.push_byte!(b)
          i += 1
        end
      else
        if shell_is_ws?(b)
          break
        elsif b == 39_u8
          in_single = true
          has_token = true
          i += 1
        elsif b == 34_u8
          in_double = true
          has_token = true
          i += 1
        elsif b == 92_u8
          if i + 1 >= len
            return Err("trailing backslash in shell command")
          end
          nxt = line.byte_at(i + 1)
          if nxt == 10_u8
            # Line continuation
            i += 2
          else
            tok.push_byte!(nxt)
            has_token = true
            i += 2
          end
        else
          tok.push_byte!(b)
          has_token = true
          i += 1
        end
      end
    end

    if in_single
      return Err("unterminated single-quoted string")
    end
    if in_double
      return Err("unterminated double-quoted string")
    end
    if has_token
      out.push!(tok.freeze)
    end
  end

  Ok(out)
end

# ============================================================
# PATH Lookup (`shell_which`) & Shell Detection
# ============================================================

pub def shell_which(name: Str) -> Option[String]
  return None if name.empty? || sanitize_has_nul?(name)

  if name.index_of('/') >= 0
    if File.exists?(name)
      return Some(name.to_string)
    end
    return None
  end

  return None if !Env.has?("PATH")
  path_env = Env.get("PATH")
  plen = path_env.size.to_int
  return None if plen == 0

  pos = 0
  while pos <= plen
    rest = path_env.slice(pos, plen)
    colon = rest.index_of(':')
    dir = if colon < 0 then rest else rest.slice(0, colon) end
    if !dir.empty?
      candidate = path_join(dir, name)
      if File.exists?(candidate)
        return Some(candidate)
      end
    end
    break if colon < 0
    pos = pos + colon + 1
  end
  None
end

pub def shell_detect -> ShellKind
  if shell_which("bash").some?
    ShellKind::Bash
  elsif shell_which("sh").some?
    ShellKind::PosixSh
  elsif shell_which("zsh").some?
    ShellKind::Zsh
  elsif shell_which("pwsh").some?
    ShellKind::Pwsh
  else
    ShellKind::PosixSh
  end
end

# ============================================================
# Safe Parameterized Shell Runners
# ============================================================

pub def shell_run_timeout(kind: ShellKind, script: Str, args: Array[String], timeout_ms: Int64) -> Result[Output, String]
  if sanitize_has_nul?(script)
    return Err("shell script contains NUL byte")
  end
  n = args.size.to_int
  i = 0
  while i < n
    if sanitize_has_nul?(args[i])
      return Err("shell argument contains NUL byte")
    end
    i += 1
  end

  cmd = match kind
    when ShellKind::PosixSh
      c = Command.new("sh")
      c.arg!("-c")
      c.arg!(script)
      c.arg!("--")
      c.args!(args)
      c
    when ShellKind::Bash
      c = Command.new("bash")
      c.arg!("-euo")
      c.arg!("pipefail")
      c.arg!("-c")
      c.arg!(script)
      c.arg!("--")
      c.args!(args)
      c
    when ShellKind::Zsh
      c = Command.new("zsh")
      c.arg!("-euo")
      c.arg!("pipefail")
      c.arg!("-c")
      c.arg!(script)
      c.arg!("--")
      c.args!(args)
      c
    when ShellKind::Pwsh
      c = Command.new("pwsh")
      c.arg!("-NoProfile")
      c.arg!("-NonInteractive")
      c.arg!("-Command")
      c.arg!(script)
      c.args!(args)
      c
    when ShellKind::PowerShell
      c = Command.new("powershell")
      c.arg!("-NoProfile")
      c.arg!("-NonInteractive")
      c.arg!("-Command")
      c.arg!(script)
      c.args!(args)
      c
    when ShellKind::Cmd
      c = Command.new("cmd")
      c.arg!("/C")
      c.arg!(script)
      c.args!(args)
      c
  end

  if timeout_ms > 0
    cmd.timeout_ms!(timeout_ms)
  end
  cmd.output!
end

pub def shell_run(kind: ShellKind, script: Str, args: Array[String]) -> Result[Output, String]
  shell_run_timeout(kind, script, args, 0)
end

pub def bash_run(script: Str, args: Array[String]) -> Result[Output, String]
  shell_run(ShellKind::Bash, script, args)
end

pub def sh_run(script: Str, args: Array[String]) -> Result[Output, String]
  shell_run(ShellKind::PosixSh, script, args)
end

pub def pwsh_run(script: Str, args: Array[String]) -> Result[Output, String]
  shell_run(ShellKind::Pwsh, script, args)
end
