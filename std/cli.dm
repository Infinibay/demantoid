# Demantoid Standard Library — CLI Argument & Environment Variable Parsing

module StdCli

pub def cli_env_get(name: Str) -> String
  Env.get(name)
end

pub def cli_env_get_or(name: Str, fallback: Str) -> String
  if Env.has?(name)
    Env.get(name)
  else
    fallback.to_string
  end
end

pub def cli_env_has?(name: Str) -> Bool
  Env.has?(name)
end

# Returns process arguments excluding argv[0] (executable path), like Ruby ARGV
pub def cli_raw_args -> Array[String]
  n = Env.args_count
  out = Array[String].new
  i = 1
  while i < n
    out.push!(Env.arg(i))
    i += 1
  end
  out
end

def cli_strip_dashes(name: Str) -> Str
  if name.starts_with?("--")
    name.strip_prefix("--")
  elsif name.starts_with?("-")
    name.strip_prefix("-")
  else
    name
  end
end

def cli_set_opt!(mut keys: Array[String], mut vals: Array[String], key: Str, val: Str)
  n = keys.size.to_int
  i = 0
  while i < n
    if keys[i] == key
      vals[i] = val.to_string
      return
    end
    i += 1
  end
  keys.push!(key.to_string)
  vals.push!(val.to_string)
end

def cli_add_flag!(mut flags: Array[String], name: Str)
  n = flags.size.to_int
  i = 0
  while i < n
    return if flags[i] == name
    i += 1
  end
  flags.push!(name.to_string)
end

pub struct CliArgs
  flags: Array[String]
  opt_keys: Array[String]
  opt_vals: Array[String]
  positionals: Array[String]
end

impl CliArgs
  pub def has_flag?(name: Str) -> Bool
    target = cli_strip_dashes(name)
    n = @flags.size.to_int
    i = 0
    while i < n
      return true if @flags[i] == target
      i += 1
    end
    false
  end

  pub def get_opt(name: Str) -> String
    target = cli_strip_dashes(name)
    n = @opt_keys.size.to_int
    i = 0
    while i < n
      return @opt_vals[i].to_string if @opt_keys[i] == target
      i += 1
    end
    ""
  end

  pub def get_opt_or(name: Str, fallback: Str) -> String
    target = cli_strip_dashes(name)
    n = @opt_keys.size.to_int
    i = 0
    while i < n
      return @opt_vals[i].to_string if @opt_keys[i] == target
      i += 1
    end
    fallback.to_string
  end

  pub def get_opt_i64(name: Str, fallback: Int64) -> Int64
    target = cli_strip_dashes(name)
    n = @opt_keys.size.to_int
    i = 0
    while i < n
      if @opt_keys[i] == target
        v = @opt_vals[i]
        if v.empty?
          return fallback
        else
          return v.to_i64
        end
      end
      i += 1
    end
    fallback
  end

  pub def positional_count -> Int64
    @positionals.size.to_int
  end

  pub def positional(idx: Int64) -> String
    if idx < 0 || idx >= @positionals.size.to_int
      ""
    else
      @positionals[idx].to_string
    end
  end
end

# Parses CLI arguments supporting `--flag`, `-f`, `-abc`, `--key=val`, `--key val`, and `--` separator
pub def cli_parse(raw: Array[String]) -> CliArgs
  flags = Array[String].new
  opt_keys = Array[String].new
  opt_vals = Array[String].new
  positionals = Array[String].new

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

    if arg.starts_with?("--") && arg.size.to_int > 2
      rest = arg.strip_prefix("--")
      eq = rest.index_of('=')
      if eq > 0
        k = rest.slice(0, eq)
        v = rest.slice(eq + 1, rest.size)
        cli_set_opt!(mut opt_keys, mut opt_vals, k, v)
      elsif i + 1 < n && !raw[i + 1].starts_with?("-")
        cli_set_opt!(mut opt_keys, mut opt_vals, rest, raw[i + 1])
        i += 1
      else
        cli_add_flag!(mut flags, rest)
      end
    elsif arg.starts_with?("-") && arg.size.to_int > 1
      rest = arg.strip_prefix("-")
      eq = rest.index_of('=')
      if eq > 0
        k = rest.slice(0, eq)
        v = rest.slice(eq + 1, rest.size)
        cli_set_opt!(mut opt_keys, mut opt_vals, k, v)
      elsif rest.size.to_int == 1
        cli_add_flag!(mut flags, rest)
      else
        # Bundled short flags like -vh
        j = 0
        rlen = rest.size.to_int
        while j < rlen
          cli_add_flag!(mut flags, rest.slice(j, j + 1))
          j += 1
        end
      end
    else
      positionals.push!(arg.to_string)
    end

    i += 1
  end

  CliArgs.new(
    flags: flags,
    opt_keys: opt_keys,
    opt_vals: opt_vals,
    positionals: positionals
  )
end

# ============================================================
# Verified CLI Helper Kernels (Lean 4 Proved)
# ============================================================

pub verified total def cli_min3(a: Int64, b: Int64, c: Int64) -> res: Int64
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

pub verified total def cli_suggest_threshold(len: Int64) -> res: Int64
  requires len >= 0
  ensures  res >= 1 && res <= 3

  if len <= 4
    1
  else
    if len <= 8
      2
    else
      3
    end
  end
end

# ============================================================
# Declarative CLI Parser Helpers
# ============================================================

def cli_edit_distance(a: Str, b: Str) -> Int64
  na = a.size.to_int
  nb = b.size.to_int
  return nb if na == 0
  return na if nb == 0

  prev = Array[Int64].new
  curr = Array[Int64].new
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
      curr[j] = cli_min3(del_c, ins_c, sub_c)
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

def cli_parse_strict_i64(s: Str) -> Result[Int64, String]
  len = s.size.to_int
  if len == 0
    return Err("empty integer value")
  end
  i = 0
  if s.byte_at(0) == 45_u8 || s.byte_at(0) == 43_u8
    if len == 1
      return Err("invalid integer '#{s}'")
    end
    i = 1
  end
  while i < len
    b = s.byte_at(i)
    if b < 48_u8 || b > 57_u8
      return Err("invalid integer '#{s}'")
    end
    i += 1
  end
  Ok(s.to_i64)
end

def cli_push_spaces!(mut buf: StringBuf, n: Int64)
  i = 0
  while i < n
    buf.push_byte!(32_u8)
    i += 1
  end
end

def cli_find_str(arr: Array[String], key: Str) -> Int64
  return -1 if key.empty?
  n = arr.size.to_int
  i = 0
  while i < n
    return i if arr[i] == key
    i += 1
  end
  -1
end

def cli_lookup_opt(opt_names: Array[String], opt_present: Array[Bool], opt_vals: Array[String], name: Str) -> Option[String]
  target = cli_strip_dashes(name)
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

def cli_suggest_long(flag_longs: Array[String], opt_longs: Array[String], unknown: Str) -> String
  best_name = ""
  best_dist = 999
  thresh = cli_suggest_threshold(unknown.size.to_int)

  nf = flag_longs.size.to_int
  i = 0
  while i < nf
    cand = flag_longs[i]
    d = cli_edit_distance(unknown, cand)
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
    d = cli_edit_distance(unknown, cand)
    if d <= thresh && d < best_dist
      best_dist = d
      best_name = cand.to_string
    end
    i += 1
  end

  dh = cli_edit_distance(unknown, "help")
  if dh <= thresh && dh < best_dist
    best_dist = dh
    best_name = "help"
  end
  dv = cli_edit_distance(unknown, "version")
  if dv <= thresh && dv < best_dist
    best_dist = dv
    best_name = "version"
  end
  best_name
end

def cli_unknown_long_err(flag_longs: Array[String], opt_longs: Array[String], unknown: Str) -> String
  sugg = cli_suggest_long(flag_longs, opt_longs, unknown)
  if sugg.empty?
    "unknown flag '--#{unknown}'"
  else
    "unknown flag '--#{unknown}'; did you mean '--#{sugg}'?"
  end
end

def cli_format_version(name: Str, version: Str) -> String
  if version.empty?
    name.to_string
  else
    "#{name} #{version}"
  end
end

def cli_format_help(
    name: Str,
    version: Str,
    about: Str,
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
  buf = StringBuf.with_capacity(512)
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

  # Usage line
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

  # Subcommands section
  ns = sub_names.size.to_int
  if ns > 0
    buf << "\nCOMMANDS:\n"
    i = 0
    while i < ns
      nm = sub_names[i]
      buf << "  "
      buf << nm
      pad = col_w - nm.size.to_int
      cli_push_spaces!(mut buf, if pad < 2 then 2 else pad end)
      buf << sub_abouts[i]
      buf << "\n"
      i += 1
    end
  end

  # Positionals section
  if np > 0
    buf << "\nARGS:\n"
    i = 0
    while i < np
      label_buf = StringBuf.with_capacity(32)
      if pos_required[i]
        label_buf << "<"
        label_buf << pos_names[i]
        label_buf << ">"
      else
        label_buf << "["
        label_buf << pos_names[i]
        label_buf << "]"
      end
      lbl = label_buf.freeze
      buf << "  "
      buf << lbl
      pad = col_w - lbl.size.to_int
      cli_push_spaces!(mut buf, if pad < 2 then 2 else pad end)
      buf << pos_helps[i]
      buf << "\n"
      i += 1
    end
  end

  # Options & flags section
  buf << "\nOPTIONS:\n"
  nf = flag_longs.size.to_int
  i = 0
  while i < nf
    spec = StringBuf.with_capacity(32)
    if !flag_shorts[i].empty?
      spec << "-"
      spec << flag_shorts[i]
      spec << ", "
    else
      spec << "    "
    end
    spec << "--"
    spec << flag_longs[i]
    if flag_is_count[i]
      spec << "..."
    end
    sp_str = spec.freeze
    buf << "  "
    buf << sp_str
    pad = col_w - sp_str.size.to_int
    cli_push_spaces!(mut buf, if pad < 2 then 2 else pad end)
    buf << flag_helps[i]
    buf << "\n"
    i += 1
  end

  no = opt_longs.size.to_int
  i = 0
  while i < no
    spec = StringBuf.with_capacity(40)
    if !opt_shorts[i].empty?
      spec << "-"
      spec << opt_shorts[i]
      spec << ", "
    else
      spec << "    "
    end
    spec << "--"
    spec << opt_longs[i]
    if opt_is_multi[i]
      spec << " <VAL>..."
    else
      spec << " <VAL>"
    end
    sp_str = spec.freeze
    buf << "  "
    buf << sp_str
    pad = col_w - sp_str.size.to_int
    cli_push_spaces!(mut buf, if pad < 2 then 2 else pad end)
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
  cli_push_spaces!(mut buf, col_w - h_spec.size.to_int)
  buf << "Print help information\n"

  v_spec = "-V, --version"
  buf << "  "
  buf << v_spec
  cli_push_spaces!(mut buf, col_w - v_spec.size.to_int)
  buf << "Print version information\n"

  buf.freeze
end

# ============================================================
# Declarative CLI Types (`CliMatches` & `CliApp`)
# ============================================================

pub struct CliMatches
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

impl CliMatches
  pub def flag?(name: Str) -> Bool
    target = cli_strip_dashes(name)
    n = @flag_names.size.to_int
    i = 0
    while i < n
      return @flag_counts[i] > 0 if @flag_names[i] == target
      i += 1
    end
    false
  end

  pub def flag_count(name: Str) -> Int64
    target = cli_strip_dashes(name)
    n = @flag_names.size.to_int
    i = 0
    while i < n
      return @flag_counts[i] if @flag_names[i] == target
      i += 1
    end
    0
  end

  pub def get_str(name: Str) -> Option[String]
    cli_lookup_opt(@opt_names, @opt_present, @opt_vals, name)
  end

  pub def get_str_or(name: Str, fallback: Str) -> String
    opt = cli_lookup_opt(@opt_names, @opt_present, @opt_vals, name)
    if opt.some?
      opt.unwrap
    else
      fallback.to_string
    end
  end

  pub def get_i64(name: Str) -> Result[Int64, String]
    opt = cli_lookup_opt(@opt_names, @opt_present, @opt_vals, name)
    if opt.some?
      cli_parse_strict_i64(opt.unwrap)
    else
      Err("option '#{name}' was not provided")
    end
  end

  pub def get_all(name: Str) -> Array[String]
    target = cli_strip_dashes(name)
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

  pub def pos_count -> Int64
    @positionals.size.to_int
  end

  pub def pos(idx: Int64) -> Option[String]
    if idx < 0 || idx >= @positionals.size.to_int
      None
    else
      Some(@positionals[idx].to_string)
    end
  end

  pub def pos_by_name(name: Str) -> Option[String]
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

  pub def help_requested? -> Bool
    @help_req
  end

  pub def version_requested? -> Bool
    @version_req
  end

  pub def help_text -> String
    @rendered_help.to_string
  end

  pub def version_text -> String
    @rendered_version.to_string
  end
end

pub struct CliApp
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

impl CliApp
  pub def new(name: Str, version: Str, about: Str) -> CliApp
    CliApp.new(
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

  pub def flag!(long: Str, short: Str, help: Str)
    @flag_longs.push!(cli_strip_dashes(long).to_string)
    @flag_shorts.push!(cli_strip_dashes(short).to_string)
    @flag_helps.push!(help.to_string)
    @flag_is_count.push!(false)
  end

  pub def count_flag!(long: Str, short: Str, help: Str)
    @flag_longs.push!(cli_strip_dashes(long).to_string)
    @flag_shorts.push!(cli_strip_dashes(short).to_string)
    @flag_helps.push!(help.to_string)
    @flag_is_count.push!(true)
  end

  pub def opt!(long: Str, short: Str, default_val: Str, env_var: Str, help: Str)
    @opt_longs.push!(cli_strip_dashes(long).to_string)
    @opt_shorts.push!(cli_strip_dashes(short).to_string)
    @opt_defaults.push!(default_val.to_string)
    @opt_envs.push!(env_var.to_string)
    @opt_helps.push!(help.to_string)
    @opt_is_multi.push!(false)
  end

  pub def multi_opt!(long: Str, short: Str, help: Str)
    @opt_longs.push!(cli_strip_dashes(long).to_string)
    @opt_shorts.push!(cli_strip_dashes(short).to_string)
    @opt_defaults.push!("")
    @opt_envs.push!("")
    @opt_helps.push!(help.to_string)
    @opt_is_multi.push!(true)
  end

  pub def pos!(name: Str, required: Bool, help: Str)
    @pos_names.push!(name.to_string)
    @pos_required.push!(required)
    @pos_helps.push!(help.to_string)
  end

  pub def subcommand!(name: Str, about: Str)
    @sub_names.push!(name.to_string)
    @sub_abouts.push!(about.to_string)
  end

  pub def render_version -> String
    cli_format_version(@name, @version)
  end

  pub def render_help -> String
    cli_format_help(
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

  pub def parse(raw_args: Array[String]) -> Result[CliMatches, String]
    nf = @flag_longs.size.to_int
    no = @opt_longs.size.to_int
    np = @pos_names.size.to_int

    flag_names = Array[String].new
    flag_counts = Array[Int64].new
    i = 0
    while i < nf
      flag_names.push!(@flag_longs[i].to_string)
      flag_counts.push!(0)
      i += 1
    end

    opt_names = Array[String].new
    opt_present = Array[Bool].new
    opt_vals = Array[String].new
    i = 0
    while i < no
      opt_names.push!(@opt_longs[i].to_string)
      opt_present.push!(false)
      opt_vals.push!("")
      i += 1
    end

    pos_names_copy = Array[String].new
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

    n = raw_args.size.to_int
    i = 0
    while i < n
      arg = raw_args[i]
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

      if arg.starts_with?("--") && arg.size.to_int > 2
        rest = arg.strip_prefix("--")
        eq = rest.index_of('=')
        if eq > 0
          k = rest.slice(0, eq)
          v = rest.slice(eq + 1, rest.size)
          oidx = cli_find_str(@opt_longs, k)
          if oidx >= 0
            opt_present[oidx] = true
            opt_vals[oidx] = v.to_string
            if @opt_is_multi[oidx]
              multi_names.push!(@opt_longs[oidx].to_string)
              multi_vals.push!(v.to_string)
            end
          elsif cli_find_str(@flag_longs, k) >= 0
            return Err("flag '--#{k}' does not take a value")
          else
            return Err(cli_unknown_long_err(@flag_longs, @opt_longs, k))
          end
        else
          fidx = cli_find_str(@flag_longs, rest)
          if fidx >= 0
            if @flag_is_count[fidx]
              flag_counts[fidx] = flag_counts[fidx] + 1
            else
              flag_counts[fidx] = 1
            end
          else
            oidx = cli_find_str(@opt_longs, rest)
            if oidx >= 0
              if i + 1 >= n
                return Err("option '--#{rest}' requires a value")
              end
              i += 1
              v = raw_args[i]
              opt_present[oidx] = true
              opt_vals[oidx] = v.to_string
              if @opt_is_multi[oidx]
                multi_names.push!(@opt_longs[oidx].to_string)
                multi_vals.push!(v.to_string)
              end
            else
              return Err(cli_unknown_long_err(@flag_longs, @opt_longs, rest))
            end
          end
        end
      elsif arg.starts_with?("-") && arg.size.to_int > 1
        rest = arg.strip_prefix("-")
        eq = rest.index_of('=')
        if eq == 1
          sk = rest.slice(0, 1)
          v = rest.slice(2, rest.size)
          oidx = cli_find_str(@opt_shorts, sk)
          if oidx >= 0
            opt_present[oidx] = true
            opt_vals[oidx] = v.to_string
            if @opt_is_multi[oidx]
              multi_names.push!(@opt_longs[oidx].to_string)
              multi_vals.push!(v.to_string)
            end
          elsif cli_find_str(@flag_shorts, sk) >= 0
            return Err("flag '-#{sk}' does not take a value")
          else
            return Err("unknown option '-#{sk}'")
          end
        else
          rlen = rest.size.to_int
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
            fidx = cli_find_str(@flag_shorts, ch)
            if fidx >= 0
              if @flag_is_count[fidx]
                flag_counts[fidx] = flag_counts[fidx] + 1
              else
                flag_counts[fidx] = 1
              end
              j += 1
              next
            end
            oidx = cli_find_str(@opt_shorts, ch)
            if oidx >= 0
              val_s = ""
              if j + 1 < rlen
                val_s = rest.slice(j + 1, rlen).to_string
              else
                if i + 1 >= n
                  return Err("option '-#{ch}' requires a value")
                end
                i += 1
                val_s = raw_args[i].to_string
              end
              opt_present[oidx] = true
              opt_vals[oidx] = val_s.to_string
              if @opt_is_multi[oidx]
                multi_names.push!(@opt_longs[oidx].to_string)
                multi_vals.push!(val_s.to_string)
              end
              break
            end
            return Err("unknown short flag '-#{ch}'")
          end
        end
      else
        if subcmd.empty? && positionals.size.to_int == 0 && cli_find_str(@sub_names, arg) >= 0
          subcmd = arg.to_string
        else
          positionals.push!(arg.to_string)
        end
      end

      i += 1
    end

    # Apply env-var & default fallbacks for unset options
    i = 0
    while i < no
      if !opt_present[i]
        if !@opt_envs[i].empty? && Env.has?(@opt_envs[i])
          opt_vals[i] = Env.get(@opt_envs[i])
          opt_present[i] = true
        elsif !@opt_defaults[i].empty?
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
          return Err("missing required argument '<#{@pos_names[i]}>'")
        end
        i += 1
      end
    end

    rendered_help = cli_format_help(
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
    rendered_version = cli_format_version(@name, @version)

    Ok(CliMatches.new(
        flag_names: flag_names,
        flag_counts: flag_counts,
        opt_names: opt_names,
        opt_present: opt_present,
        opt_vals: opt_vals,
        multi_names: multi_names,
        multi_vals: multi_vals,
        pos_names: pos_names_copy,
        positionals: positionals,
        subcmd: subcmd,
        help_req: help_req,
        version_req: version_req,
        rendered_help: rendered_help,
        rendered_version: rendered_version
    ))
  end
end

pub def cli_app(name: Str, version: Str, about: Str) -> CliApp
  CliApp.new(name, version, about)
end
