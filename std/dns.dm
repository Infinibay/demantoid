# Demantoid Standard Library — DNS Resolution & RFC 1035 Wire-Format Codec (Lean 4 Verified Bounds)

module StdDns

extern_spec("dm_rt")
  def dm_net_dns_lookup(mut out_ips: Array[String], host: Str) -> Int32
end

# ============================================================
# RFC 1035 DNS Constants
# ============================================================

pub const DNS_TYPE_A: UInt16 = 1_u16
pub const DNS_TYPE_NS: UInt16 = 2_u16
pub const DNS_TYPE_CNAME: UInt16 = 5_u16
pub const DNS_TYPE_MX: UInt16 = 15_u16
pub const DNS_TYPE_TXT: UInt16 = 16_u16
pub const DNS_TYPE_AAAA: UInt16 = 28_u16
pub const DNS_CLASS_IN: UInt16 = 1_u16

# ============================================================
# Verified RFC 1035 Label & Header Bounds (Lean 4)
# ============================================================

pub verified total def dns_valid_label_len?(len: Int64) -> res: Bool
  ensures res == (len >= 1 && len <= 63)

  len >= 1 && len <= 63
end

pub verified total def dns_valid_name_len?(len: Int64) -> res: Bool
  ensures res == (len >= 1 && len <= 253)

  len >= 1 && len <= 253
end

pub verified total def dns_valid_header_len?(len: Int64) -> res: Bool
  ensures res == (len >= 12)

  len >= 12
end

pub verified total def dns_valid_qr?(qr: Int64) -> res: Bool
  ensures res == (qr == 0 || qr == 1)

  qr == 0 || qr == 1
end

# ============================================================
# OS Resolver (`getaddrinfo`)
# ============================================================

# Resuelve un hostname (ej. "localhost") a un arreglo de IPs deduplicadas (IPv4/IPv6)
pub def dns_lookup(host: Str) -> Result[Array[String], String]
  if host.empty?
    return Err("dns_lookup: empty hostname")
  end
  out = Array[String].new
  rc = trusted(reason: "dm_net_dns_lookup runs thread-safe POSIX getaddrinfo and populates out with IP strings") do
    dm_rt.dm_net_dns_lookup(mut out, host)
  end
  if rc != 0_i32
    return Err("dns_lookup('#{host}') failed (code=#{rc.to_i64})")
  end
  Ok(out)
end

# Devuelve la primera dirección IP resuelta para `host`
pub def dns_lookup_first(host: Str) -> Result[String, String]
  ips = try dns_lookup(host)
  if ips.empty?
    return Err("dns_lookup('#{host}') returned no addresses")
  end
  Ok(ips[0].to_string)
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

def dns_push_u16_be!(mut out: Array[UInt8], v: UInt16)
  n = v.to_i64
  out.push!(((n >> 8) & 255).to_u8)
  out.push!((n & 255).to_u8)
end

def dns_read_u16_be(pkt: Array[UInt8], off: Int64) -> UInt16
  hi = pkt[off].to_i64
  lo = pkt[off + 1].to_i64
  ((hi * 256) + lo).to_u16
end

# Codifica un nombre de dominio (ej. "api.example.com") en formato wire RFC 1035
pub def dns_encode_name(name: Str) -> Result[Array[UInt8], String]
  trimmed = name.strip_suffix(".")
  nlen = trimmed.size.to_int
  if !dns_valid_name_len?(nlen)
    return Err("DNS name length must be 1..253 bytes")
  end
  out = Array[UInt8].with_capacity((nlen + 2).to_size)
  pos = 0
  while pos < nlen
    rest = trimmed.slice(pos, nlen)
    dot = rest.index_of('.')
    lbl = if dot < 0 then rest else rest.slice(0, dot) end
    llen = lbl.size.to_int
    if !dns_valid_label_len?(llen)
      return Err("DNS label length must be 1..63 bytes")
    end
    out.push!(llen.to_u8)
    i = 0
    while i < llen
      out.push!(lbl.byte_at(i))
      i += 1
    end
    break if dot < 0
    pos = pos + dot + 1
  end
  out.push!(0_u8)
  Ok(out)
end

# Decodifica un nombre DNS wire-format (con soporte de punteros de compresión RFC 1035 y guardia contra bucles)
pub def dns_decode_name(pkt: Array[UInt8], start_offset: Int64) -> Result[(String, Int64), String]
  plen = pkt.size.to_int
  if start_offset < 0 || start_offset >= plen
    return Err("DNS name offset out of bounds")
  end
  sb = StringBuf.with_capacity(64)
  pos = start_offset
  end_pos = start_offset
  jumped = false
  jumps = 0
  labels = 0

  while true
    if pos >= plen
      return Err("DNS name truncated")
    end
    b = pkt[pos].to_i64
    if b == 0
      if !jumped
        end_pos = pos + 1
      end
      break
    end
    if (b & 0xC0) == 0xC0
      # Compression pointer
      if pos + 1 >= plen
        return Err("DNS compression pointer truncated")
      end
      if !jumped
        end_pos = pos + 2
        jumped = true
      end
      b2 = pkt[pos + 1].to_i64
      ptr = ((b & 0x3F) * 256) + b2
      if ptr >= plen
        return Err("DNS compression pointer out of bounds")
      end
      jumps += 1
      if jumps > 16
        return Err("DNS compression pointer loop detected")
      end
      pos = ptr
      next
    end
    if !dns_valid_label_len?(b)
      return Err("DNS invalid label length: #{b}")
    end
    if pos + 1 + b > plen
      return Err("DNS label exceeds packet bounds")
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

  Ok((sb.freeze, end_pos))
end

# Construye una consulta DNS RFC 1035 completa (encabezado 12B RD=1 + QNAME + QTYPE + QCLASS=IN)
pub def dns_build_query(id: UInt16, name: Str, qtype: UInt16) -> Result[Array[UInt8], String]
  qname = try dns_encode_name(name)
  qlen = qname.size.to_int
  out = Array[UInt8].with_capacity((12 + qlen + 4).to_size)
  # Header: ID, Flags=0x0100 (Standard Query, RD=1), QDCOUNT=1, AN/NS/AR=0
  dns_push_u16_be!(mut out, id)
  dns_push_u16_be!(mut out, 0x0100_u16)
  dns_push_u16_be!(mut out, 1_u16)
  dns_push_u16_be!(mut out, 0_u16)
  dns_push_u16_be!(mut out, 0_u16)
  dns_push_u16_be!(mut out, 0_u16)
  # QNAME
  i = 0
  while i < qlen
    out.push!(qname[i])
    i += 1
  end
  # QTYPE + QCLASS (IN = 1)
  dns_push_u16_be!(mut out, qtype)
  dns_push_u16_be!(mut out, DNS_CLASS_IN)
  Ok(out)
end

# Parsea los 12 bytes del encabezado DNS RFC 1035
pub def dns_parse_header(pkt: Array[UInt8]) -> Result[DnsHeader, String]
  plen = pkt.size.to_int
  if !dns_valid_header_len?(plen)
    return Err("DNS packet too short for 12-byte header")
  end
  Ok(DnsHeader.new(
      id: dns_read_u16_be(pkt, 0),
      flags: dns_read_u16_be(pkt, 2),
      qdcount: dns_read_u16_be(pkt, 4),
      ancount: dns_read_u16_be(pkt, 6),
      nscount: dns_read_u16_be(pkt, 8),
      arcount: dns_read_u16_be(pkt, 10)
  ))
end
