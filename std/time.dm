# Demantoid Standard Library — Time, Duration, Stopwatch & UTC Calendar (Howard Hinnant O(1) + Lean 4 Verified)

module StdTime

pub verified total def time_secs_to_ms(s: Int64) -> res: Int64
  requires s >= 0 && s <= 1000000000000
  ensures  res == s * 1000 && res >= s

  s * 1000
end

pub verified total def time_mins_to_secs(m: Int64) -> res: Int64
  requires m >= 0 && m <= 1000000000000
  ensures  res == m * 60

  m * 60
end

pub verified total def time_hours_to_secs(h: Int64) -> res: Int64
  requires h >= 0 && h <= 100000000000
  ensures  res == h * 3600

  h * 3600
end

pub verified total def time_ms_to_ns(ms: Int64) -> res: Int64
  requires ms >= 0 && ms <= 1000000000000
  ensures  res == ms * 1000000

  ms * 1000000
end

pub verified total def time_is_leap_year?(y: Int64) -> res: Bool
  requires y >= 1 && y <= 9999
  ensures  res == (((y % 4) == 0 && (y % 100) != 0) || (y % 400) == 0)

  ((y % 4) == 0 && (y % 100) != 0) || (y % 400) == 0
end

pub verified total def time_days_in_month(y: Int64, m: Int64) -> res: Int64
  requires y >= 1 && y <= 9999 && m >= 1 && m <= 12
  ensures  res >= 28 && res <= 31

  if m == 2
    if ((y % 4) == 0 && (y % 100) != 0) || (y % 400) == 0
      29
    else
      28
    end
  else
    if m == 4 || m == 6 || m == 9 || m == 11
      30
    else
      31
    end
  end
end

# Wall & monotonic clocks
pub def time_now_ms -> Int64
  Clock.now_ms
end

pub def time_now_secs -> Int64
  Clock.now_ms / 1000
end

pub def time_monotonic_ns -> Int64
  Clock.monotonic_ns
end

# Portable millisecond sleep via runtime `Clock.sleep_ms`
pub def time_sleep_ms(ms: Int64)
  return if ms <= 0
  Clock.sleep_ms(ms)
end

# === Duration (Nanosecond-capable, 100% backwards-compatible with ms API) ===

pub struct Duration
  ms: Int64
  sub_ns: Int64
end

impl Duration
  pub def from_ns(ns: Int64) -> Duration
    Duration.new(ms: ns / 1000000, sub_ns: ns % 1000000)
  end

  pub def from_ms(ms: Int64) -> Duration
    Duration.new(ms: ms, sub_ns: 0)
  end

  pub def from_secs(secs: Int64) -> Duration
    Duration.new(ms: secs * 1000, sub_ns: 0)
  end

  pub def from_mins(mins: Int64) -> Duration
    Duration.new(ms: mins * 60000, sub_ns: 0)
  end

  pub def from_hours(hours: Int64) -> Duration
    Duration.new(ms: hours * 3600000, sub_ns: 0)
  end

  pub def as_ns -> Int64
    @ms * 1000000 + @sub_ns
  end

  pub def as_ms -> Int64
    @ms
  end

  pub def as_secs -> Int64
    @ms / 1000
  end

  pub def add(other: Duration) -> Duration
    Duration.from_ns(as_ns + other.as_ns)
  end

  pub def sub(other: Duration) -> Duration
    Duration.from_ns(as_ns - other.as_ns)
  end

  pub def humanize -> String
    buf = StringBuf.with_capacity(24)
    v = @ms
    if v < 0
      buf.push_byte!(45_u8)
      v = -v
    end
    if v < 1000
      buf << "#{v}ms"
      return buf.freeze
    end
    total_secs = v / 1000
    rem_ms = v % 1000
    if total_secs < 60
      if rem_ms == 0
        buf << "#{total_secs}s"
      else
        buf << "#{total_secs}s #{rem_ms}ms"
      end
      return buf.freeze
    end
    total_mins = total_secs / 60
    rem_secs = total_secs % 60
    if total_mins < 60
      if rem_secs == 0
        buf << "#{total_mins}m"
      else
        buf << "#{total_mins}m #{rem_secs}s"
      end
      return buf.freeze
    end
    hours = total_mins / 60
    rem_mins = total_mins % 60
    if rem_mins == 0 && rem_secs == 0
      buf << "#{hours}h"
    elsif rem_secs == 0
      buf << "#{hours}h #{rem_mins}m"
    else
      buf << "#{hours}h #{rem_mins}m #{rem_secs}s"
    end
    buf.freeze
  end
end

# === Stopwatch ===

pub struct Stopwatch
  start_ns: Int64
end

impl Stopwatch
  pub def start -> Stopwatch
    Stopwatch.new(start_ns: Clock.monotonic_ns)
  end

  pub def elapsed_ns -> Int64
    Clock.monotonic_ns - @start_ns
  end

  pub def elapsed_us -> Int64
    (Clock.monotonic_ns - @start_ns) / 1000
  end

  pub def elapsed_ms -> Int64
    (Clock.monotonic_ns - @start_ns) / 1000000
  end

  pub def reset!
    @start_ns = Clock.monotonic_ns
  end
end

# === UTC DateTime (O(1) Howard Hinnant Civil Calendar) ===

pub struct DateTime
  year: Int64
  month: Int64
  day: Int64
  hour: Int64
  min: Int64
  sec: Int64
end

def time_floor_div(a: Int64, b: Int64) -> Int64
  q = a / b
  r = a % b
  if r < 0 then q - 1 else q end
end

impl DateTime
  def floor_div(a: Int64, b: Int64) -> Int64
    q = a / b
    r = a % b
    if r < 0 then q - 1 else q end
  end

  def push_2d!(mut buf: StringBuf, v: Int64)
    n = if v < 0 then -v else v end
    buf.push_byte!((48 + ((n / 10) % 10)).to_u8)
    buf.push_byte!((48 + (n % 10)).to_u8)
  end

  def push_4d!(mut buf: StringBuf, v: Int64)
    n = if v < 0 then -v else v end
    buf.push_byte!((48 + ((n / 1000) % 10)).to_u8)
    buf.push_byte!((48 + ((n / 100) % 10)).to_u8)
    buf.push_byte!((48 + ((n / 10) % 10)).to_u8)
    buf.push_byte!((48 + (n % 10)).to_u8)
  end

  pub def from_unix(secs: Int64) -> DateTime
    days = floor_div(secs, 86400)
    sod = secs - days * 86400
    hour = sod / 3600
    min = (sod % 3600) / 60
    sec = sod % 60

    z = days + 719468
    era = floor_div(z, 146097)
    doe = z - era * 146097
    yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365
    y = yoe + era * 400
    doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
    mp = (5 * doy + 2) / 153
    d = doy - (153 * mp + 2) / 5 + 1
    m = if mp < 10 then mp + 3 else mp - 9 end
    year = if m <= 2 then y + 1 else y end

    DateTime.new(year: year, month: m, day: d, hour: hour, min: min, sec: sec)
  end

  pub def to_unix -> Int64
    y = if @month <= 2 then @year - 1 else @year end
    era = floor_div(y, 400)
    yoe = y - era * 400
    mp = if @month > 2 then @month - 3 else @month + 9 end
    doy = (153 * mp + 2) / 5 + @day - 1
    doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
    days = era * 146097 + doe - 719468
    days * 86400 + @hour * 3600 + @min * 60 + @sec
  end

  # Day of week: 0 = Sunday, 1 = Monday, ..., 6 = Saturday (1970-01-01 was Thursday = 4)
  pub def weekday -> Int64
    days = floor_div(to_unix, 86400)
    w = (days + 4) % 7
    if w < 0 then w + 7 else w end
  end

  pub def weekday_name -> Str
    w = weekday
    if w == 0
      "Sunday"
    elsif w == 1
      "Monday"
    elsif w == 2
      "Tuesday"
    elsif w == 3
      "Wednesday"
    elsif w == 4
      "Thursday"
    elsif w == 5
      "Friday"
    else
      "Saturday"
    end
  end

  pub def add_secs(delta: Int64) -> DateTime
    DateTime.from_unix(to_unix + delta)
  end

  pub def to_iso8601 -> String
    buf = StringBuf.with_capacity(20)
    if @year < 0
      buf.push_byte!(45_u8)
    end
    push_4d!(mut buf, @year)
    buf.push_byte!(45_u8)
    push_2d!(mut buf, @month)
    buf.push_byte!(45_u8)
    push_2d!(mut buf, @day)
    buf.push_byte!(84_u8)
    push_2d!(mut buf, @hour)
    buf.push_byte!(58_u8)
    push_2d!(mut buf, @min)
    buf.push_byte!(58_u8)
    push_2d!(mut buf, @sec)
    buf.push_byte!(90_u8)
    buf.freeze
  end
end

pub def utc_from_unix(secs: Int64) -> DateTime
  DateTime.from_unix(secs)
end

pub def utc_to_unix(dt: DateTime) -> Int64
  dt.to_unix
end

pub def utc_format_iso8601(dt: DateTime) -> String
  dt.to_iso8601
end

def time_parse_fixed_digits(s: Str, off: Int64, count: Int64) -> Result[Int64, String]
  return Err("ISO-8601 timestamp truncated") if off + count > s.size.to_int
  acc = 0
  i = 0
  while i < count
    b = s.byte_at(off + i)
    return Err("expected ASCII digit in ISO-8601 timestamp at offset #{off + i}") if b < 48_u8 || b > 57_u8
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  Ok(acc)
end

# Parses RFC 3339 / ISO-8601 timestamps into UTC `DateTime`:
#   - `YYYY-MM-DDTHH:MM:SSZ`
#   - `YYYY-MM-DDTHH:MM:SS.fffZ`
#   - `YYYY-MM-DDTHH:MM:SS+HH:MM` / `-HH:MM`
#   - `YYYY-MM-DD HH:MM:SSZ`
pub def utc_parse_iso8601(s: Str) -> Result[DateTime, String]
  t = s.trim
  len = t.size.to_int
  return Err("ISO-8601 timestamp too short") if len < 19

  year = try time_parse_fixed_digits(t, 0, 4)
  return Err("expected '-' after year in ISO-8601") if t.byte_at(4) != 45_u8
  month = try time_parse_fixed_digits(t, 5, 2)
  return Err("expected '-' after month in ISO-8601") if t.byte_at(7) != 45_u8
  day = try time_parse_fixed_digits(t, 8, 2)

  sep = t.byte_at(10)
  return Err("expected 'T' or ' ' separator in ISO-8601") if sep != 84_u8 && sep != 116_u8 && sep != 32_u8
  hour = try time_parse_fixed_digits(t, 11, 2)
  return Err("expected ':' after hour in ISO-8601") if t.byte_at(13) != 58_u8
  min = try time_parse_fixed_digits(t, 14, 2)
  return Err("expected ':' after minute in ISO-8601") if t.byte_at(16) != 58_u8
  sec = try time_parse_fixed_digits(t, 17, 2)

  return Err("ISO-8601 year out of range") if year < 1 || year > 9999
  return Err("ISO-8601 month out of range") if month < 1 || month > 12
  max_day = time_days_in_month(year, month)
  return Err("ISO-8601 day out of range") if day < 1 || day > max_day
  return Err("ISO-8601 hour out of range") if hour < 0 || hour > 23
  return Err("ISO-8601 minute out of range") if min < 0 || min > 59
  return Err("ISO-8601 second out of range") if sec < 0 || sec > 59

  pos = 19
  # Optional fractional seconds `.123456`
  if pos < len && t.byte_at(pos) == 46_u8
    pos += 1
    frac_digits = 0
    while pos < len && t.byte_at(pos) >= 48_u8 && t.byte_at(pos) <= 57_u8
      pos += 1
      frac_digits += 1
    end
    return Err("expected digits after '.' in ISO-8601") if frac_digits == 0
  end

  # Optional timezone: 'Z'/'z' or '+HH:MM'/'-HH:MM'
  tz_offset_secs = 0
  if pos < len
    tz = t.byte_at(pos)
    if tz == 90_u8 || tz == 122_u8
      pos += 1
      return Err("unexpected trailing characters in ISO-8601") if pos != len
    elsif tz == 43_u8 || tz == 45_u8
      tz_sign = if tz == 43_u8 then 1 else -1 end
      return Err("invalid ISO-8601 timezone offset") if pos + 6 != len || t.byte_at(pos + 3) != 58_u8
      tz_h = try time_parse_fixed_digits(t, pos + 1, 2)
      tz_m = try time_parse_fixed_digits(t, pos + 4, 2)
      return Err("ISO-8601 timezone offset out of range") if tz_h > 23 || tz_m > 59
      tz_offset_secs = tz_sign * (tz_h * 3600 + tz_m * 60)
    else
      return Err("unexpected timezone marker in ISO-8601")
    end
  end

  dt = DateTime.new(year: year, month: month, day: day, hour: hour, min: min, sec: sec)
  if tz_offset_secs == 0
    Ok(dt)
  else
    # Convert local offset time to UTC by subtracting offset
    Ok(utc_from_unix(utc_to_unix(dt) - tz_offset_secs))
  end
end
