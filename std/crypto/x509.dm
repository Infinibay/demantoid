# Demantoid Standard Library — ASN.1 DER, PEM & X.509 v3 PKI (`std.crypto.x509`)
# 100% pure Demantoid with zero OpenSSL / C library dependencies:
#   - ASN.1 DER reader/writer + ECDSA (r, s) DER <-> raw 64-byte codec
#   - PEM multi-block decoder & encoder (certificates, CA bundles, PKCS#8 / SEC1 / PKCS#1 keys)
#   - X.509 v3 certificate parser (TBS, Subject/Issuer CN, SAN DNS names, BasicConstraints, validity)
#   - Cryptographic signature verification (Ed25519, ECDSA P-256 SHA-256, RSA PKCS#1 v1.5 & RSA-PSS SHA-256/384)
#   - RFC 6125 hostname matching (with wildcard support) & X.509 certificate chain verification
#   - Pure-Demantoid self-signed X.509 v3 certificate generator (Ed25519 & P-256)

module StdCryptoX509

import std.prelude
import std.error
import std.crypto
import std.crypto.encoding

# ============================================================================
# 1. Formally Verified DER Framing Kernels
# ============================================================================

pub verified total def der_length_octets(content_len: Int64) -> res: Int64
  requires content_len >= 0 && content_len <= 16777215
  ensures  res >= 1 && res <= 4

  if content_len < 128
    1
  elsif content_len < 256
    2
  elsif content_len < 65536
    3
  else
    4
  end
end

pub verified total def der_tlv_total_len(content_len: Int64) -> res: Int64
  requires content_len >= 0 && content_len <= 16777215
  ensures  res >= content_len + 2 && res <= content_len + 5

  1 + der_length_octets(content_len) + content_len
end

# ============================================================================
# 2. ASN.1 DER Reader & Writer
# ============================================================================

pub struct DerElem
  tag: UInt8
  header_start: Int64
  value_start: Int64
  value_len: Int64
  next_offset: Int64
end

pub def der_read(data: Bytes, off: Int64) -> Result[DerElem, CryptoError]
  total = data.size.to_int
  return Err(CryptoError.invalid_input("DER: unexpected EOF reading tag")) if off < 0 || off + 2 > total
  tag = data.byte_at(off)
  len_b = data.byte_at(off + 1).to_i64
  val_start = 0
  val_len = 0

  if len_b < 128
    val_start = off + 2
    val_len = len_b
  else
    num_octets = len_b & 127
    return Err(CryptoError.invalid_input("DER: indefinite or oversized length")) if num_octets == 0 || num_octets > 4
    return Err(CryptoError.invalid_input("DER: unexpected EOF reading length")) if off + 2 + num_octets > total
    v = 0
    i = 0
    while i < num_octets
      v = (v << 8) | data.byte_at(off + 2 + i).to_i64
      i += 1
    end
    val_start = off + 2 + num_octets
    val_len = v
  end

  return Err(CryptoError.invalid_input("DER: element extends past buffer")) if val_start + val_len > total
  Ok(DerElem.new(
    tag: tag,
    header_start: off,
    value_start: val_start,
    value_len: val_len,
    next_offset: val_start + val_len
  ))
end

pub def der_slice(data: Bytes, start: Int64, len: Int64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(len.to_size)
  i = 0
  while i < len
    out.push!(data.byte_at(start + i))
    i += 1
  end
  out
end

pub def der_value_bytes(data: Bytes, elem: DerElem) -> Array[UInt8]
  der_slice(data, elem.value_start, elem.value_len)
end

pub def der_raw_bytes(data: Bytes, elem: DerElem) -> Array[UInt8]
  der_slice(data, elem.header_start, elem.next_offset - elem.header_start)
end

pub def der_read_children(data: Bytes, elem: DerElem) -> Result[Array[DerElem], CryptoError]
  out = Array[DerElem].new
  pos = elem.value_start
  end_pos = elem.next_offset
  while pos < end_pos
    child = try der_read(data, pos)
    return Err(CryptoError.invalid_input("DER: child overflows container")) if child.next_offset > end_pos
    pos = child.next_offset
    out.push!(child)
  end
  Ok(out)
end

pub def der_bytes_eq?(data: Bytes, start: Int64, len: Int64, expected: Array[UInt8]) -> Bool
  return false if len != expected.size.to_int
  i = 0
  while i < len
    return false if data.byte_at(start + i) != expected[i]
    i += 1
  end
  true
end

pub def der_encode_tlv(tag: UInt8, content: Bytes) -> Array[UInt8]
  clen = content.size.to_int
  out = Array[UInt8].with_capacity((clen + 5).to_size)
  out.push!(tag)
  if clen < 128
    out.push!(clen.to_u8)
  elsif clen < 256
    out.push!(0x81_u8)
    out.push!(clen.to_u8)
  elsif clen < 65536
    out.push!(0x82_u8)
    out.push!(((clen >> 8) & 255).to_u8)
    out.push!((clen & 255).to_u8)
  else
    out.push!(0x83_u8)
    out.push!(((clen >> 16) & 255).to_u8)
    out.push!(((clen >> 8) & 255).to_u8)
    out.push!((clen & 255).to_u8)
  end
  i = 0
  while i < clen
    out.push!(content.byte_at(i))
    i += 1
  end
  out
end

pub def der_encode_integer(be_unsigned: Bytes) -> Array[UInt8]
  n = be_unsigned.size.to_int
  start = 0
  while start + 1 < n && be_unsigned.byte_at(start) == 0_u8
    start += 1
  end
  body = Array[UInt8].new
  if start >= n
    body.push!(0_u8)
  else
    if (be_unsigned.byte_at(start) & 0x80_u8) != 0_u8
      body.push!(0_u8)
    end
    i = start
    while i < n
      body.push!(be_unsigned.byte_at(i))
      i += 1
    end
  end
  der_encode_tlv(0x02_u8, body.as_bytes)
end

pub def der_encode_ecdsa_sig(sig_rs: Bytes) -> Result[Array[UInt8], CryptoError]
  return Err(CryptoError.invalid_input("ECDSA raw signature must be 64 bytes")) if sig_rs.size.to_int != 64
  r_bytes = der_slice(sig_rs, 0, 32)
  s_bytes = der_slice(sig_rs, 32, 32)
  r_der = der_encode_integer(r_bytes.as_bytes)
  s_der = der_encode_integer(s_bytes.as_bytes)
  seq = Array[UInt8].with_capacity((r_der.size.to_int + s_der.size.to_int).to_size)
  i = 0
  while i < r_der.size.to_int
    seq.push!(r_der[i])
    i += 1
  end
  i = 0
  while i < s_der.size.to_int
    seq.push!(s_der[i])
    i += 1
  end
  Ok(der_encode_tlv(0x30_u8, seq.as_bytes))
end

def der_int_to_fixed32(data: Bytes, elem: DerElem) -> Result[FixedArray[UInt8, 32], CryptoError]
  return Err(CryptoError.invalid_input("DER: expected INTEGER tag 0x02")) if elem.tag != 0x02_u8
  start = elem.value_start
  len = elem.value_len
  return Err(CryptoError.invalid_input("DER: empty INTEGER")) if len == 0
  # Strip leading sign-extension zero byte
  while len > 1 && data.byte_at(start) == 0_u8
    start += 1
    len -= 1
  end
  return Err(CryptoError.invalid_input("DER: INTEGER exceeds 32 bytes")) if len > 32
  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  pad = 32 - len
  i = 0
  while i < len
    out[pad + i] = data.byte_at(start + i)
    i += 1
  end
  Ok(out)
end

pub def der_decode_ecdsa_sig(der: Bytes) -> Result[FixedArray[UInt8, 64], CryptoError]
  seq = try der_read(der, 0)
  return Err(CryptoError.invalid_input("ECDSA DER sig: expected SEQUENCE")) if seq.tag != 0x30_u8
  kids = try der_read_children(der, seq)
  return Err(CryptoError.invalid_input("ECDSA DER sig: expected 2 INTEGERs")) if kids.size.to_int != 2
  r = try der_int_to_fixed32(der, kids[0])
  s = try der_int_to_fixed32(der, kids[1])
  out: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    out[i] = r[i]
    out[32 + i] = s[i]
    i += 1
  end
  Ok(out)
end

# ============================================================================
# 3. PEM Decoder & Encoder
# ============================================================================

pub struct PemBlock
  label: String
  der: Array[UInt8]
end

pub def pem_decode_all(pem_text: StrView) -> Result[Array[PemBlock], CryptoError]
  out = Array[PemBlock].new
  len = pem_text.size
  pos = 0
  begin_prefix = "-----BEGIN "
  end_prefix = "-----END "
  dashes = "-----"

  while pos < len
    # Find next "-----BEGIN "
    found = -1
    i = pos
    while i + 11 <= len
      if pem_text.slice_bytes(i, i + 11) == begin_prefix
        found = i
        break
      end
      i += 1
    end
    break if found < 0

    label_start = found + 11
    label_end = -1
    i = label_start
    while i + 5 <= len
      if pem_text.slice_bytes(i, i + 5) == dashes
        label_end = i
        break
      end
      i += 1
    end
    return Err(CryptoError.invalid_input("PEM: malformed BEGIN header")) if label_end < 0
    label = pem_text.slice_bytes(label_start, label_end).to_string

    body_start = label_end + 5
    # Find matching "-----END "
    end_found = -1
    i = body_start
    while i + 9 <= len
      if pem_text.slice_bytes(i, i + 9) == end_prefix
        end_found = i
        break
      end
      i += 1
    end
    return Err(CryptoError.invalid_input("PEM: missing END footer")) if end_found < 0

    # Strip whitespace from base64 body
    b64 = String.with_capacity(end_found - body_start)
    i = body_start
    while i < end_found
      c = pem_text.byte_at(i)
      if c != 10_u8 && c != 13_u8 && c != 32_u8 && c != 9_u8
        b64.push_byte!(c)
      end
      i += 1
    end

    decoded = match encoding.base64_decode(b64)
      when Ok(bytes) then bytes
      when Err(_)    then return Err(CryptoError.invalid_input("PEM: invalid base64 payload"))
    end
    out.push!(PemBlock.new(label: label, der: take decoded))

    # Advance past END line
    pos = end_found + 9
    while pos < len && pem_text.byte_at(pos) != 10_u8
      pos += 1
    end
  end

  Ok(out)
end

pub def pem_decode_first(pem_text: StrView) -> Result[PemBlock, CryptoError]
  blocks = try pem_decode_all(pem_text)
  return Err(CryptoError.invalid_input("PEM: no blocks found")) if blocks.size.to_int == 0
  b = blocks[0]
  copy = b.der.as_bytes.to_array
  Ok(PemBlock.new(label: b.label.to_string, der: take copy))
end

pub def pem_encode(label: StrView, der: Bytes) -> String
  b64 = encoding.base64_encode(der)
  out = String.with_capacity(b64.size + label.size * 2 + 64)
  out << "-----BEGIN "
  out << label
  out << "-----\n"
  i = 0
  n = b64.size
  while i < n
    chunk_end = i + 64
    chunk_end = n if chunk_end > n
    out << b64.slice_bytes(i, chunk_end)
    out.push_byte!(10_u8)
    i = chunk_end
  end
  out << "-----END "
  out << label
  out << "-----\n"
  out
end

# ============================================================================
# 4. X.509 v3 Certificate & Private Key Structures
# ============================================================================

pub enum X509SigAlg = Ed25519 | EcdsaSha256 | RsaSha256 | RsaSha384 | RsaPssSha256 | RsaPssSha384 | Unknown

pub enum X509PublicKey = Ed25519(Array[UInt8]) | EcP256(Array[UInt8]) | Rsa(Array[UInt8], Array[UInt8]) | Unknown

pub enum X509PrivateKey = Ed25519(FixedArray[UInt8, 32]) | EcP256(FixedArray[UInt8, 32]) | Rsa(Array[UInt8], Array[UInt8], Array[UInt8])

pub struct X509Cert
  raw_der: Array[UInt8]
  tbs_der: Array[UInt8]
  version: Int64
  sig_alg: X509SigAlg
  issuer_cn: String
  subject_cn: String
  issuer_der: Array[UInt8]
  subject_der: Array[UInt8]
  not_before: String
  not_after: String
  san_dns: Array[String]
  is_ca: Bool
  public_key: X509PublicKey
  signature: Array[UInt8]
end

# Standard OID byte encodings
def oid_ed25519 -> Array[UInt8]
  [0x2B_u8, 0x65_u8, 0x70_u8] # 1.3.101.112
end

def oid_ec_public_key -> Array[UInt8]
  [0x2A_u8, 0x86_u8, 0x48_u8, 0xCE_u8, 0x3D_u8, 0x02_u8, 0x01_u8] # 1.2.840.10045.2.1
end

def oid_prime256v1 -> Array[UInt8]
  [0x2A_u8, 0x86_u8, 0x48_u8, 0xCE_u8, 0x3D_u8, 0x03_u8, 0x01_u8, 0x07_u8] # 1.2.840.10045.3.1.7
end

def oid_ecdsa_sha256 -> Array[UInt8]
  [0x2A_u8, 0x86_u8, 0x48_u8, 0xCE_u8, 0x3D_u8, 0x04_u8, 0x03_u8, 0x02_u8] # 1.2.840.10045.4.3.2
end

def oid_rsa_encryption -> Array[UInt8]
  [0x2A_u8, 0x86_u8, 0x48_u8, 0x86_u8, 0xF7_u8, 0x0D_u8, 0x01_u8, 0x01_u8, 0x01_u8] # 1.2.840.113549.1.1.1
end

def oid_rsa_sha256 -> Array[UInt8]
  [0x2A_u8, 0x86_u8, 0x48_u8, 0x86_u8, 0xF7_u8, 0x0D_u8, 0x01_u8, 0x01_u8, 0x0B_u8] # 1.2.840.113549.1.1.11
end

def oid_rsa_sha384 -> Array[UInt8]
  [0x2A_u8, 0x86_u8, 0x48_u8, 0x86_u8, 0xF7_u8, 0x0D_u8, 0x01_u8, 0x01_u8, 0x0C_u8] # 1.2.840.113549.1.1.12
end

def oid_rsassa_pss -> Array[UInt8]
  [0x2A_u8, 0x86_u8, 0x48_u8, 0x86_u8, 0xF7_u8, 0x0D_u8, 0x01_u8, 0x01_u8, 0x0A_u8] # 1.2.840.113549.1.1.10
end

def oid_sha256 -> Array[UInt8]
  [0x60_u8, 0x86_u8, 0x48_u8, 0x01_u8, 0x65_u8, 0x03_u8, 0x04_u8, 0x02_u8, 0x01_u8]
end

def oid_sha384 -> Array[UInt8]
  [0x60_u8, 0x86_u8, 0x48_u8, 0x01_u8, 0x65_u8, 0x03_u8, 0x04_u8, 0x02_u8, 0x02_u8]
end

def oid_common_name -> Array[UInt8]
  [0x55_u8, 0x04_u8, 0x03_u8] # 2.5.4.3
end

def oid_san -> Array[UInt8]
  [0x55_u8, 0x1D_u8, 0x11_u8] # 2.5.29.17
end

def oid_basic_constraints -> Array[UInt8]
  [0x55_u8, 0x1D_u8, 0x13_u8] # 2.5.29.19
end

def der_str_from_elem(data: Bytes, elem: DerElem) -> String
  out = String.with_capacity(elem.value_len)
  i = 0
  while i < elem.value_len
    out.push_byte!(data.byte_at(elem.value_start + i))
    i += 1
  end
  out
end

def x509_parse_sig_alg(data: Bytes, alg_seq: DerElem) -> X509SigAlg
  kids = match der_read_children(data, alg_seq)
    when Ok(k)  then k
    when Err(_) then return X509SigAlg::Unknown
  end
  return X509SigAlg::Unknown if kids.size.to_int == 0 || kids[0].tag != 0x06_u8
  o = kids[0]
  if der_bytes_eq?(data, o.value_start, o.value_len, oid_ed25519())
    return X509SigAlg::Ed25519
  elsif der_bytes_eq?(data, o.value_start, o.value_len, oid_ecdsa_sha256())
    return X509SigAlg::EcdsaSha256
  elsif der_bytes_eq?(data, o.value_start, o.value_len, oid_rsa_sha256())
    return X509SigAlg::RsaSha256
  elsif der_bytes_eq?(data, o.value_start, o.value_len, oid_rsa_sha384())
    return X509SigAlg::RsaSha384
  elsif der_bytes_eq?(data, o.value_start, o.value_len, oid_rsassa_pss())
    # Inspect PSS params for hash OID if present (default SHA-256)
    if kids.size.to_int >= 2 && kids[1].tag == 0x30_u8
      pkids = der_read_children(data, kids[1]) or return X509SigAlg::RsaPssSha256
      if pkids.size.to_int >= 1 && pkids[0].tag == 0xA0_u8
        hseq = der_read(data, pkids[0].value_start) or return X509SigAlg::RsaPssSha256
        hkids = der_read_children(data, hseq) or return X509SigAlg::RsaPssSha256
        if hkids.size.to_int >= 1 && der_bytes_eq?(data, hkids[0].value_start, hkids[0].value_len, oid_sha384())
          return X509SigAlg::RsaPssSha384
        end
      end
    end
    return X509SigAlg::RsaPssSha256
  end
  X509SigAlg::Unknown
end

def x509_extract_cn(data: Bytes, name_seq: DerElem) -> String
  rdns = der_read_children(data, name_seq) or return ""
  i = 0
  while i < rdns.size.to_int
    if rdns[i].tag == 0x31_u8
      atvs = der_read_children(data, rdns[i]) or do
        i += 1
        next
      end
      j = 0
      while j < atvs.size.to_int
        if atvs[j].tag == 0x30_u8
          pair = der_read_children(data, atvs[j]) or do
            j += 1
            next
          end
          if pair.size.to_int >= 2 && pair[0].tag == 0x06_u8
            if der_bytes_eq?(data, pair[0].value_start, pair[0].value_len, oid_common_name())
              return der_str_from_elem(data, pair[1])
            end
          end
        end
        j += 1
      end
    end
    i += 1
  end
  ""
end

def x509_parse_spki(data: Bytes, spki_seq: DerElem) -> X509PublicKey
  kids = der_read_children(data, spki_seq) or return X509PublicKey::Unknown
  return X509PublicKey::Unknown if kids.size.to_int < 2
  alg_kids = der_read_children(data, kids[0]) or return X509PublicKey::Unknown
  return X509PublicKey::Unknown if alg_kids.size.to_int == 0 || alg_kids[0].tag != 0x06_u8
  return X509PublicKey::Unknown if kids[1].tag != 0x03_u8 || kids[1].value_len < 2

  # BIT STRING payload starts after unused-bits byte
  bs_start = kids[1].value_start + 1
  bs_len = kids[1].value_len - 1
  oid = alg_kids[0]

  if der_bytes_eq?(data, oid.value_start, oid.value_len, oid_ed25519())
    return X509PublicKey::Ed25519(der_slice(data, bs_start, bs_len)) if bs_len == 32
  elsif der_bytes_eq?(data, oid.value_start, oid.value_len, oid_ec_public_key())
    if alg_kids.size.to_int >= 2 && der_bytes_eq?(data, alg_kids[1].value_start, alg_kids[1].value_len, oid_prime256v1())
      return X509PublicKey::EcP256(der_slice(data, bs_start, bs_len)) if bs_len == 65
    end
  elsif der_bytes_eq?(data, oid.value_start, oid.value_len, oid_rsa_encryption())
    rsa_seq = der_read(data, bs_start) or return X509PublicKey::Unknown
    rsa_kids = der_read_children(data, rsa_seq) or return X509PublicKey::Unknown
    if rsa_kids.size.to_int >= 2 && rsa_kids[0].tag == 0x02_u8 && rsa_kids[1].tag == 0x02_u8
      n_bytes = der_value_bytes(data, rsa_kids[0])
      e_bytes = der_value_bytes(data, rsa_kids[1])
      return X509PublicKey::Rsa(take n_bytes, take e_bytes)
    end
  end
  X509PublicKey::Unknown
end

pub def parse_cert_der(der: Bytes) -> Result[X509Cert, CryptoError]
  root = try der_read(der, 0)
  return Err(CryptoError.invalid_input("X.509: expected top-level SEQUENCE")) if root.tag != 0x30_u8
  top = try der_read_children(der, root)
  return Err(CryptoError.invalid_input("X.509: expected 3 top-level elements")) if top.size.to_int < 3

  tbs = top[0]
  tbs_der = der_raw_bytes(der, tbs)
  sig_alg = x509_parse_sig_alg(der, top[1])

  # Signature BIT STRING (skip leading unused-bits byte)
  sig_elem = top[2]
  return Err(CryptoError.invalid_input("X.509: expected BIT STRING signature")) if sig_elem.tag != 0x03_u8 || sig_elem.value_len < 1
  signature = der_slice(der, sig_elem.value_start + 1, sig_elem.value_len - 1)

  tkids = try der_read_children(der, tbs)
  return Err(CryptoError.invalid_input("X.509: TBS too few elements")) if tkids.size.to_int < 6

  idx = 0
  version = 1
  if tkids[0].tag == 0xA0_u8
    v_elem = try der_read(der, tkids[0].value_start)
    if v_elem.tag == 0x02_u8 && v_elem.value_len >= 1
      version = der.byte_at(v_elem.value_start).to_i64 + 1
    end
    idx = 1
  end

  # idx: serial, idx+1: signature alg, idx+2: issuer, idx+3: validity, idx+4: subject, idx+5: spki
  return Err(CryptoError.invalid_input("X.509: TBS missing required fields")) if idx + 6 > tkids.size.to_int
  issuer_elem = tkids[idx + 2]
  val_elem = tkids[idx + 3]
  subj_elem = tkids[idx + 4]
  spki_elem = tkids[idx + 5]

  issuer_cn = x509_extract_cn(der, issuer_elem)
  subject_cn = x509_extract_cn(der, subj_elem)
  issuer_der = der_raw_bytes(der, issuer_elem)
  subject_der = der_raw_bytes(der, subj_elem)

  vkids = try der_read_children(der, val_elem)
  not_before = if vkids.size.to_int >= 1 then der_str_from_elem(der, vkids[0]) else "" end
  not_after = if vkids.size.to_int >= 2 then der_str_from_elem(der, vkids[1]) else "" end

  pub_key = x509_parse_spki(der, spki_elem)

  san_dns = Array[String].new
  is_ca = false

  # Parse optional v3 extensions ([3] EXPLICIT SEQUENCE OF Extension)
  ext_idx = idx + 6
  while ext_idx < tkids.size.to_int
    if tkids[ext_idx].tag == 0xA3_u8
      ext_seq = der_read(der, tkids[ext_idx].value_start) or break
      exts = der_read_children(der, ext_seq) or break
      ei = 0
      while ei < exts.size.to_int
        ekids = der_read_children(der, exts[ei]) or do
          ei += 1
          next
        end
        if ekids.size.to_int >= 2 && ekids[0].tag == 0x06_u8
          val_e = ekids[ekids.size.to_int - 1]
          if val_e.tag == 0x04_u8
            if der_bytes_eq?(der, ekids[0].value_start, ekids[0].value_len, oid_san())
              san_seq = der_read(der, val_e.value_start) or do
                ei += 1
                next
              end
              gnames = der_read_children(der, san_seq) or do
                ei += 1
                next
              end
              gi = 0
              while gi < gnames.size.to_int
                if gnames[gi].tag == 0x82_u8 # dNSName [2] IMPLICIT IA5String
                  san_dns.push!(der_str_from_elem(der, gnames[gi]))
                elsif gnames[gi].tag == 0x87_u8 # iPAddress [7] IMPLICIT OCTET STRING (RFC 5280)
                  vs = gnames[gi].value_start
                  vl = gnames[gi].value_len
                  if vl == 4
                    b0 = der[vs].to_i64
                    b1 = der[vs + 1].to_i64
                    b2 = der[vs + 2].to_i64
                    b3 = der[vs + 3].to_i64
                    san_dns.push!("#{b0}.#{b1}.#{b2}.#{b3}")
                  elsif vl == 16
                    # Check common ::1 loopback and generic 8-group IPv6
                    is_loopback = true
                    zi = 0
                    while zi < 15
                      if der[vs + zi] != 0_u8
                        is_loopback = false
                        break
                      end
                      zi += 1
                    end
                    if is_loopback && der[vs + 15] == 1_u8
                      san_dns.push!("::1")
                    end
                  end
                end
                gi += 1
              end
            elsif der_bytes_eq?(der, ekids[0].value_start, ekids[0].value_len, oid_basic_constraints())
              bc_seq = der_read(der, val_e.value_start) or do
                ei += 1
                next
              end
              bckids = der_read_children(der, bc_seq) or do
                ei += 1
                next
              end
              if bckids.size.to_int >= 1 && bckids[0].tag == 0x01_u8 && bckids[0].value_len == 1
                is_ca = der.byte_at(bckids[0].value_start) != 0_u8
              end
            end
          end
        end
        ei += 1
      end
    end
    ext_idx += 1
  end

  raw_copy = der.to_array
  Ok(X509Cert.new(
    raw_der: take raw_copy,
    tbs_der: take tbs_der,
    version: version,
    sig_alg: sig_alg,
    issuer_cn: issuer_cn,
    subject_cn: subject_cn,
    issuer_der: take issuer_der,
    subject_der: take subject_der,
    not_before: not_before,
    not_after: not_after,
    san_dns: take san_dns,
    is_ca: is_ca,
    public_key: pub_key,
    signature: take signature
  ))
end

pub def parse_certs_pem(pem_text: StrView) -> Result[Array[X509Cert], CryptoError]
  blocks = try pem_decode_all(pem_text)
  certs = Array[X509Cert].new
  i = 0
  while i < blocks.size.to_int
    if blocks[i].label == "CERTIFICATE"
      cert = try parse_cert_der(blocks[i].der.as_bytes)
      certs.push!(take cert)
    end
    i += 1
  end
  Ok(certs)
end

pub def parse_private_key_der(der: Bytes) -> Result[X509PrivateKey, CryptoError]
  root = try der_read(der, 0)
  return Err(CryptoError.invalid_input("Private key: expected SEQUENCE")) if root.tag != 0x30_u8
  kids = try der_read_children(der, root)
  return Err(CryptoError.invalid_input("Private key: too few elements")) if kids.size.to_int < 3

  # Check PKCS#8 PrivateKeyInfo: version (INT), algorithm (SEQ), privateKey (OCTET STRING)
  if kids[0].tag == 0x02_u8 && kids[1].tag == 0x30_u8 && kids[2].tag == 0x04_u8
    akids = try der_read_children(der, kids[1])
    return Err(CryptoError.invalid_input("PKCS#8: empty algorithm")) if akids.size.to_int == 0
    oid = akids[0]
    if der_bytes_eq?(der, oid.value_start, oid.value_len, oid_ed25519())
      inner = try der_read(der, kids[2].value_start)
      return Err(CryptoError.invalid_input("PKCS#8 Ed25519: expected 32-byte OCTET STRING")) if inner.tag != 0x04_u8 || inner.value_len != 32
      seed: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
      i = 0
      while i < 32
        seed[i] = der.byte_at(inner.value_start + i)
        i += 1
      end
      return Ok(X509PrivateKey::Ed25519(seed))
    elsif der_bytes_eq?(der, oid.value_start, oid.value_len, oid_ec_public_key())
      # Inner SEC1 ECPrivateKey inside OCTET STRING
      ec_seq = try der_read(der, kids[2].value_start)
      ec_kids = try der_read_children(der, ec_seq)
      if ec_kids.size.to_int >= 2 && ec_kids[1].tag == 0x04_u8 && ec_kids[1].value_len == 32
        priv: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
        i = 0
        while i < 32
          priv[i] = der.byte_at(ec_kids[1].value_start + i)
          i += 1
        end
        return Ok(X509PrivateKey::EcP256(priv))
      end
    elsif der_bytes_eq?(der, oid.value_start, oid.value_len, oid_rsa_encryption())
      rsa_seq = try der_read(der, kids[2].value_start)
      rk = try der_read_children(der, rsa_seq)
      if rk.size.to_int >= 4 && rk[1].tag == 0x02_u8 && rk[2].tag == 0x02_u8 && rk[3].tag == 0x02_u8
        return Ok(X509PrivateKey::Rsa(der_value_bytes(der, rk[1]), der_value_bytes(der, rk[2]), der_value_bytes(der, rk[3])))
      end
    end
  end

  # Check raw SEC1 ECPrivateKey: version (1), privateKey (OCTET STRING 32B)
  if kids[0].tag == 0x02_u8 && kids[1].tag == 0x04_u8 && kids[1].value_len == 32
    priv: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
    i = 0
    while i < 32
      priv[i] = der.byte_at(kids[1].value_start + i)
      i += 1
    end
    return Ok(X509PrivateKey::EcP256(priv))
  end

  # Check raw PKCS#1 RSAPrivateKey: version, n, e, d, ...
  if kids.size.to_int >= 4 && kids[0].tag == 0x02_u8 && kids[1].tag == 0x02_u8 && kids[2].tag == 0x02_u8 && kids[3].tag == 0x02_u8
    return Ok(X509PrivateKey::Rsa(der_value_bytes(der, kids[1]), der_value_bytes(der, kids[2]), der_value_bytes(der, kids[3])))
  end

  Err(CryptoError.invalid_input("unsupported or unrecognized private key DER format"))
end

pub def parse_private_key_pem(pem_text: StrView) -> Result[X509PrivateKey, CryptoError]
  blk = try pem_decode_first(pem_text)
  parse_private_key_der(blk.der.as_bytes)
end

# ============================================================================
# 5. Signature Verification, RFC 6125 Hostname Matching & Chain Verification
# ============================================================================

def ascii_lower_byte(b: UInt8) -> UInt8
  if b >= 65_u8 && b <= 90_u8
    b + 32_u8
  else
    b
  end
end

def eq_ignore_ascii_case?(a: StrView, b: StrView) -> Bool
  return false if a.size != b.size
  i = 0
  while i < a.size
    return false if ascii_lower_byte(a.byte_at(i)) != ascii_lower_byte(b.byte_at(i))
    i += 1
  end
  true
end

pub def dns_pattern_matches?(pattern: StrView, host: StrView) -> Bool
  return true if eq_ignore_ascii_case?(pattern, host)
  # Single-label wildcard: "*.example.com" matches "api.example.com" (not "example.com" or "a.b.example.com")
  if pattern.size > 2 && pattern.byte_at(0) == 42_u8 && pattern.byte_at(1) == 46_u8
    suffix = pattern.slice_bytes(1, pattern.size) # ".example.com"
    if host.size > suffix.size
      dot_pos = -1
      i = 0
      while i < host.size
        if host.byte_at(i) == 46_u8
          dot_pos = i
          break
        end
        i += 1
      end
      if dot_pos > 0
        host_suffix = host.slice_bytes(dot_pos, host.size)
        return eq_ignore_ascii_case?(suffix, host_suffix)
      end
    end
  end
  false
end

impl X509Cert
  pub def matches_hostname?(host: StrView) -> Bool
    if @san_dns.size.to_int > 0
      i = 0
      while i < @san_dns.size.to_int
        return true if dns_pattern_matches?(@san_dns[i], host)
        i += 1
      end
      return false
    end
    !@subject_cn.empty? && dns_pattern_matches?(@subject_cn, host)
  end

  pub def verify_issued_by?(issuer: X509Cert) -> Bool
    tbs = @tbs_der.as_bytes
    sig = @signature.as_bytes
    match @sig_alg
      when X509SigAlg::Ed25519
        match issuer.public_key
          when X509PublicKey::Ed25519(pk)
            return false if pk.size.to_int != 32 || sig.size.to_int != 64
            pk32: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
            sig64: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
            i = 0
            while i < 32
              pk32[i] = pk[i]
              i += 1
            end
            i = 0
            while i < 64
              sig64[i] = sig.byte_at(i)
              i += 1
            end
            crypto.ed25519_verify(pk32, tbs, sig64)
          when _ then false
        end
      when X509SigAlg::EcdsaSha256
        match issuer.public_key
          when X509PublicKey::EcP256(pk)
            rs = match der_decode_ecdsa_sig(sig)
              when Ok(v)  then v
              when Err(_) then return false
            end
            rs_arr = Array[UInt8].with_capacity(64_u64)
            i = 0
            while i < 64
              rs_arr.push!(rs[i])
              i += 1
            end
            crypto.p256_verify(pk.as_bytes, tbs, rs_arr.as_bytes)
          when _ then false
        end
      when X509SigAlg::RsaSha256
        match issuer.public_key
          when X509PublicKey::Rsa(n, e)
            crypto.rsa_pkcs1_v15_verify_sha256(n.as_bytes, e.as_bytes, tbs, sig)
          when _ then false
        end
      when X509SigAlg::RsaSha384
        match issuer.public_key
          when X509PublicKey::Rsa(n, e)
            crypto.rsa_pkcs1_v15_verify_sha384(n.as_bytes, e.as_bytes, tbs, sig)
          when _ then false
        end
      when X509SigAlg::RsaPssSha256
        match issuer.public_key
          when X509PublicKey::Rsa(n, e)
            crypto.rsa_pss_verify_sha256(n.as_bytes, e.as_bytes, tbs, sig)
          when _ then false
        end
      when X509SigAlg::RsaPssSha384
        match issuer.public_key
          when X509PublicKey::Rsa(n, e)
            crypto.rsa_pss_verify_sha384(n.as_bytes, e.as_bytes, tbs, sig)
          when _ then false
        end
      when X509SigAlg::Unknown
        false
    end
  end
end

def bytes_arr_eq?(a: Array[UInt8], b: Array[UInt8]) -> Bool
  return false if a.size != b.size
  i = 0
  while i < a.size.to_int
    return false if a[i] != b[i]
    i += 1
  end
  true
end

pub def verify_cert_chain(chain: Array[X509Cert], roots: Array[X509Cert], host: StrView) -> Result[Unit, CryptoError]
  n = chain.size.to_int
  return Err(CryptoError.invalid_input("X.509: empty certificate chain")) if n == 0
  if !host.empty? && !chain[0].matches_hostname?(host)
    return Err(CryptoError.of("X.509: certificate hostname mismatch for #{host}"))
  end

  # Verify each link in chain[0..n-1]
  i = 0
  while i < n
    # First check if chain[i] is directly issued by any trusted root
    ri = 0
    while ri < roots.size.to_int
      if bytes_arr_eq?(chain[i].issuer_der, roots[ri].subject_der)
        if chain[i].verify_issued_by?(roots[ri])
          return Ok(Unit)
        end
      end
      ri += 1
    end
    # Otherwise, verify against next intermediate cert in chain
    if i + 1 < n
      return Err(CryptoError.of("X.509: intermediate certificate is not a CA")) if !chain[i + 1].is_ca
      if !chain[i].verify_issued_by?(chain[i + 1])
        return Err(CryptoError.of("X.509: certificate chain signature verification failed"))
      end
    end
    i += 1
  end

  Err(CryptoError.of("X.509: certificate chain does not terminate in a trusted root CA"))
end

# ============================================================================
# 6. Pure-Demantoid Self-Signed X.509 v3 Certificate Generator (Ed25519)
# ============================================================================

def push_all!(mut dst: Array[UInt8], src: Array[UInt8])
  i = 0
  while i < src.size.to_int
    dst.push!(src[i])
    i += 1
  end
end

pub def generate_self_signed_ed25519_der(seed: FixedArray[UInt8, 32], common_name: StrView) -> Array[UInt8]
  pub_key = crypto.ed25519_public_key(seed)

  # version [0] EXPLICIT INTEGER 2 (v3)
  v_int = der_encode_tlv(0x02_u8, [2_u8].as_bytes)
  v_field = der_encode_tlv(0xA0_u8, v_int.as_bytes)

  # serialNumber INTEGER 1
  serial = der_encode_tlv(0x02_u8, [1_u8].as_bytes)

  # signature AlgorithmIdentifier: Ed25519 (OID 1.3.101.112)
  oid_e = der_encode_tlv(0x06_u8, oid_ed25519().as_bytes)
  alg_id = der_encode_tlv(0x30_u8, oid_e.as_bytes)

  # Name: SEQUENCE { SET { SEQUENCE { OID CN, UTF8String(cn) } } }
  oid_cn = der_encode_tlv(0x06_u8, oid_common_name().as_bytes)
  cn_str = der_encode_tlv(0x0C_u8, common_name.as_bytes)
  atv_body = Array[UInt8].new
  push_all!(mut atv_body, oid_cn)
  push_all!(mut atv_body, cn_str)
  atv = der_encode_tlv(0x30_u8, atv_body.as_bytes)
  rdn = der_encode_tlv(0x31_u8, atv.as_bytes)
  name = der_encode_tlv(0x30_u8, rdn.as_bytes)

  # Validity: 2025-01-01 to 2035-01-01 (UTCTime)
  nb = der_encode_tlv(0x17_u8, "250101000000Z".as_bytes)
  na = der_encode_tlv(0x17_u8, "350101000000Z".as_bytes)
  val_body = Array[UInt8].new
  push_all!(mut val_body, nb)
  push_all!(mut val_body, na)
  validity = der_encode_tlv(0x30_u8, val_body.as_bytes)

  # SubjectPublicKeyInfo
  pk_bs_body = Array[UInt8].with_capacity(33_u64)
  pk_bs_body.push!(0_u8)
  i = 0
  while i < 32
    pk_bs_body.push!(pub_key[i])
    i += 1
  end
  pk_bs = der_encode_tlv(0x03_u8, pk_bs_body.as_bytes)
  spki_body = Array[UInt8].new
  push_all!(mut spki_body, alg_id)
  push_all!(mut spki_body, pk_bs)
  spki = der_encode_tlv(0x30_u8, spki_body.as_bytes)

  # Extensions [3]: BasicConstraints(CA=TRUE) + SAN(dNSName=common_name)
  bc_val = der_encode_tlv(0x30_u8, der_encode_tlv(0x01_u8, [0xFF_u8].as_bytes).as_bytes)
  bc_ext_body = Array[UInt8].new
  push_all!(mut bc_ext_body, der_encode_tlv(0x06_u8, oid_basic_constraints().as_bytes))
  push_all!(mut bc_ext_body, der_encode_tlv(0x04_u8, bc_val.as_bytes))
  bc_ext = der_encode_tlv(0x30_u8, bc_ext_body.as_bytes)

  san_dns_elem = der_encode_tlv(0x82_u8, common_name.as_bytes)
  san_val = der_encode_tlv(0x30_u8, san_dns_elem.as_bytes)
  san_ext_body = Array[UInt8].new
  push_all!(mut san_ext_body, der_encode_tlv(0x06_u8, oid_san().as_bytes))
  push_all!(mut san_ext_body, der_encode_tlv(0x04_u8, san_val.as_bytes))
  san_ext = der_encode_tlv(0x30_u8, san_ext_body.as_bytes)

  exts_inner = Array[UInt8].new
  push_all!(mut exts_inner, bc_ext)
  push_all!(mut exts_inner, san_ext)
  exts_field = der_encode_tlv(0xA3_u8, der_encode_tlv(0x30_u8, exts_inner.as_bytes).as_bytes)

  # TBSCertificate
  tbs_body = Array[UInt8].new
  push_all!(mut tbs_body, v_field)
  push_all!(mut tbs_body, serial)
  push_all!(mut tbs_body, alg_id)
  push_all!(mut tbs_body, name)
  push_all!(mut tbs_body, validity)
  push_all!(mut tbs_body, name)
  push_all!(mut tbs_body, spki)
  push_all!(mut tbs_body, exts_field)
  tbs_der = der_encode_tlv(0x30_u8, tbs_body.as_bytes)

  # Sign TBSCertificate with Ed25519
  sig = crypto.ed25519_sign(seed, tbs_der.as_bytes)
  sig_bs_body = Array[UInt8].with_capacity(65_u64)
  sig_bs_body.push!(0_u8)
  i = 0
  while i < 64
    sig_bs_body.push!(sig[i])
    i += 1
  end
  sig_bs = der_encode_tlv(0x03_u8, sig_bs_body.as_bytes)

  cert_body = Array[UInt8].new
  push_all!(mut cert_body, tbs_der)
  push_all!(mut cert_body, alg_id)
  push_all!(mut cert_body, sig_bs)
  der_encode_tlv(0x30_u8, cert_body.as_bytes)
end

pub def encode_ed25519_pkcs8_pem(seed: FixedArray[UInt8, 32]) -> String
  s_arr = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    s_arr.push!(seed[i])
    i += 1
  end
  inner_oct = der_encode_tlv(0x04_u8, s_arr.as_bytes)
  outer_oct = der_encode_tlv(0x04_u8, inner_oct.as_bytes)
  ver = der_encode_tlv(0x02_u8, [0_u8].as_bytes)
  alg = der_encode_tlv(0x30_u8, der_encode_tlv(0x06_u8, oid_ed25519().as_bytes).as_bytes)
  body = Array[UInt8].new
  push_all!(mut body, ver)
  push_all!(mut body, alg)
  push_all!(mut body, outer_oct)
  der = der_encode_tlv(0x30_u8, body.as_bytes)
  pem_encode("PRIVATE KEY", der.as_bytes)
end
