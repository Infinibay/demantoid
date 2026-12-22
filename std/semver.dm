# Demantoid Standard Library — Semantic Versioning 2.0.0 (SemVer + Lean 4 Verified Comparators)

module StdSemver

pub verified total def semver_compare_triples(
  a1: Int64, a2: Int64, a3: Int64,
  b1: Int64, b2: Int64, b3: Int64
) -> res: Int64
  ensures res == -1 || res == 0 || res == 1
  ensures (a1 == b1 && a2 == b2 && a3 == b3) ==> res == 0

  if a1 < b1
    -1
  else
    if a1 > b1
      1
    else
      if a2 < b2
        -1
      else
        if a2 > b2
          1
        else
          if a3 < b3
            -1
          else
            if a3 > b3
              1
            else
              0
            end
          end
        end
      end
    end
  end
end

pub verified total def semver_caret_compatible?(
  vmaj: Int64, vmin: Int64, vpat: Int64,
  rmaj: Int64, rmin: Int64, rpat: Int64
) -> res: Bool
  requires vmaj >= 0 && vmin >= 0 && vpat >= 0 && rmaj >= 0 && rmin >= 0 && rpat >= 0
  ensures  (rmaj > 0 && vmaj != rmaj) ==> !res

  if rmaj > 0
    vmaj == rmaj && (vmin > rmin || (vmin == rmin && vpat >= rpat))
  else
    if rmin > 0
      vmaj == 0 && vmin == rmin && vpat >= rpat
    else
      vmaj == 0 && vmin == 0 && vpat == rpat
    end
  end
end

pub struct SemVer
  major: Int64
  minor: Int64
  patch: Int64
  valid: Bool
end

def semver_parse_uint(s: Str) -> Int64
  len = s.size.to_int
  return -1 if len == 0
  acc = 0
  i = 0
  while i < len
    b = s.byte_at(i)
    return -1 if b < 48_u8 || b > 57_u8
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  acc
end

pub def semver_parse(s: Str) -> SemVer
  t = s.trim
  if t.starts_with?("v")
    t = t.strip_prefix("v")
  elsif t.starts_with?("V")
    t = t.strip_prefix("V")
  end

  # Strip optional +build and -prerelease suffixes
  plus = t.index_of('+')
  if plus >= 0
    t = t.slice(0, plus)
  end
  dash = t.index_of('-')
  if dash >= 0
    t = t.slice(0, dash)
  end

  d1 = t.index_of('.')
  if d1 <= 0
    return SemVer.new(major: 0, minor: 0, patch: 0, valid: false)
  end
  rest = t.slice(d1 + 1, t.size)
  d2 = rest.index_of('.')
  if d2 <= 0
    return SemVer.new(major: 0, minor: 0, patch: 0, valid: false)
  end

  maj_s = t.slice(0, d1)
  min_s = rest.slice(0, d2)
  pat_s = rest.slice(d2 + 1, rest.size)

  maj = semver_parse_uint(maj_s)
  min = semver_parse_uint(min_s)
  pat = semver_parse_uint(pat_s)
  if maj < 0 || min < 0 || pat < 0
    return SemVer.new(major: 0, minor: 0, patch: 0, valid: false)
  end

  SemVer.new(major: maj, minor: min, patch: pat, valid: true)
end

pub def semver_format(v: SemVer) -> String
  "#{v.major}.#{v.minor}.#{v.patch}"
end

pub def semver_compare(a: SemVer, b: SemVer) -> Int64
  semver_compare_triples(a.major, a.minor, a.patch, b.major, b.minor, b.patch)
end

def semver_satisfies_single?(v: SemVer, clause: Str) -> Bool
  c = clause.trim
  return false if c.empty?

  if c.starts_with?("^")
    r = semver_parse(c.strip_prefix("^"))
    return false if !r.valid
    return semver_caret_compatible?(v.major, v.minor, v.patch, r.major, r.minor, r.patch)
  elsif c.starts_with?("~")
    r = semver_parse(c.strip_prefix("~"))
    return false if !r.valid
    return v.major == r.major && v.minor == r.minor && v.patch >= r.patch
  elsif c.starts_with?(">=")
    r = semver_parse(c.strip_prefix(">="))
    return false if !r.valid
    return semver_compare(v, r) >= 0
  elsif c.starts_with?("<=")
    r = semver_parse(c.strip_prefix("<="))
    return false if !r.valid
    return semver_compare(v, r) <= 0
  elsif c.starts_with?(">")
    r = semver_parse(c.strip_prefix(">"))
    return false if !r.valid
    return semver_compare(v, r) > 0
  elsif c.starts_with?("<")
    r = semver_parse(c.strip_prefix("<"))
    return false if !r.valid
    return semver_compare(v, r) < 0
  elsif c.starts_with?("=")
    r = semver_parse(c.strip_prefix("="))
    return false if !r.valid
    return semver_compare(v, r) == 0
  else
    r = semver_parse(c)
    return false if !r.valid
    return semver_compare(v, r) == 0
  end
end

pub def semver_satisfies?(v: SemVer, req: Str) -> Bool
  return false if !v.valid
  r = req.trim
  return false if r.empty?

  pos = 0
  len = r.size.to_int
  while pos < len
    rest = r.slice(pos, len)
    comma = rest.index_of(',')
    part = if comma < 0 then rest else rest.slice(0, comma) end
    return false if !semver_satisfies_single?(v, part)
    break if comma < 0
    pos = pos + comma + 1
  end
  true
end
