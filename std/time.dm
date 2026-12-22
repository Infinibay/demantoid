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

# === Duration ===

pub struct Duration
  ms: Int64
end

impl Duration
  pub def from_ms(ms: Int64) -> Duration
    Duration.new(ms: ms)
  end

  pub def from_secs(secs: Int64) -> Duration
    Duration.new(ms: secs * 1000)
  end

  pub def from_mins(mins: Int64) -> Duration
    Duration.new(ms: mins * 60000)
  end

  pub def from_hours(hours: Int64) -> Duration
    Duration.new(ms: hours * 3600000)
  end

  pub def as_ms -> Int64
    @ms
  end

  pub def as_secs -> Int64
    @ms / 1000
  end

  pub def add(other: Duration) -> Duration
    Duration.new(ms: @ms + other.ms)
  end

  pub def sub(other: Duration) -> Duration
    Duration.new(ms: @ms - other.ms)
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

pub def utc_from_unix(secs: Int64) -> DateTime
  days = time_floor_div(secs, 86400)
  sod = secs - days * 86400
  hour = sod / 3600
  min = (sod % 3600) / 60
  sec = sod % 60

  z = days + 719468
  era = time_floor_div(z, 146097)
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

pub def utc_to_unix(dt: DateTime) -> Int64
  y = if dt.month <= 2 then dt.year - 1 else dt.year end
  era = time_floor_div(y, 400)
  yoe = y - era * 400
  mp = if dt.month > 2 then dt.month - 3 else dt.month + 9 end
  doy = (153 * mp + 2) / 5 + dt.day - 1
  doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
  days = era * 146097 + doe - 719468
  days * 86400 + dt.hour * 3600 + dt.min * 60 + dt.sec
end

def time_push_2digits!(mut buf: StringBuf, v: Int64)
  n = if v < 0 then -v else v end
  buf.push_byte!((48 + ((n / 10) % 10)).to_u8)
  buf.push_byte!((48 + (n % 10)).to_u8)
end

def time_push_4digits!(mut buf: StringBuf, v: Int64)
  n = if v < 0 then -v else v end
  buf.push_byte!((48 + ((n / 1000) % 10)).to_u8)
  buf.push_byte!((48 + ((n / 100) % 10)).to_u8)
  buf.push_byte!((48 + ((n / 10) % 10)).to_u8)
  buf.push_byte!((48 + (n % 10)).to_u8)
end

pub def utc_format_iso8601(dt: DateTime) -> String
  buf = StringBuf.with_capacity(20)
  if dt.year < 0
    buf.push_byte!(45_u8)
  end
  time_push_4digits!(mut buf, dt.year)
  buf.push_byte!(45_u8)
  time_push_2digits!(mut buf, dt.month)
  buf.push_byte!(45_u8)
  time_push_2digits!(mut buf, dt.day)
  buf.push_byte!(84_u8)
  time_push_2digits!(mut buf, dt.hour)
  buf.push_byte!(58_u8)
  time_push_2digits!(mut buf, dt.min)
  buf.push_byte!(58_u8)
  time_push_2digits!(mut buf, dt.sec)
  buf.push_byte!(90_u8)
  buf.freeze
end
