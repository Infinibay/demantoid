# Demantoid Standard Library — Time, Duration, Instant, DateTime, Formatting & TZif v2/v3 TimeZones
# Features:
#   - `Duration` (nanosecond precision, `Equatable`, `Comparable`, `Printable`, `humanize`)
#   - `Instant` (monotonic clock)
#   - `DateTime` (Howard Hinnant O(1) civil calendar, UTC + explicit `offset_secs` + `tz_name`,
#     `now_local` via `dm_os_tz_offset_secs`/`dm_os_tz_name`, `format`/`parse`, ISO-8601/RFC 3339, RFC 2822)
#   - Pure-Demantoid RFC 8536 TZif v1/v2/v3/v4 binary parser (`TimeZone.load`, `offset_at`, `to_local`)

module StdOsTime

import std.prelude
import std.error
import std.io.fs

extern_spec("dm_rt")
  def time_rt_tz_offset_secs(unix_secs: Int64) -> Int32 as "dm_os_tz_offset_secs"
  def time_rt_tz_name(mut out: String, unix_secs: Int64) -> Int32 as "dm_os_tz_name"
end

# ============================================================
# 1. Verified Calendar & Unit Conversion Kernels (Formally Verified)
# ============================================================

pub verified total def is_leap_year?(y: Int64) -> res: Bool
  requires y >= 1 && y <= 9999
  ensures  ((y % 400) == 0 ==> res)
  ensures  ((y % 4) != 0 ==> !res)
  ensures  (((y % 100) == 0 && (y % 400) != 0) ==> !res)

  if (y % 400) == 0
    true
  elsif (y % 100) == 0
    false
  else
    (y % 4) == 0
  end
end

pub verified total def days_in_month(y: Int64, m: Int64) -> res: Int64
  requires y >= 1 && y <= 9999 && m >= 1 && m <= 12
  ensures  res >= 28 && res <= 31
  ensures  (m != 2 ==> res >= 30)

  match m
    when 2 then
      if ((y % 4) == 0 && (y % 100) != 0) || (y % 400) == 0
        29
      else
        28
      end
    when 4, 6, 9, 11 then 30
    when _ then 31
  end
end

pub verified total def secs_to_ns(s: Int64) -> res: Int64
  requires s >= 0 && s <= 9000000000
  ensures  res >= 0 && (res / 1000000000) == s && (res % 1000000000) == 0

  s * 1000000000
end

pub verified total def clamp_tz_offset(secs: Int64) -> res: Int64
  ensures res >= -86400 && res <= 86400

  if secs < -86400
    -86400
  elsif secs > 86400
    86400
  else
    secs
  end
end

# ============================================================
# 2. Clocks & Sleep
# ============================================================

pub def now_ms -> Int64 = Clock.now_ms
pub def now_secs -> Int64 = Clock.now_ms / 1000
pub def monotonic_ns -> Int64 = Clock.monotonic_ns

pub def sleep_ms(ms: Int64)
  return if ms <= 0
  Clock.sleep_ms(ms)
end

pub def sleep(d: Duration)
  ms = d.as_ms
  return if ms <= 0
  Clock.sleep_ms(ms)
end

# ============================================================
# 3. Duration (Nanosecond Precision)
# ============================================================

pub struct Duration
  ns: Int64
end

impl Equatable for Duration
  pub def equals?(other: Self) -> Bool
    @ns == other.ns
  end
end

impl Comparable for Duration
  pub def compare(other: Self) -> Int64
    if @ns < other.ns
      -1
    elsif @ns > other.ns
      1
    else
      0
    end
  end
end

impl Printable for Duration
  pub def to_s -> String
    humanize
  end
end

impl Duration
  pub def zero -> Duration
    Duration.new(ns: 0)
  end

  pub def from_ns(ns: Int64) -> Duration
    Duration.new(ns: ns)
  end

  pub def from_us(us: Int64) -> Duration
    Duration.new(ns: us * 1000)
  end

  pub def from_ms(ms: Int64) -> Duration
    Duration.new(ns: ms * 1000000)
  end

  pub def from_secs(secs: Int64) -> Duration
    Duration.new(ns: secs * 1000000000)
  end

  pub def from_mins(mins: Int64) -> Duration
    Duration.new(ns: mins * 60000000000)
  end

  pub def from_hours(hours: Int64) -> Duration
    Duration.new(ns: hours * 3600000000000)
  end

  pub def from_days(days: Int64) -> Duration
    Duration.new(ns: days * 86400000000000)
  end

  pub def as_ns -> Int64 = @ns
  pub def as_us -> Int64 = @ns / 1000
  pub def as_ms -> Int64 = @ns / 1000000
  pub def as_secs -> Int64 = @ns / 1000000000
  pub def as_secs_f64 -> Float64 = @ns.to_f64 / 1000000000.0
  pub def zero? -> Bool = @ns == 0

  pub def add(other: Duration) -> Duration
    Duration.new(ns: @ns + other.ns)
  end

  pub def sub(other: Duration) -> Duration
    Duration.new(ns: @ns - other.ns)
  end

  pub def humanize -> String
    v = @ns
    return "-2562047h 47m 16s" if v == Int64::MIN
    buf = String.with_capacity(28)
    if v < 0
      buf.push_byte!(45_u8)
      v = -v
    end
    if v < 1000
      buf << "#{v}ns"
      return buf
    end
    if v < 1000000
      buf << "#{v / 1000}us"
      return buf
    end
    ms = v / 1000000
    if ms < 1000
      buf << "#{ms}ms"
      return buf
    end
    total_secs = ms / 1000
    rem_ms = ms % 1000
    if total_secs < 60
      if rem_ms == 0
        buf << "#{total_secs}s"
      else
        buf << "#{total_secs}s #{rem_ms}ms"
      end
      return buf
    end
    total_mins = total_secs / 60
    rem_secs = total_secs % 60
    if total_mins < 60
      if rem_secs == 0
        buf << "#{total_mins}m"
      else
        buf << "#{total_mins}m #{rem_secs}s"
      end
      return buf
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
    buf
  end
end

# Ergonomic Duration unit extensions: `500.ms`, `5.seconds`, `2.hours`, `7.days`
extend Int64
  pub def ns -> Duration = Duration.from_ns(self)
  pub def us -> Duration = Duration.from_us(self)
  pub def ms -> Duration = Duration.from_ms(self)
  pub def sec -> Duration = Duration.from_secs(self)
  pub def seconds -> Duration = Duration.from_secs(self)
  pub def min -> Duration = Duration.from_mins(self)
  pub def minutes -> Duration = Duration.from_mins(self)
  pub def hour -> Duration = Duration.from_hours(self)
  pub def hours -> Duration = Duration.from_hours(self)
  pub def day -> Duration = Duration.from_days(self)
  pub def days -> Duration = Duration.from_days(self)
end

# ============================================================
# 4. Instant (Monotonic Clock)
# ============================================================

pub struct Instant
  ns: Int64
end

impl Equatable for Instant
  pub def equals?(other: Self) -> Bool
    @ns == other.ns
  end
end

impl Comparable for Instant
  pub def compare(other: Self) -> Int64
    if @ns < other.ns
      -1
    elsif @ns > other.ns
      1
    else
      0
    end
  end
end

impl Instant
  pub def now -> Instant
    Instant.new(ns: Clock.monotonic_ns)
  end

  pub def elapsed -> Duration
    d = Clock.monotonic_ns - @ns
    Duration.from_ns(if d < 0 then 0 else d end)
  end

  pub def duration_since(earlier: Instant) -> Duration
    d = @ns - earlier.ns
    Duration.from_ns(if d < 0 then 0 else d end)
  end
end

# ============================================================
# 5. Internal Calendar & Formatting Helpers
# ============================================================

def floor_div(a: Int64, b: Int64) -> Int64
  q = a / b
  r = a % b
  if r < 0 then q - 1 else q end
end

def civil_days_from_ymd(year: Int64, month: Int64, day: Int64) -> Int64
  y = if month <= 2 then year - 1 else year end
  era = floor_div(y, 400)
  yoe = y - era * 400
  mp = if month > 2 then month - 3 else month + 9 end
  doy = (153 * mp + 2) / 5 + day - 1
  doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
  era * 146097 + doe - 719468
end

def push_2d!(mut buf: String, v: Int64)
  n = if v < 0 then -v else v end
  buf.push_byte!((48 + ((n / 10) % 10)).to_u8)
  buf.push_byte!((48 + (n % 10)).to_u8)
end

def push_4d!(mut buf: String, v: Int64)
  n = if v < 0 then -v else v end
  buf.push_byte!((48 + ((n / 1000) % 10)).to_u8)
  buf.push_byte!((48 + ((n / 100) % 10)).to_u8)
  buf.push_byte!((48 + ((n / 10) % 10)).to_u8)
  buf.push_byte!((48 + (n % 10)).to_u8)
end

def push_offset_hhmm!(mut buf: String, offset_secs: Int32, with_colon: Bool)
  off = offset_secs.to_i64
  if off < 0
    buf.push_byte!(45_u8)
    off = -off
  else
    buf.push_byte!(43_u8)
  end
  h = off / 3600
  m = (off % 3600) / 60
  push_2d!(mut buf, h)
  if with_colon
    buf.push_byte!(58_u8)
  end
  push_2d!(mut buf, m)
end

def format_offset_name(offset_secs: Int32) -> String
  return "UTC" if offset_secs == 0_i32
  buf = String.with_capacity(8)
  push_offset_hhmm!(mut buf, offset_secs, true)
  buf
end

def weekday_short_str(w: Int64) -> StrView
  if w == 0
    "Sun"
  elsif w == 1
    "Mon"
  elsif w == 2
    "Tue"
  elsif w == 3
    "Wed"
  elsif w == 4
    "Thu"
  elsif w == 5
    "Fri"
  else
    "Sat"
  end
end

def weekday_full_str(w: Int64) -> StrView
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

def month_short_str(m: Int64) -> StrView
  if m == 1
    "Jan"
  elsif m == 2
    "Feb"
  elsif m == 3
    "Mar"
  elsif m == 4
    "Apr"
  elsif m == 5
    "May"
  elsif m == 6
    "Jun"
  elsif m == 7
    "Jul"
  elsif m == 8
    "Aug"
  elsif m == 9
    "Sep"
  elsif m == 10
    "Oct"
  elsif m == 11
    "Nov"
  else
    "Dec"
  end
end

def month_full_str(m: Int64) -> StrView
  if m == 1
    "January"
  elsif m == 2
    "February"
  elsif m == 3
    "March"
  elsif m == 4
    "April"
  elsif m == 5
    "May"
  elsif m == 6
    "June"
  elsif m == 7
    "July"
  elsif m == 8
    "August"
  elsif m == 9
    "September"
  elsif m == 10
    "October"
  elsif m == 11
    "November"
  else
    "December"
  end
end

def parse_month_short(s: StrView) -> Int64
  if s.casecmp?("Jan")
    1
  elsif s.casecmp?("Feb")
    2
  elsif s.casecmp?("Mar")
    3
  elsif s.casecmp?("Apr")
    4
  elsif s.casecmp?("May")
    5
  elsif s.casecmp?("Jun")
    6
  elsif s.casecmp?("Jul")
    7
  elsif s.casecmp?("Aug")
    8
  elsif s.casecmp?("Sep")
    9
  elsif s.casecmp?("Oct")
    10
  elsif s.casecmp?("Nov")
    11
  elsif s.casecmp?("Dec")
    12
  else
    -1
  end
end

def parse_weekday_short(s: StrView) -> Int64
  if s.casecmp?("Sun")
    0
  elsif s.casecmp?("Mon")
    1
  elsif s.casecmp?("Tue")
    2
  elsif s.casecmp?("Wed")
    3
  elsif s.casecmp?("Thu")
    4
  elsif s.casecmp?("Fri")
    5
  elsif s.casecmp?("Sat")
    6
  else
    -1
  end
end

def parse_fixed_digits(src: StrView, off: Int64, count: Int64) -> Result[Int64, ParseError]
  if off + count > src.size
    return Err(ParseError.at(off, "unexpected end of timestamp"))
  end
  acc = 0
  i = 0
  while i < count
    b = src.byte_at(off + i)
    if b < 48_u8 || b > 57_u8
      return Err(ParseError.at(off + i, "expected ASCII digit"))
    end
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  Ok(acc)
end

def dt_from_unix_offset_impl(secs: Int64, offset_secs: Int32, tz_name: StrView) -> DateTime
  clamped_i64 = clamp_tz_offset(offset_secs.to_i64)
  clamped: Int32 = clamped_i64
  local_secs = secs + clamped_i64
  days = floor_div(local_secs, 86400)
  sod = local_secs - days * 86400
  hour = sod / 3600
  rem = sod % 3600
  min = rem / 60
  sec = rem % 60

  # Howard Hinnant civil-from-days algorithm
  z = days + 719468
  era = floor_div(z, 146097)
  doe = z - era * 146097
  yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365
  y = yoe + era * 400
  doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
  mp = (5 * doy + 2) / 153
  day = doy - (153 * mp + 2) / 5 + 1
  month = if mp < 10 then mp + 3 else mp - 9 end
  year = if month <= 2 then y + 1 else y end

  tzn = if tz_name.empty? then format_offset_name(clamped) else tz_name.to_string end
  DateTime.new(
    year: year,
    month: month,
    day: day,
    hour: hour,
    min: min,
    sec: sec,
    offset_secs: clamped,
    tz_name: tzn
  )
end

def validate_ymd_hms(year: Int64, month: Int64, day: Int64, hour: Int64, min: Int64, sec: Int64) -> Result[Unit, ParseError]
  return Err(ParseError.simple("year out of range: #{year}")) if year < 1 || year > 9999
  return Err(ParseError.simple("month out of range: #{month}")) if month < 1 || month > 12
  max_day = days_in_month(year, month)
  return Err(ParseError.simple("day out of range: #{day}")) if day < 1 || day > max_day
  return Err(ParseError.simple("hour out of range: #{hour}")) if hour < 0 || hour > 23
  return Err(ParseError.simple("minute out of range: #{min}")) if min < 0 || min > 59
  return Err(ParseError.simple("second out of range: #{sec}")) if sec < 0 || sec > 59
  Ok(Unit)
end

def dt_parse_iso8601_impl(s: StrView) -> Result[DateTime, ParseError]
  t = s.trim
  len = t.size
  return Err(ParseError.at(0, "ISO-8601 timestamp too short")) if len < 19

  year = try parse_fixed_digits(t, 0, 4)
  return Err(ParseError.at(4, "expected '-' after year")) if t.byte_at(4) != 45_u8
  month = try parse_fixed_digits(t, 5, 2)
  return Err(ParseError.at(7, "expected '-' after month")) if t.byte_at(7) != 45_u8
  day = try parse_fixed_digits(t, 8, 2)

  sep = t.byte_at(10)
  return Err(ParseError.at(10, "expected 'T' or ' ' separator")) if sep != 84_u8 && sep != 116_u8 && sep != 32_u8
  hour = try parse_fixed_digits(t, 11, 2)
  return Err(ParseError.at(13, "expected ':' after hour")) if t.byte_at(13) != 58_u8
  min = try parse_fixed_digits(t, 14, 2)
  return Err(ParseError.at(16, "expected ':' after minute")) if t.byte_at(16) != 58_u8
  sec = try parse_fixed_digits(t, 17, 2)

  try validate_ymd_hms(year, month, day, hour, min, sec)

  pos = 19
  # Optional fractional seconds `.123456`
  if pos < len && t.byte_at(pos) == 46_u8
    pos += 1
    frac_digits = 0
    while pos < len && t.byte_at(pos) >= 48_u8 && t.byte_at(pos) <= 57_u8
      pos += 1
      frac_digits += 1
    end
    return Err(ParseError.at(pos, "expected digits after '.'")) if frac_digits == 0
  end

  # Optional timezone: 'Z'/'z' or '+HH:MM'/'-HH:MM' or '+HHMM'/'-HHMM'
  tz_offset_i64 = 0
  tz_name = "UTC"
  if pos < len
    tz = t.byte_at(pos)
    if tz == 90_u8 || tz == 122_u8
      pos += 1
      return Err(ParseError.at(pos, "unexpected trailing characters")) if pos != len
    elsif tz == 43_u8 || tz == 45_u8
      tz_sign = if tz == 43_u8 then 1 else -1 end
      rem = len - pos
      if rem == 6 && t.byte_at(pos + 3) == 58_u8
        tz_h = try parse_fixed_digits(t, pos + 1, 2)
        tz_m = try parse_fixed_digits(t, pos + 4, 2)
        return Err(ParseError.at(pos, "timezone offset out of range")) if tz_h > 23 || tz_m > 59
        tz_offset_i64 = tz_sign * (tz_h * 3600 + tz_m * 60)
        tz_name = t.slice(pos, len).to_string
      elsif rem == 5
        tz_h = try parse_fixed_digits(t, pos + 1, 2)
        tz_m = try parse_fixed_digits(t, pos + 3, 2)
        return Err(ParseError.at(pos, "timezone offset out of range")) if tz_h > 23 || tz_m > 59
        tz_offset_i64 = tz_sign * (tz_h * 3600 + tz_m * 60)
        off32_tmp: Int32 = tz_offset_i64
        tz_name = format_offset_name(off32_tmp)
      else
        return Err(ParseError.at(pos, "invalid ISO-8601 timezone offset"))
      end
    else
      return Err(ParseError.at(pos, "unexpected timezone marker"))
    end
  end

  off32: Int32 = tz_offset_i64
  Ok(DateTime.new(
    year: year,
    month: month,
    day: day,
    hour: hour,
    min: min,
    sec: sec,
    offset_secs: off32,
    tz_name: tz_name
  ))
end

def is_tz_name_byte?(b: UInt8) -> Bool
  (b >= 65_u8 && b <= 90_u8) ||
    (b >= 97_u8 && b <= 122_u8) ||
    (b >= 48_u8 && b <= 57_u8) ||
    b == 43_u8 || b == 45_u8 || b == 95_u8 || b == 47_u8
end

def dt_parse_pattern_impl(s: StrView, pattern: StrView) -> Result[DateTime, ParseError]
  slen = s.size
  plen = pattern.size
  si = 0
  pi = 0

  year = 1970
  month = 1
  day = 1
  hour = 0
  min = 0
  sec = 0
  offset_i64 = 0
  tz_name = ""
  has_offset = false

  while pi < plen
    pb = pattern.byte_at(pi)
    if pb == 37_u8 && pi + 1 < plen
      spec = pattern.byte_at(pi + 1)
      pi += 2
      if spec == 37_u8
        if si >= slen || s.byte_at(si) != 37_u8
          return Err(ParseError.at(si, "expected '%'"))
        end
        si += 1
      elsif spec == 89_u8
        # %Y (4 digits)
        year = try parse_fixed_digits(s, si, 4)
        si += 4
      elsif spec == 109_u8
        # %m (2 digits)
        month = try parse_fixed_digits(s, si, 2)
        si += 2
      elsif spec == 100_u8
        # %d (2 digits)
        day = try parse_fixed_digits(s, si, 2)
        si += 2
      elsif spec == 72_u8
        # %H (2 digits)
        hour = try parse_fixed_digits(s, si, 2)
        si += 2
      elsif spec == 77_u8
        # %M (2 digits)
        min = try parse_fixed_digits(s, si, 2)
        si += 2
      elsif spec == 83_u8
        # %S (2 digits)
        sec = try parse_fixed_digits(s, si, 2)
        si += 2
      elsif spec == 97_u8
        # %a (3-letter weekday)
        return Err(ParseError.at(si, "expected 3-letter weekday")) if si + 3 > slen
        w = parse_weekday_short(s.slice(si, si + 3))
        return Err(ParseError.at(si, "invalid weekday abbreviation")) if w < 0
        si += 3
      elsif spec == 98_u8
        # %b (3-letter month)
        return Err(ParseError.at(si, "expected 3-letter month")) if si + 3 > slen
        m = parse_month_short(s.slice(si, si + 3))
        return Err(ParseError.at(si, "invalid month abbreviation")) if m < 0
        month = m
        si += 3
      elsif spec == 122_u8
        # %z: Z, +HHMM, -HHMM, +HH:MM, -HH:MM
        return Err(ParseError.at(si, "expected timezone offset")) if si >= slen
        zb = s.byte_at(si)
        if zb == 90_u8 || zb == 122_u8
          offset_i64 = 0
          has_offset = true
          si += 1
        elsif zb == 43_u8 || zb == 45_u8
          sign = if zb == 43_u8 then 1 else -1 end
          if si + 6 <= slen && s.byte_at(si + 3) == 58_u8
            zh = try parse_fixed_digits(s, si + 1, 2)
            zm = try parse_fixed_digits(s, si + 4, 2)
            return Err(ParseError.at(si, "timezone offset out of range")) if zh > 23 || zm > 59
            offset_i64 = sign * (zh * 3600 + zm * 60)
            has_offset = true
            si += 6
          elsif si + 5 <= slen
            zh = try parse_fixed_digits(s, si + 1, 2)
            zm = try parse_fixed_digits(s, si + 3, 2)
            return Err(ParseError.at(si, "timezone offset out of range")) if zh > 23 || zm > 59
            offset_i64 = sign * (zh * 3600 + zm * 60)
            has_offset = true
            si += 5
          else
            return Err(ParseError.at(si, "invalid timezone offset"))
          end
        else
          return Err(ParseError.at(si, "expected 'Z', '+' or '-' for %z"))
        end
      elsif spec == 90_u8
        # %Z: timezone name
        start = si
        while si < slen && is_tz_name_byte?(s.byte_at(si))
          si += 1
        end
        return Err(ParseError.at(start, "expected timezone name for %Z")) if si == start
        tz_name = s.slice(start, si).to_string
      else
        return Err(ParseError.at(pi - 2, "unsupported format specifier"))
      end
    else
      if si >= slen || s.byte_at(si) != pb
        return Err(ParseError.at(si, "input does not match format literal"))
      end
      si += 1
      pi += 1
    end
  end

  if si != slen
    return Err(ParseError.at(si, "unexpected trailing input after formatted timestamp"))
  end

  try validate_ymd_hms(year, month, day, hour, min, sec)
  off32: Int32 = offset_i64
  final_tz = if !tz_name.empty?
    tz_name
  elsif has_offset
    format_offset_name(off32)
  else
    "UTC"
  end
  Ok(DateTime.new(
    year: year,
    month: month,
    day: day,
    hour: hour,
    min: min,
    sec: sec,
    offset_secs: off32,
    tz_name: final_tz
  ))
end

# ============================================================
# 6. DateTime (UTC + Explicit Offset & TimeZone Name)
# ============================================================

pub struct DateTime
  year: Int64
  month: Int64
  day: Int64
  hour: Int64
  min: Int64
  sec: Int64
  offset_secs: Int32
  tz_name: String

  invariant @month >= 1 && @month <= 12 && @day >= 1 && @day <= 31
  invariant @hour >= 0 && @hour <= 23 && @min >= 0 && @min <= 59 && @sec >= 0 && @sec <= 60
end

impl Equatable for DateTime
  pub def equals?(other: Self) -> Bool
    to_unix == other.to_unix
  end
end

impl Comparable for DateTime
  pub def compare(other: Self) -> Int64
    a = to_unix
    b = other.to_unix
    if a < b
      -1
    elsif a > b
      1
    else
      0
    end
  end
end

impl Printable for DateTime
  pub def to_s -> String
    to_iso8601
  end
end

impl DateTime
  pub def from_unix(secs: Int64) -> DateTime
    dt_from_unix_offset_impl(secs, 0_i32, "UTC")
  end

  pub def from_unix_offset(secs: Int64, offset_secs: Int32, tz_name: StrView) -> DateTime
    dt_from_unix_offset_impl(secs, offset_secs, tz_name)
  end

  pub def now_utc -> DateTime
    dt_from_unix_offset_impl(Clock.now_ms / 1000, 0_i32, "UTC")
  end

  pub def now_local -> DateTime
    now = Clock.now_ms / 1000
    off = trusted(reason: "dm_os_tz_offset_secs computes local UTC offset via localtime_r/gmtime_r") do
      dm_rt.time_rt_tz_offset_secs(now)
    end
    tzn = ""
    _ = trusted(reason: "dm_os_tz_name fills local timezone abbreviation via strftime(%Z)") do
      dm_rt.time_rt_tz_name(mut tzn, now)
    end
    dt_from_unix_offset_impl(now, off, tzn)
  end

  pub def parse(s: StrView, pattern: StrView) -> Result[DateTime, ParseError]
    dt_parse_pattern_impl(s, pattern)
  end

  pub def parse_iso8601(s: StrView) -> Result[DateTime, ParseError]
    dt_parse_iso8601_impl(s)
  end

  pub def to_unix -> Int64
    days = civil_days_from_ymd(@year, @month, @day)
    local_secs = days * 86400 + @hour * 3600 + @min * 60 + @sec
    local_secs - @offset_secs.to_i64
  end

  pub def to_utc -> DateTime
    dt_from_unix_offset_impl(to_unix, 0_i32, "UTC")
  end

  pub def to_offset(offset_secs: Int32, tz_name: StrView) -> DateTime
    dt_from_unix_offset_impl(to_unix, offset_secs, tz_name)
  end

  pub def add_secs(delta: Int64) -> DateTime
    dt_from_unix_offset_impl(to_unix + delta, @offset_secs, @tz_name)
  end

  # Local civil day of week: 0 = Sunday, 1 = Monday, ..., 6 = Saturday
  pub def weekday -> Int64
    days = civil_days_from_ymd(@year, @month, @day)
    w = (days + 4) % 7
    if w < 0 then w + 7 else w end
  end

  # Local civil 1-based day of year (1..=366)
  pub def day_of_year -> Int64
    d = civil_days_from_ymd(@year, @month, @day)
    jan1 = civil_days_from_ymd(@year, 1, 1)
    d - jan1 + 1
  end

  pub def weekday_name -> StrView = weekday_full_str(weekday)
  pub def weekday_short -> StrView = weekday_short_str(weekday)
  pub def month_name -> StrView = month_full_str(@month)
  pub def month_short -> StrView = month_short_str(@month)

  # Flexible strftime-like formatting: %Y, %m, %d, %H, %M, %S, %z, %Z, %a, %b, %%
  pub def format(pattern: StrView) -> String
    plen = pattern.size
    buf = String.with_capacity(plen + 24)
    i = 0
    while i < plen
      b = pattern.byte_at(i)
      if b == 37_u8 && i + 1 < plen
        spec = pattern.byte_at(i + 1)
        i += 2
        if spec == 37_u8
          buf.push_byte!(37_u8)
        elsif spec == 89_u8
          if @year < 0
            buf.push_byte!(45_u8)
          end
          push_4d!(mut buf, @year)
        elsif spec == 109_u8
          push_2d!(mut buf, @month)
        elsif spec == 100_u8
          push_2d!(mut buf, @day)
        elsif spec == 72_u8
          push_2d!(mut buf, @hour)
        elsif spec == 77_u8
          push_2d!(mut buf, @min)
        elsif spec == 83_u8
          push_2d!(mut buf, @sec)
        elsif spec == 122_u8
          push_offset_hhmm!(mut buf, @offset_secs, false)
        elsif spec == 90_u8
          if @tz_name.empty?
            buf << "UTC"
          else
            buf << @tz_name
          end
        elsif spec == 97_u8
          buf << weekday_short_str(weekday)
        elsif spec == 98_u8
          buf << month_short_str(@month)
        else
          buf.push_byte!(37_u8)
          buf.push_byte!(spec)
        end
      else
        buf.push_byte!(b)
        i += 1
      end
    end
    buf
  end

  pub def to_iso8601 -> String
    buf = String.with_capacity(28)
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
    if @offset_secs == 0_i32
      buf.push_byte!(90_u8)
    else
      push_offset_hhmm!(mut buf, @offset_secs, true)
    end
    buf
  end

  pub def to_rfc2822 -> String
    format("%a, %d %b %Y %H:%M:%S %z")
  end
end

pub def parse(s: StrView, pattern: StrView) -> Result[DateTime, ParseError]
  dt_parse_pattern_impl(s, pattern)
end

pub def parse_iso8601(s: StrView) -> Result[DateTime, ParseError]
  dt_parse_iso8601_impl(s)
end

# ============================================================
# 7. Pure RFC 8536 TZif v1/v2/v3/v4 TimeZone Parser
# ============================================================

def tz_be_u32(data: Bytes, off: Int64) -> Int64
  b0 = data.byte_at(off.to_size).to_i64
  b1 = data.byte_at((off + 1).to_size).to_i64
  b2 = data.byte_at((off + 2).to_size).to_i64
  b3 = data.byte_at((off + 3).to_size).to_i64
  (b0 << 24) | (b1 << 16) | (b2 << 8) | b3
end

def tz_be_i32(data: Bytes, off: Int64) -> Int32
  u = tz_be_u32(data, off)
  v = if u >= 2147483648 then u - 4294967296 else u end
  out: Int32 = v
  out
end

def tz_be_i64(data: Bytes, off: Int64) -> Int64
  acc: UInt64 = 0_u64
  i = 0
  while i < 8
    acc = (acc << 8_u64) | data.byte_at((off + i).to_size).to_u64
    i += 1
  end
  acc.to_i64
end

def tz_magic?(data: Bytes, off: Int64) -> Bool
  return false if off + 44 > data.size.to_i64
  data.byte_at(off.to_size) == 84_u8 &&
    data.byte_at((off + 1).to_size) == 90_u8 &&
    data.byte_at((off + 2).to_size) == 105_u8 &&
    data.byte_at((off + 3).to_size) == 102_u8
end

def tz_read_cstr_at(data: Bytes, base: Int64, charcnt: Int64, idx: Int64) -> String
  return "UTC" if idx < 0 || idx >= charcnt
  start = base + idx
  lim = base + charcnt
  p = start
  while p < lim && data.byte_at(p.to_size) != 0_u8
    p += 1
  end
  n = p - start
  return "UTC" if n <= 0
  sb = String.with_capacity(n)
  k = 0
  while k < n
    sb.push_byte!(data.byte_at((start + k).to_size))
    k += 1
  end
  sb
end

def tz_valid_iana_name?(name: StrView) -> Bool
  len = name.size
  return false if len == 0 || len > 128
  return false if name.byte_at(0) == 47_u8
  i = 0
  while i < len
    b = name.byte_at(i)
    return false if b == 0_u8 || b == 92_u8
    if b == 46_u8 && i + 1 < len && name.byte_at(i + 1) == 46_u8
      return false
    end
    i += 1
  end
  true
end

pub struct TimeZone
  name: String
  transitions: Array[Int64]
  type_indices: Array[UInt8]
  ut_offsets: Array[Int32]
  is_dst: Array[Bool]
  abbrevs: Array[String]
end

def tz_parse_block(name: StrView, data: Bytes, hdr_off: Int64, ts_width: Int64) -> Result[TimeZone, IoError]
  total_len = data.size.to_i64
  if !tz_magic?(data, hdr_off)
    return Err(IoError.invalid("invalid TZif header magic"))
  end

  isutcnt = tz_be_u32(data, hdr_off + 20)
  isstdcnt = tz_be_u32(data, hdr_off + 24)
  leapcnt = tz_be_u32(data, hdr_off + 28)
  timecnt = tz_be_u32(data, hdr_off + 32)
  typecnt = tz_be_u32(data, hdr_off + 36)
  charcnt = tz_be_u32(data, hdr_off + 40)

  if typecnt < 1 || typecnt > 256 || timecnt > 65536 || charcnt > 65536 || leapcnt > 4096
    return Err(IoError.invalid("TZif header counts out of range"))
  end

  leap_width = ts_width + 4
  body_start = hdr_off + 44
  needed = timecnt * (ts_width + 1) + typecnt * 6 + charcnt + leapcnt * leap_width + isstdcnt + isutcnt
  if body_start + needed > total_len
    return Err(IoError.unexpected_eof("truncated TZif data block"))
  end

  # 1. Transition timestamps
  transitions = Array[Int64].with_capacity(timecnt.to_u64)
  off = body_start
  i = 0
  while i < timecnt
    ts = if ts_width == 8
      tz_be_i64(data, off)
    else
      tz_be_i32(data, off).to_i64
    end
    transitions.push!(ts)
    off += ts_width
    i += 1
  end

  # 2. Transition type indices
  type_indices = Array[UInt8].with_capacity(timecnt.to_u64)
  i = 0
  while i < timecnt
    tidx = data.byte_at(off.to_size)
    if tidx.to_i64 >= typecnt
      return Err(IoError.invalid("TZif transition references out-of-range local time type"))
    end
    type_indices.push!(tidx)
    off += 1
    i += 1
  end

  # 3. Local time type records (ttinfo: 4B utoff + 1B dst + 1B abbr_idx)
  ttinfo_off = off
  abbr_base = ttinfo_off + typecnt * 6
  ut_offsets = Array[Int32].with_capacity(typecnt.to_u64)
  is_dst = Array[Bool].with_capacity(typecnt.to_u64)
  abbrevs = Array[String].with_capacity(typecnt.to_u64)

  i = 0
  while i < typecnt
    rec_off = ttinfo_off + i * 6
    ut = tz_be_i32(data, rec_off)
    dst = data.byte_at((rec_off + 4).to_size) != 0_u8
    aidx = data.byte_at((rec_off + 5).to_size).to_i64
    ut_offsets.push!(ut)
    is_dst.push!(dst)
    abbrevs.push!(tz_read_cstr_at(data, abbr_base, charcnt, aidx))
    i += 1
  end

  Ok(TimeZone.new(
    name: name.to_string,
    transitions: take transitions,
    type_indices: take type_indices,
    ut_offsets: take ut_offsets,
    is_dst: take is_dst,
    abbrevs: take abbrevs
  ))
end

def tz_from_bytes_impl(name: StrView, data: Bytes) -> Result[TimeZone, IoError]
  if !tz_magic?(data, 0)
    return Err(IoError.invalid("not a valid TZif file"))
  end
  ver = data.byte_at(4_u64)
  if ver == 0_u8
    # Version 1: 32-bit transition times
    tz_parse_block(name, data, 0, 4)
  elsif ver == 50_u8 || ver == 51_u8 || ver == 52_u8
    # Version 2 / 3 / 4: skip v1 block and parse 64-bit v2+ block
    isutcnt = tz_be_u32(data, 20)
    isstdcnt = tz_be_u32(data, 24)
    leapcnt = tz_be_u32(data, 28)
    timecnt = tz_be_u32(data, 32)
    typecnt = tz_be_u32(data, 36)
    charcnt = tz_be_u32(data, 40)
    v1_body = timecnt * 5 + typecnt * 6 + charcnt + leapcnt * 8 + isstdcnt + isutcnt
    hdr2 = 44 + v1_body
    tz_parse_block(name, data, hdr2, 8)
  else
    Err(IoError.unsupported("unsupported TZif version byte"))
  end
end

def tz_trim_trailing_sep(dir: StrView) -> StrView
  end_idx = dir.size
  while end_idx > 1 && (dir.byte_at(end_idx - 1) == 47_u8 || dir.byte_at(end_idx - 1) == 92_u8)
    end_idx -= 1
  end
  dir.slice(0, end_idx)
end

def tz_candidate_dirs -> Array[String]
  dirs = Array[String].new
  if Env.has?("TZDIR")
    env_dir = Env.get("TZDIR")
    if !env_dir.empty?
      dirs.push!(tz_trim_trailing_sep(env_dir).to_string)
    end
  end
  #[cfg(os = "macos")]
  dirs.push!("/var/db/timezone/zoneinfo")
  #[cfg(os = "macos")]
  dirs.push!("/usr/share/zoneinfo")
  #[cfg(os = "linux")]
  dirs.push!("/usr/share/zoneinfo")
  #[cfg(os = "linux")]
  dirs.push!("/usr/lib/zoneinfo")
  #[cfg(os = "linux")]
  dirs.push!("/etc/zoneinfo")
  #[cfg(os = "freebsd")]
  dirs.push!("/usr/share/zoneinfo")
  #[cfg(os = "freebsd")]
  dirs.push!("/usr/local/share/zoneinfo")
  #[cfg(windows)]
  if Env.has?("ProgramData")
    pd = Env.get("ProgramData")
    if !pd.empty?
      dirs.push!("#{tz_trim_trailing_sep(pd)}\\zoneinfo")
    end
  else
    dirs.push!("C:\\ProgramData\\zoneinfo")
  end
  #[cfg(windows)]
  dirs.push!("/usr/share/zoneinfo")
  #[cfg(not(any(os = "linux", os = "macos", os = "freebsd", windows)))]
  dirs.push!("/usr/share/zoneinfo")
  dirs
end

impl TimeZone
  pub def utc -> TimeZone
    offs = Array[Int32].with_capacity(1_u64)
    offs.push!(0_i32)
    dsts = Array[Bool].with_capacity(1_u64)
    dsts.push!(false)
    abbrs = Array[String].with_capacity(1_u64)
    abbrs.push!("UTC")
    TimeZone.new(
      name: "UTC",
      transitions: Array[Int64].new,
      type_indices: Array[UInt8].new,
      ut_offsets: take offs,
      is_dst: take dsts,
      abbrevs: take abbrs
    )
  end

  pub def from_bytes(name: StrView, data: Bytes) -> Result[TimeZone, IoError]
    tz_from_bytes_impl(name, data)
  end

  pub def load(iana_name: StrView) -> Result[TimeZone, IoError]
    if !tz_valid_iana_name?(iana_name)
      return Err(IoError.invalid("invalid IANA timezone name: #{iana_name}"))
    end
    dirs = tz_candidate_dirs
    n = dirs.size.to_int
    i = 0
    last_err = IoError.new_kind(IoErrorKind::NotFound, "zoneinfo not found for #{iana_name}")
    while i < n
      full_path = "#{dirs[i]}/#{iana_name}"
      res = fs.read_bytes(full_path)
      if res.ok?
        raw = res.unwrap
        return tz_from_bytes_impl(iana_name, raw.as_bytes)
      end
      last_err = res.unwrap_err
      i += 1
    end
    Err(last_err)
  end

  def type_idx_at(unix_secs: Int64) -> Int64
    ntypes = @ut_offsets.size.to_int
    return -1 if ntypes == 0
    ntrans = @transitions.size.to_int
    if ntrans == 0
      return 0
    end
    if unix_secs < @transitions[0]
      # RFC 8536: prior to first transition, use first standard-time entry (or 0)
      i = 0
      while i < ntypes
        return i if !@is_dst[i]
        i += 1
      end
      return 0
    end
    # Binary search for rightmost transition <= unix_secs
    lo = 0
    hi = ntrans - 1
    while lo < hi
      mid = lo + (hi - lo + 1) / 2
      if @transitions[mid] <= unix_secs
        lo = mid
      else
        hi = mid - 1
      end
    end
    tidx = @type_indices[lo].to_i64
    if tidx >= 0 && tidx < ntypes then tidx else 0 end
  end

  pub def offset_at(unix_secs: Int64) -> Int32
    idx = type_idx_at(unix_secs)
    if idx < 0 then 0_i32 else @ut_offsets[idx] end
  end

  pub def abbrev_at(unix_secs: Int64) -> String
    idx = type_idx_at(unix_secs)
    if idx < 0 then "UTC" else @abbrevs[idx].to_string end
  end

  pub def is_dst_at?(unix_secs: Int64) -> Bool
    idx = type_idx_at(unix_secs)
    if idx < 0 then false else @is_dst[idx] end
  end

  pub def to_local(unix_secs: Int64) -> DateTime
    dt_from_unix_offset_impl(unix_secs, offset_at(unix_secs), abbrev_at(unix_secs))
  end
end
