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
