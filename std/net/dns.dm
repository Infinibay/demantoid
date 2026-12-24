# Demantoid Standard Library — DNS Resolution & RFC 1035 Wire-Format Codec
# Architecture:
#   - Thread-safe OS resolver via POSIX `getaddrinfo` (`lookup`, `lookup_first`)
#   - Pure RFC 1035 DNS wire codec (`DnsHeader`, `encode_name`, `decode_name`, `build_query`, `parse_header`)
#   - Unified `IoError` / `ParseError` from `std.error`

module StdNetDns

import std.prelude
import std.error

extern_spec("dm_rt")
  def dns_rt_lookup(mut out_ips: Array[String], host: StrView) -> Int32 as "dm_net_dns_lookup"
end

# ============================================================
# RFC 1035 DNS Constants
# ============================================================

pub const TYPE_A: UInt16 = 1_u16
pub const TYPE_NS: UInt16 = 2_u16
pub const TYPE_CNAME: UInt16 = 5_u16
pub const TYPE_MX: UInt16 = 15_u16
pub const TYPE_TXT: UInt16 = 16_u16
pub const TYPE_AAAA: UInt16 = 28_u16
pub const CLASS_IN: UInt16 = 1_u16

# ============================================================
# Formally Verified RFC 1035 DNS Label & Wire-Frame Bounds
# ============================================================

pub verified total def dns_label_len_valid?(len: Int64) -> res: Bool
  ensures res == (len >= 1 && len <= 63)

  len >= 1 && len <= 63
end

pub verified total def dns_name_len_valid?(len: Int64) -> res: Bool
  ensures res == (len >= 1 && len <= 253)

  len >= 1 && len <= 253
end

pub verified total def dns_header_in_bounds?(packet_len: Int64) -> res: Bool
  requires packet_len >= 0
  ensures  res == (packet_len >= 12)

  packet_len >= 12
end

# ============================================================
# OS Resolver (`getaddrinfo`)
# ============================================================

# Resolves a hostname (e.g. "localhost") to a deduplicated array of IPv4/IPv6 strings.
pub def lookup(host: StrView) -> Result[Array[String], IoError]
  if host.empty?
    return Err(IoError.invalid("dns.lookup: empty hostname"))
  end
  out = Array[String].new
  rc = trusted(reason: "dm_net_dns_lookup runs thread-safe POSIX getaddrinfo and populates out with IP strings") do
    dm_rt.dns_rt_lookup(mut out, host)
  end
  if rc != 0_i32
    return Err(IoError.new_kind(IoErrorKind::NotFound, "dns.lookup('#{host}') failed (gai_code=#{rc.to_i64})"))
  end
  Ok(out)
end

# Returns the first resolved IP address for `host`.
pub def lookup_first(host: StrView) -> Result[String, IoError]
  ips = try lookup(host)
  if ips.empty?
    return Err(IoError.new_kind(IoErrorKind::NotFound, "dns.lookup('#{host}') returned no addresses"))
  end
  Ok(ips[0].clone)
end

# ============================================================
# Pure RFC 1035 DNS Header & Wire-Format Codec
# ============================================================

pub struct DnsHeader
  id: UInt16
  flags: UInt16
  qdcount: UInt16
  ancount: UInt16
  nscount: UInt16
  arcount: UInt16
end

impl DnsHeader
  pub def is_response? -> Bool
    ((@flags.to_i64 >> 15) & 1) == 1
  end

  pub def opcode -> Int64
    (@flags.to_i64 >> 11) & 15
  end

  pub def truncated? -> Bool
    ((@flags.to_i64 >> 9) & 1) == 1
  end

  pub def recursion_desired? -> Bool
    ((@flags.to_i64 >> 8) & 1) == 1
  end

  pub def recursion_available? -> Bool
    ((@flags.to_i64 >> 7) & 1) == 1
  end

  pub def rcode -> Int64
    @flags.to_i64 & 15
  end
end

def push_u16_be!(mut out: Array[UInt8], v: UInt16)
  n = v.to_i64
  out.push!(((n >> 8) & 255).to_u8)
  out.push!((n & 255).to_u8)
end

def read_u16_be(pkt: Array[UInt8], off: Int64) -> UInt16
  hi = pkt[off].to_i64
  lo = pkt[off + 1].to_i64
  ((hi * 256) + lo).to_u16
end

# Encodes a domain name (e.g. "api.example.com") into RFC 1035 wire format.
pub def encode_name(name: StrView) -> Result[Array[UInt8], ParseError]
  trimmed = name.strip_suffix(".")
  nlen = trimmed.size
  if nlen < 1 || nlen > 253
    return Err(ParseError.at(0, "DNS name length must be 1..253 bytes"))
  end
  out = Array[UInt8].with_capacity((nlen + 2).to_size)
  pos = 0
  while pos < nlen
    rest = trimmed.slice(pos, nlen)
    dot = rest.find_char('.')
    lbl = if d = dot then rest.slice(0, d) else rest end
    llen = lbl.size
    if llen < 1 || llen > 63
      return Err(ParseError.at(pos, "DNS label length must be 1..63 bytes"))
    end
    out.push!(llen.to_u8)
    i = 0
    while i < llen
      out.push!(lbl.byte_at(i))
      i += 1
    end
    if d = dot
      pos = pos + d + 1
    else
      break
    end
  end
  out.push!(0_u8)
  Ok(out)
end

# Decodes an RFC 1035 wire-format DNS name (with compression pointers and loop guard).
pub def decode_name(pkt: Array[UInt8], start_offset: Int64) -> Result[(String, Int64), ParseError]
  plen = pkt.size.to_int
  if start_offset < 0 || start_offset >= plen
    return Err(ParseError.at(start_offset, "DNS name offset out of bounds"))
  end
  mut sb = String.with_capacity(64)
  pos = start_offset
  end_pos = start_offset
  jumped = false
  jumps = 0
  labels = 0
  wire_len = 0

  while true
    if pos >= plen
      return Err(ParseError.at(pos, "DNS name truncated"))
    end
    b = pkt[pos].to_i64
    if b == 0
      if !jumped
        end_pos = pos + 1
      end
      break
    end
    if (b & 0xC0) == 0xC0
      if pos + 1 >= plen
        return Err(ParseError.at(pos, "DNS compression pointer truncated"))
      end
      if !jumped
        end_pos = pos + 2
        jumped = true
      end
      b2 = pkt[pos + 1].to_i64
      ptr = ((b & 0x3F) * 256) + b2
      if ptr >= plen
        return Err(ParseError.at(pos, "DNS compression pointer out of bounds"))
      end
      jumps += 1
      if jumps > 16
        return Err(ParseError.at(pos, "DNS compression pointer loop detected"))
      end
      pos = ptr
      next
    end
    if b < 1 || b > 63
      return Err(ParseError.at(pos, "DNS invalid label length: #{b}"))
    end
    if pos + 1 + b > plen
      return Err(ParseError.at(pos, "DNS label exceeds packet bounds"))
    end
    wire_len += 1 + b
    if wire_len > 254
      return Err(ParseError.at(pos, "DNS name exceeds RFC 1035 255-byte wire limit"))
    end
    if labels > 0
      sb.push_byte!(46_u8)
    end
    i = 0
    while i < b
      sb.push_byte!(pkt[pos + 1 + i])
      i += 1
    end
    labels += 1
    pos = pos + 1 + b
  end

  Ok((sb, end_pos))
end

# Builds a complete RFC 1035 DNS query packet (12B header RD=1 + QNAME + QTYPE + QCLASS=IN).
pub def build_query(id: UInt16, name: StrView, qtype: UInt16) -> Result[Array[UInt8], ParseError]
  qname = try encode_name(name)
  qlen = qname.size.to_int
  out = Array[UInt8].with_capacity((12 + qlen + 4).to_size)
  push_u16_be!(mut out, id)
  push_u16_be!(mut out, 0x0100_u16)
  push_u16_be!(mut out, 1_u16)
  push_u16_be!(mut out, 0_u16)
  push_u16_be!(mut out, 0_u16)
  push_u16_be!(mut out, 0_u16)
  i = 0
  while i < qlen
    out.push!(qname[i])
    i += 1
  end
  push_u16_be!(mut out, qtype)
  push_u16_be!(mut out, CLASS_IN)
  Ok(out)
end

# Parses the 12-byte RFC 1035 DNS header.
pub def parse_header(pkt: Array[UInt8]) -> Result[DnsHeader, ParseError]
  plen = pkt.size.to_int
  if plen < 12
    return Err(ParseError.at(plen, "DNS packet too short for 12-byte header"))
  end
  Ok(DnsHeader.new(
    id: read_u16_be(pkt, 0),
    flags: read_u16_be(pkt, 2),
    qdcount: read_u16_be(pkt, 4),
    ancount: read_u16_be(pkt, 6),
    nscount: read_u16_be(pkt, 8),
    arcount: read_u16_be(pkt, 10)
  ))
end
