# Demantoid Standard Library — Process Environment Variables & Arguments

module StdEnv

extern_spec("dm_rt")
  def env_rt_set(k: Str, v: Str) -> Int32 as "dm_os_env_set"
  def env_rt_remove(k: Str) -> Int32 as "dm_os_env_remove"
  def env_rt_errno -> Int32 as "dm_sys_errno"
end

pub def env_has?(key: Str) -> Bool
  Env.has?(key)
end

pub def env_get(key: Str) -> Option[String]
  if Env.has?(key)
    Some(Env.get(key))
  else
    None
  end
end

pub def env_get_or(key: Str, default_val: Str) -> String
  if Env.has?(key)
    Env.get(key)
  else
    default_val.to_string
  end
end

pub def env_set!(key: Str, val: Str) -> Result[Bool, Int32]
  if key.empty?
    return Err(22_i32)
  end
  rc = trusted(reason: "dm_os_env_set calls setenv(k, v, 1) with bounds-checked DmStr slices") do
    dm_rt.env_rt_set(key, val)
  end
  if rc == 0_i32
    Ok(true)
  else
    err = trusted(reason: "dm_sys_errno reads thread-local errno after setenv failure") do
      dm_rt.env_rt_errno
    end
    Err(err)
  end
end

pub def env_remove!(key: Str) -> Result[Bool, Int32]
  if key.empty?
    return Err(22_i32)
  end
  rc = trusted(reason: "dm_os_env_remove calls unsetenv(k) with bounds-checked DmStr slice") do
    dm_rt.env_rt_remove(key)
  end
  if rc == 0_i32
    Ok(true)
  else
    err = trusted(reason: "dm_sys_errno reads thread-local errno after unsetenv failure") do
      dm_rt.env_rt_errno
    end
    Err(err)
  end
end

# Returns all process arguments including argv[0].
pub def env_args -> Array[String]
  n = Env.args_count
  out = Array[String].new
  i = 0
  while i < n
    out.push!(Env.arg(i))
    i += 1
  end
  out
end

# Returns argv[0] if present.
pub def env_arg0 -> Option[String]
  if Env.args_count > 0
    Some(Env.arg(0))
  else
    None
  end
end

# Splits a colon-separated PATH-like string into non-empty entries.
pub def env_split_paths(val: Str) -> Array[String]
  out = Array[String].new
  len = val.size.to_int
  return out if len == 0

  start = 0
  i = 0
  while i <= len
    is_sep = if i == len then true else val.byte_at(i) == 58_u8 end
    if is_sep
      if i > start
        out.push!(val.slice(start, i).to_string)
      end
      start = i + 1
    end
    i += 1
  end
  out
end

pub def env_path_entries -> Array[String]
  if Env.has?("PATH")
    env_split_paths(Env.get("PATH").as_str)
  else
    Array[String].new
  end
end
