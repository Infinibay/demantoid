# Demantoid Standard Library — Declarative & Ad-Hoc CLI Argument Parsing
# Uses `std.os` for `os.args` and `os.env` (zero duplicate env/arg wrappers)
# and unified `ParseError` from `std.error`.

module StdOsCli

import std.prelude
import std.error
import std.os

# ============================================================
# 1. Verified CLI Suggestion Kernels (Formally Verified)
# ============================================================

pub verified total def min3(a: Int64, b: Int64, c: Int64) -> res: Int64
  ensures res <= a && res <= b && res <= c && (res == a || res == b || res == c)

  if a <= b
    if a <= c
      a
    else
      c
    end
  else
    if b <= c
      b
    else
      c
    end
  end
end

pub verified total def suggest_threshold(len: Int64) -> res: Int64
  requires len >= 0
  ensures  res >= 1 && res <= 3

  if len <= 4
    1
  elsif len <= 8
    2
  else
    3
  end
end

# ============================================================
# 2. Internal Helpers
# ============================================================

def strip_dashes(name: StrView) -> StrView
  if name.starts_with?("--")
    name.strip_prefix("--")
  elsif name.starts_with?("-")
    name.strip_prefix("-")
  else
    name
  end
end

def edit_distance(a: StrView, b: StrView) -> Int64
  na = a.size
  nb = b.size
  return nb if na == 0
  return na if nb == 0

  prev = Array[Int64].with_capacity((nb + 1).to_u64)
  curr = Array[Int64].with_capacity((nb + 1).to_u64)
  j = 0
  while j <= nb
    prev.push!(j)
    curr.push!(0)
    j += 1
  end

  i = 1
  while i <= na
    curr[0] = i
    ca = a.byte_at(i - 1)
    j = 1
    while j <= nb
      cost = if ca == b.byte_at(j - 1) then 0 else 1 end
      del_c = prev[j] + 1
      ins_c = curr[j - 1] + 1
      sub_c = prev[j - 1] + cost
      curr[j] = min3(del_c, ins_c, sub_c)
      j += 1
    end
    j = 0
    while j <= nb
      prev[j] = curr[j]
      j += 1
    end
    i += 1
  end
  prev[nb]
end

def parse_strict_i64(s: StrView) -> Result[Int64, ParseError]
  len = s.size
  if len == 0
    return Err(ParseError.simple("empty integer value"))
  end
  i = 0
  if s.byte_at(0) == 45_u8 || s.byte_at(0) == 43_u8
    if len == 1
      return Err(ParseError.at(0, "invalid integer '#{s}'"))
    end
    i = 1
  end
  while i < len
    b = s.byte_at(i)
    if b < 48_u8 || b > 57_u8
      return Err(ParseError.at(i, "invalid integer '#{s}'"))
    end
    i += 1
  end
  Ok(s.to_i64)
end

def push_spaces!(mut buf: String, n: Int64)
  i = 0
  while i < n
    buf.push_byte!(32_u8)
    i += 1
  end
end

def find_str(arr: Array[String], key: StrView) -> Int64
  return -1 if key.empty?
  n = arr.size.to_int
  i = 0
  while i < n
    return i if arr[i] == key
    i += 1
  end
  -1
end

def suggest_long(flag_longs: Array[String], opt_longs: Array[String], unknown: StrView) -> String
  best_name = ""
  best_dist = 999
  thresh = suggest_threshold(unknown.size)

  nf = flag_longs.size.to_int
  i = 0
  while i < nf
    cand = flag_longs[i]
    d = edit_distance(unknown, cand)
    if d <= thresh && d < best_dist
      best_dist = d
      best_name = cand.to_string
    end
    i += 1
  end

  no = opt_longs.size.to_int
  i = 0
  while i < no
    cand = opt_longs[i]
    d = edit_distance(unknown, cand)
    if d <= thresh && d < best_dist
      best_dist = d
      best_name = cand.to_string
    end
    i += 1
  end

  dh = edit_distance(unknown, "help")
  if dh <= thresh && dh < best_dist
    best_dist = dh
    best_name = "help"
  end
  dv = edit_distance(unknown, "version")
  if dv <= thresh && dv < best_dist
    best_dist = dv
    best_name = "version"
  end
  best_name
end

def unknown_long_err(flag_longs: Array[String], opt_longs: Array[String], unknown: StrView) -> ParseError
  sugg = suggest_long(flag_longs, opt_longs, unknown)
  if sugg.empty?
    ParseError.simple("unknown flag '--#{unknown}'")
  else
    ParseError.simple("unknown flag '--#{unknown}'; did you mean '--#{sugg}'?")
  end
end

def add_flag_count!(mut names: Array[String], mut counts: Array[Int64], name: StrView)
  idx = find_str(names, name)
  if idx >= 0
    counts[idx] = counts[idx] + 1
  else
    names.push!(name.to_string)
    counts.push!(1)
  end
end

def set_opt_val!(mut names: Array[String], mut present: Array[Bool], mut vals: Array[String], key: StrView, val: StrView)
  idx = find_str(names, key)
  if idx >= 0
    present[idx] = true
    vals[idx] = val.to_string
  else
    names.push!(key.to_string)
    present.push!(true)
    vals.push!(val.to_string)
  end
end

def lookup_opt(opt_names: Array[String], opt_present: Array[Bool], opt_vals: Array[String], name: StrView) -> Option[String]
  target = strip_dashes(name)
  n = opt_names.size.to_int
  i = 0
  while i < n
    if opt_names[i] == target
      if opt_present[i]
        return Some(opt_vals[i].to_string)
      end
      return None
    end
    i += 1
  end
  None
end

def format_version_impl(name: StrView, version: StrView) -> String
  if version.empty?
    name.to_string
  else
    "#{name} #{version}"
  end
end

def format_help_impl(
    name: StrView,
    version: StrView,
    about: StrView,
    flag_longs: Array[String],
    flag_shorts: Array[String],
    flag_helps: Array[String],
    flag_is_count: Array[Bool],
    opt_longs: Array[String],
    opt_shorts: Array[String],
    opt_defaults: Array[String],
    opt_envs: Array[String],
    opt_helps: Array[String],
    opt_is_multi: Array[Bool],
    pos_names: Array[String],
    pos_required: Array[Bool],
    pos_helps: Array[String],
    sub_names: Array[String],
    sub_abouts: Array[String]
  ) -> String
  buf = String.with_capacity(512)
  buf << name
  if !version.empty?
    buf << " "
    buf << version
  end
  buf << "\n"
  if !about.empty?
    buf << about
    buf << "\n"
  end

  buf << "\nUSAGE:\n  "
  buf << name
  buf << " [OPTIONS]"
  if sub_names.size.to_int > 0
    buf << " [COMMAND]"
  end
  np = pos_names.size.to_int
  i = 0
  while i < np
    buf << " "
    if pos_required[i]
      buf << "<"
      buf << pos_names[i]
      buf << ">"
    else
      buf << "["
      buf << pos_names[i]
      buf << "]"
    end
    i += 1
  end
  buf << "\n"

  col_w = 24

  ns = sub_names.size.to_int
  if ns > 0
    buf << "\nCOMMANDS:\n"
    i = 0
    while i < ns
      nm = sub_names[i]
      buf << "  "
      buf << nm
      pad = col_w - nm.size
      push_spaces!(mut buf, if pad < 2 then 2 else pad end)
      buf << sub_abouts[i]
      buf << "\n"
      i += 1
    end
  end

  if np > 0
    buf << "\nARGS:\n"
    i = 0
    while i < np
      lbl = String.with_capacity(32)
      if pos_required[i]
        lbl << "<"
        lbl << pos_names[i]
        lbl << ">"
      else
        lbl << "["
        lbl << pos_names[i]
        lbl << "]"
      end
      buf << "  "
      buf << lbl
      pad = col_w - lbl.size
      push_spaces!(mut buf, if pad < 2 then 2 else pad end)
      buf << pos_helps[i]
      buf << "\n"
      i += 1
    end
  end

  buf << "\nOPTIONS:\n"
  nf = flag_longs.size.to_int
  i = 0
  while i < nf
    sp_str = String.with_capacity(32)
    if !flag_shorts[i].empty?
      sp_str << "-"
      sp_str << flag_shorts[i]
      sp_str << ", "
    else
      sp_str << "    "
    end
    sp_str << "--"
    sp_str << flag_longs[i]
    if flag_is_count[i]
      sp_str << "..."
    end
    buf << "  "
    buf << sp_str
    pad = col_w - sp_str.size
    push_spaces!(mut buf, if pad < 2 then 2 else pad end)
    buf << flag_helps[i]
    buf << "\n"
    i += 1
  end

  no = opt_longs.size.to_int
  i = 0
  while i < no
    sp_str = String.with_capacity(40)
    if !opt_shorts[i].empty?
      sp_str << "-"
      sp_str << opt_shorts[i]
      sp_str << ", "
    else
      sp_str << "    "
    end
    sp_str << "--"
    sp_str << opt_longs[i]
    if opt_is_multi[i]
      sp_str << " <VAL>..."
    else
      sp_str << " <VAL>"
    end
    buf << "  "
    buf << sp_str
    pad = col_w - sp_str.size
    push_spaces!(mut buf, if pad < 2 then 2 else pad end)
    buf << opt_helps[i]
    if !opt_defaults[i].empty?
      buf << " [default: "
      buf << opt_defaults[i]
      buf << "]"
    end
    if !opt_envs[i].empty?
      buf << " [env: "
      buf << opt_envs[i]
      buf << "]"
    end
    buf << "\n"
    i += 1
  end

  h_spec = "-h, --help"
  buf << "  "
  buf << h_spec
  push_spaces!(mut buf, col_w - h_spec.size)
  buf << "Print help information\n"

  v_spec = "-V, --version"
  buf << "  "
  buf << v_spec
  push_spaces!(mut buf, col_w - v_spec.size)
  buf << "Print version information\n"

  buf
end

# ============================================================
# 3. Parsed CLI Arguments (`CliArgs`)
# ============================================================

pub struct CliArgs
  flag_names: Array[String]
  flag_counts: Array[Int64]
  opt_names: Array[String]
  opt_present: Array[Bool]
  opt_vals: Array[String]
  multi_names: Array[String]
  multi_vals: Array[String]
  pos_names: Array[String]
  positionals: Array[String]
  subcmd: String
  help_req: Bool
  version_req: Bool
  rendered_help: String
  rendered_version: String
end

def parse_adhoc_impl(raw: Array[String]) -> Result[CliArgs, ParseError]
  flag_names = Array[String].new
  flag_counts = Array[Int64].new
  opt_names = Array[String].new
  opt_present = Array[Bool].new
  opt_vals = Array[String].new
  multi_names = Array[String].new
  multi_vals = Array[String].new
  positionals = Array[String].new
  help_req = false
  version_req = false

  n = raw.size.to_int
  i = 0
  only_pos = false

  while i < n
    arg = raw[i]
    if only_pos
      positionals.push!(arg.to_string)
      i += 1
      next
    end

    if arg == "--"
      only_pos = true
      i += 1
      next
    end

    if arg == "--help" || arg == "-h"
      help_req = true
      add_flag_count!(mut flag_names, mut flag_counts, "help")
      i += 1
      next
    end

    if arg == "--version" || arg == "-V"
      version_req = true
      add_flag_count!(mut flag_names, mut flag_counts, "version")
      i += 1
      next
    end

    if arg.starts_with?("--") && arg.size > 2
      rest = arg.strip_prefix("--")
      match rest.find_char('=')
        when Some(eq)
          if eq == 0
            return Err(ParseError.simple("empty option name in '#{arg}'"))
          end
          k = rest.slice(0, eq)
          v = rest.slice(eq + 1, rest.size)
          set_opt_val!(mut opt_names, mut opt_present, mut opt_vals, k, v)
          multi_names.push!(k.to_string)
          multi_vals.push!(v.to_string)
        when None
          if i + 1 < n && !raw[i + 1].starts_with?("-")
            v = raw[i + 1]
            set_opt_val!(mut opt_names, mut opt_present, mut opt_vals, rest, v)
            multi_names.push!(rest.to_string)
            multi_vals.push!(v.to_string)
            i += 1
          else
            add_flag_count!(mut flag_names, mut flag_counts, rest)
          end
      end
    elsif arg.starts_with?("-") && arg.size > 1
      rest = arg.strip_prefix("-")
      match rest.find_char('=')
        when Some(eq)
          if eq == 0
            return Err(ParseError.simple("empty short option name in '#{arg}'"))
          end
          k = rest.slice(0, eq)
          v = rest.slice(eq + 1, rest.size)
          set_opt_val!(mut opt_names, mut opt_present, mut opt_vals, k, v)
          multi_names.push!(k.to_string)
          multi_vals.push!(v.to_string)
        when None
          if rest.size == 1
            add_flag_count!(mut flag_names, mut flag_counts, rest)
          else
            j = 0
            rlen = rest.size
            while j < rlen
              add_flag_count!(mut flag_names, mut flag_counts, rest.slice(j, j + 1))
              j += 1
            end
          end
      end
    else
      positionals.push!(arg.to_string)
    end

    i += 1
  end

  Ok(CliArgs.new(
    flag_names: take flag_names,
    flag_counts: take flag_counts,
    opt_names: take opt_names,
    opt_present: take opt_present,
    opt_vals: take opt_vals,
    multi_names: take multi_names,
    multi_vals: take multi_vals,
    pos_names: Array[String].new,
    positionals: take positionals,
    subcmd: "",
    help_req: help_req,
    version_req: version_req,
    rendered_help: "",
    rendered_version: ""
  ))
end

impl CliArgs
  pub def parse(raw: Array[String]) -> Result[CliArgs, ParseError]
    parse_adhoc_impl(raw)
  end

  pub def has_flag?(name: StrView) -> Bool
    target = strip_dashes(name)
    n = @flag_names.size.to_int
    i = 0
    while i < n
      return @flag_counts[i] > 0 if @flag_names[i] == target
      i += 1
    end
    false
  end

  pub def flag_count(name: StrView) -> Int64
    target = strip_dashes(name)
    n = @flag_names.size.to_int
    i = 0
    while i < n
      return @flag_counts[i] if @flag_names[i] == target
      i += 1
    end
    0
  end

  pub def get_opt(name: StrView) -> Option[String]
    lookup_opt(@opt_names, @opt_present, @opt_vals, name)
  end

  pub def get_opt_or(name: StrView, fallback: StrView) -> String
    opt = lookup_opt(@opt_names, @opt_present, @opt_vals, name)
    if opt.some?
      opt.unwrap
    else
      fallback.to_string
    end
  end

  pub def get_opt_i64(name: StrView) -> Result[Int64, ParseError]
    opt = lookup_opt(@opt_names, @opt_present, @opt_vals, name)
    if opt.some?
      parse_strict_i64(opt.unwrap)
    else
      Err(ParseError.simple("option '#{name}' was not provided"))
    end
  end

  pub def get_all(name: StrView) -> Array[String]
    target = strip_dashes(name)
    out = Array[String].new
    n = @multi_names.size.to_int
    i = 0
    while i < n
      if @multi_names[i] == target
        out.push!(@multi_vals[i].to_string)
      end
      i += 1
    end
    out
  end

  pub def pos_count -> Int64 = @positionals.size.to_int

  pub def pos(idx: Int64) -> Option[String]
    if idx < 0 || idx >= @positionals.size.to_int
      None
    else
      Some(@positionals[idx].to_string)
    end
  end

  pub def pos_by_name(name: StrView) -> Option[String]
    n = @pos_names.size.to_int
    i = 0
    while i < n
      if @pos_names[i] == name
        if i < @positionals.size.to_int
          return Some(@positionals[i].to_string)
        end
        return None
      end
      i += 1
    end
    None
  end

  pub def subcommand -> Option[String]
    if @subcmd.empty?
      None
    else
      Some(@subcmd.to_string)
    end
  end

  pub def help_requested? -> Bool = @help_req
  pub def version_requested? -> Bool = @version_req
  pub def help_text -> String = @rendered_help.to_string
  pub def version_text -> String = @rendered_version.to_string
end

# Top-level convenience parser & argv[1..] slice using `std.os`
pub def parse(raw: Array[String]) -> Result[CliArgs, ParseError]
  parse_adhoc_impl(raw)
end

pub def process_args -> Array[String]
  all = os.args()
  n = all.size.to_int
  out = Array[String].with_capacity(if n > 1 then (n - 1).to_u64 else 0_u64 end)
  i = 1
  while i < n
    out.push!(all[i].to_string)
    i += 1
  end
  out
end

# ============================================================
# 4. Declarative CLI Specification (`CliSpec`)
# ============================================================

pub struct CliSpec
  name: String
  version: String
  about: String
  flag_longs: Array[String]
  flag_shorts: Array[String]
  flag_helps: Array[String]
  flag_is_count: Array[Bool]
  opt_longs: Array[String]
  opt_shorts: Array[String]
  opt_defaults: Array[String]
  opt_envs: Array[String]
  opt_helps: Array[String]
  opt_is_multi: Array[Bool]
  pos_names: Array[String]
  pos_required: Array[Bool]
  pos_helps: Array[String]
  sub_names: Array[String]
  sub_abouts: Array[String]
end

impl CliSpec
  pub def new(name: StrView, version: StrView, about: StrView) -> CliSpec
    CliSpec.new(
      name: name.to_string,
      version: version.to_string,
      about: about.to_string,
      flag_longs: Array[String].new,
      flag_shorts: Array[String].new,
      flag_helps: Array[String].new,
      flag_is_count: Array[Bool].new,
      opt_longs: Array[String].new,
      opt_shorts: Array[String].new,
      opt_defaults: Array[String].new,
      opt_envs: Array[String].new,
      opt_helps: Array[String].new,
      opt_is_multi: Array[Bool].new,
      pos_names: Array[String].new,
      pos_required: Array[Bool].new,
      pos_helps: Array[String].new,
      sub_names: Array[String].new,
      sub_abouts: Array[String].new
    )
  end

  pub def flag!(long: StrView, short: StrView, help: StrView)
    @flag_longs.push!(strip_dashes(long).to_string)
    @flag_shorts.push!(strip_dashes(short).to_string)
    @flag_helps.push!(help.to_string)
    @flag_is_count.push!(false)
  end

  pub def count_flag!(long: StrView, short: StrView, help: StrView)
    @flag_longs.push!(strip_dashes(long).to_string)
    @flag_shorts.push!(strip_dashes(short).to_string)
    @flag_helps.push!(help.to_string)
    @flag_is_count.push!(true)
  end

  pub def opt!(long: StrView, short: StrView, default_val: StrView, env_var: StrView, help: StrView)
    @opt_longs.push!(strip_dashes(long).to_string)
    @opt_shorts.push!(strip_dashes(short).to_string)
    @opt_defaults.push!(default_val.to_string)
    @opt_envs.push!(env_var.to_string)
    @opt_helps.push!(help.to_string)
    @opt_is_multi.push!(false)
  end

  pub def multi_opt!(long: StrView, short: StrView, help: StrView)
    @opt_longs.push!(strip_dashes(long).to_string)
    @opt_shorts.push!(strip_dashes(short).to_string)
    @opt_defaults.push!("")
    @opt_envs.push!("")
    @opt_helps.push!(help.to_string)
    @opt_is_multi.push!(true)
  end

  pub def pos!(name: StrView, required: Bool, help: StrView)
    @pos_names.push!(name.to_string)
    @pos_required.push!(required)
    @pos_helps.push!(help.to_string)
  end

  pub def subcommand!(name: StrView, about: StrView)
    @sub_names.push!(name.to_string)
    @sub_abouts.push!(about.to_string)
  end

  pub def version_text -> String
    format_version_impl(@name, @version)
  end

  pub def help_text -> String
    format_help_impl(
      @name,
      @version,
      @about,
      @flag_longs,
      @flag_shorts,
      @flag_helps,
      @flag_is_count,
      @opt_longs,
      @opt_shorts,
      @opt_defaults,
      @opt_envs,
      @opt_helps,
      @opt_is_multi,
      @pos_names,
      @pos_required,
      @pos_helps,
      @sub_names,
      @sub_abouts
    )
  end

  pub def parse(raw: Array[String]) -> Result[CliArgs, ParseError]
    nf = @flag_longs.size.to_int
    no = @opt_longs.size.to_int
    np = @pos_names.size.to_int

    flag_names = Array[String].with_capacity(nf.to_u64)
    flag_counts = Array[Int64].with_capacity(nf.to_u64)
    i = 0
    while i < nf
      flag_names.push!(@flag_longs[i].to_string)
      flag_counts.push!(0)
      i += 1
    end

    opt_names = Array[String].with_capacity(no.to_u64)
    opt_present = Array[Bool].with_capacity(no.to_u64)
    opt_vals = Array[String].with_capacity(no.to_u64)
    i = 0
    while i < no
      opt_names.push!(@opt_longs[i].to_string)
      opt_present.push!(false)
      opt_vals.push!("")
      i += 1
    end

    pos_names_copy = Array[String].with_capacity(np.to_u64)
    i = 0
    while i < np
      pos_names_copy.push!(@pos_names[i].to_string)
      i += 1
    end

    multi_names = Array[String].new
    multi_vals = Array[String].new
    positionals = Array[String].new
    subcmd = ""
    help_req = false
    version_req = false
    only_pos = false

    n = raw.size.to_int
    i = 0
    while i < n
      arg = raw[i]
      if only_pos
        positionals.push!(arg.to_string)
        i += 1
        next
      end

      if arg == "--"
        only_pos = true
        i += 1
        next
      end

      if arg == "--help" || arg == "-h"
        help_req = true
        i += 1
        next
      end

      if arg == "--version" || arg == "-V"
        version_req = true
        i += 1
        next
      end

      if arg.starts_with?("--") && arg.size > 2
        rest = arg.strip_prefix("--")
        eq_opt = rest.find_char('=')
        if eq_opt.some? && eq_opt.unwrap > 0
          eq = eq_opt.unwrap
          k = rest.slice(0, eq)
          v = rest.slice(eq + 1, rest.size)
          oidx = find_str(@opt_longs, k)
          if oidx >= 0
            opt_present[oidx] = true
            opt_vals[oidx] = v.to_string
            if @opt_is_multi[oidx]
              multi_names.push!(@opt_longs[oidx].to_string)
              multi_vals.push!(v.to_string)
            end
          elsif find_str(@flag_longs, k) >= 0
            return Err(ParseError.simple("flag '--#{k}' does not take a value"))
          else
            return Err(unknown_long_err(@flag_longs, @opt_longs, k))
          end
        else
          fidx = find_str(@flag_longs, rest)
          if fidx >= 0
            if @flag_is_count[fidx]
              flag_counts[fidx] = flag_counts[fidx] + 1
            else
              flag_counts[fidx] = 1
            end
          else
            oidx = find_str(@opt_longs, rest)
            if oidx >= 0
              if i + 1 >= n
                return Err(ParseError.simple("option '--#{rest}' requires a value"))
              end
              i += 1
              v = raw[i]
              opt_present[oidx] = true
              opt_vals[oidx] = v.to_string
              if @opt_is_multi[oidx]
                multi_names.push!(@opt_longs[oidx].to_string)
                multi_vals.push!(v.to_string)
              end
            else
              return Err(unknown_long_err(@flag_longs, @opt_longs, rest))
            end
          end
        end
      elsif arg.starts_with?("-") && arg.size > 1
        rest = arg.strip_prefix("-")
        eq_opt = rest.find_char('=')
        if eq_opt.some? && eq_opt.unwrap == 1
          sk = rest.slice(0, 1)
          v = rest.slice(2, rest.size)
          oidx = find_str(@opt_shorts, sk)
          if oidx >= 0
            opt_present[oidx] = true
            opt_vals[oidx] = v.to_string
            if @opt_is_multi[oidx]
              multi_names.push!(@opt_longs[oidx].to_string)
              multi_vals.push!(v.to_string)
            end
          elsif find_str(@flag_shorts, sk) >= 0
            return Err(ParseError.simple("flag '-#{sk}' does not take a value"))
          else
            return Err(ParseError.simple("unknown option '-#{sk}'"))
          end
        else
          rlen = rest.size
          j = 0
          while j < rlen
            ch = rest.slice(j, j + 1)
            if ch == "h"
              help_req = true
              j += 1
              next
            elsif ch == "V"
              version_req = true
              j += 1
              next
            end
            fidx = find_str(@flag_shorts, ch)
            if fidx >= 0
              if @flag_is_count[fidx]
                flag_counts[fidx] = flag_counts[fidx] + 1
              else
                flag_counts[fidx] = 1
              end
              j += 1
              next
            end
            oidx = find_str(@opt_shorts, ch)
            if oidx >= 0
              val_s = ""
              if j + 1 < rlen
                val_s = rest.slice(j + 1, rlen).to_string
              else
                if i + 1 >= n
                  return Err(ParseError.simple("option '-#{ch}' requires a value"))
                end
                i += 1
                val_s = raw[i].to_string
              end
              opt_present[oidx] = true
              opt_vals[oidx] = val_s.to_string
              if @opt_is_multi[oidx]
                multi_names.push!(@opt_longs[oidx].to_string)
                multi_vals.push!(val_s.to_string)
              end
              break
            end
            return Err(ParseError.simple("unknown short flag '-#{ch}'"))
          end
        end
      else
        if subcmd.empty? && positionals.size.to_int == 0 && find_str(@sub_names, arg) >= 0
          subcmd = arg.to_string
        else
          positionals.push!(arg.to_string)
        end
      end

      i += 1
    end

    # Apply env-var (via `std.os`) & default fallbacks for unset options
    i = 0
    while i < no
      if !opt_present[i]
        if !@opt_envs[i].empty?
          ev = os.env(@opt_envs[i])
          if ev.some?
            opt_vals[i] = ev.unwrap
            opt_present[i] = true
          end
        end
        if !opt_present[i] && !@opt_defaults[i].empty?
          opt_vals[i] = @opt_defaults[i].to_string
          opt_present[i] = true
        end
      end
      i += 1
    end

    # Validate required positionals unless --help or --version was requested
    if !help_req && !version_req
      pos_len = positionals.size.to_int
      i = 0
      while i < np
        if @pos_required[i] && i >= pos_len
          return Err(ParseError.simple("missing required argument '<#{@pos_names[i]}>'"))
        end
        i += 1
      end
    end

    Ok(CliArgs.new(
      flag_names: take flag_names,
      flag_counts: take flag_counts,
      opt_names: take opt_names,
      opt_present: take opt_present,
      opt_vals: take opt_vals,
      multi_names: take multi_names,
      multi_vals: take multi_vals,
      pos_names: take pos_names_copy,
      positionals: take positionals,
      subcmd: subcmd,
      help_req: help_req,
      version_req: version_req,
      rendered_help: help_text,
      rendered_version: version_text
    ))
  end

  pub def parse_env -> Result[CliArgs, ParseError]
    parse(process_args)
  end
end
