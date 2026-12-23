# Example 05 (LOW-LEVEL #2): Zero-Copy Ethernet + IPv4 + UDP Packet Parser
# Demonstrates:
# - Raw network packet processing directly from a NIC/DMA buffer (`Bytes`)
# - Chained `view struct`s: 0 copies, 0 heap allocations, 0 `<'a>`
# - Formal `verified total` proofs: the compiler PROVES no offset ever exceeds
#   the frame (ZERO Heartbleed-style buffer over-reads, ZERO runtime bounds checks!)

module NetPacketParser
  no_alloc

const ETH_HEADER_LEN: Size  = 14
const ETHERTYPE_IPV4: UInt16 = 0x0800
const IP_PROTO_UDP: UInt8    = 17
const UDP_HEADER_LEN: Size   = 8

# All of these views are `view struct`s: they live only in registers/stack while processing
# the packet and share the raw NIC buffer with 0 copies and 0 <'a>.
view struct EthFrame
  dst_mac: Bytes   # always 6 bytes
  src_mac: Bytes   # always 6 bytes
  ethertype: UInt16
  payload: Bytes
end

view struct Ipv4Packet
  ihl_bytes: Size
  protocol: UInt8
  src_ip: UInt32
  dst_ip: UInt32
  payload: Bytes
end

view struct UdpDatagram
  src_port: UInt16
  dst_port: UInt16
  payload: Bytes
end

enum NetError = TruncatedFrame | UnsupportedEthertype | InvalidIpv4Header | NotUdp | TruncatedUdp

# Verified big-endian read helper with zero runtime bounds checks
verified total def read_be_u16(buf: Bytes, offset: Size) -> UInt16
  requires offset + 2 <= buf.size

  hi = buf[offset].to_u16 << 8
  lo = buf[offset + 1].to_u16
  hi | lo
end

verified total def read_be_u32(buf: Bytes, offset: Size) -> UInt32
  requires offset + 4 <= buf.size

  (buf[offset].to_u32 << 24) |
  (buf[offset + 1].to_u32 << 16) |
  (buf[offset + 2].to_u32 << 8)  |
  buf[offset + 3].to_u32
end

# 1. Layer 2 — Ethernet
verified total def parse_ethernet(frame: Bytes) -> Result[EthFrame, NetError]
  return Err(NetError::TruncatedFrame) if frame.size < ETH_HEADER_LEN

  # The native verifier already proved `frame.size >= 14`: all slices and reads compile WITHOUT runtime checks
  Ok(EthFrame.new(
    dst_mac:   frame[0...6],
    src_mac:   frame[6...12],
    ethertype: read_be_u16(frame, 12),
    payload:   frame[14..]
  ))
end

# 2. Layer 3 — IPv4 (handles variable `IHL` and malicious `total_len` from the network!)
verified total def parse_ipv4(pkt: Bytes) -> Result[Ipv4Packet, NetError]
  return Err(NetError::InvalidIpv4Header) if pkt.size < 20

  version = pkt[0] >> 4
  ihl     = (pkt[0] & 0x0F).to_size * 4
  return Err(NetError::InvalidIpv4Header) if version != 4 || ihl < 20 || ihl > pkt.size

  total_len = read_be_u16(pkt, 2).to_size
  # Prevents classic forged-packet bug where total_len < ihl or total_len > pkt.size
  return Err(NetError::InvalidIpv4Header) if total_len < ihl || total_len > pkt.size

  Ok(Ipv4Packet.new(
    ihl_bytes: ihl,
    protocol:  pkt[9],
    src_ip:    read_be_u32(pkt, 12),
    dst_ip:    read_be_u32(pkt, 16),
    payload:   pkt[ihl...total_len] # Proven: `ihl <= total_len <= pkt.size`!
  ))
end

# 3. Layer 4 — UDP
verified total def parse_udp(seg: Bytes) -> Result[UdpDatagram, NetError]
  return Err(NetError::TruncatedUdp) if seg.size < UDP_HEADER_LEN

  udp_len = read_be_u16(seg, 4).to_size
  return Err(NetError::TruncatedUdp) if udp_len < UDP_HEADER_LEN || udp_len > seg.size

  Ok(UdpDatagram.new(
    src_port: read_be_u16(seg, 0),
    dst_port: read_be_u16(seg, 2),
    payload:  seg[UDP_HEADER_LEN...udp_len]
  ))
end

# Full pipeline: from raw NIC bytes straight to a UDP datagram in ~15 instructions
verified total def inspect_dns_query(nic_frame: Bytes) -> Result[UdpDatagram, NetError]
  eth = try parse_ethernet(nic_frame)
  return Err(NetError::UnsupportedEthertype) unless eth.ethertype == ETHERTYPE_IPV4

  ip = try parse_ipv4(eth.payload)
  return Err(NetError::NotUdp) unless ip.protocol == IP_PROTO_UDP

  udp = try parse_udp(ip.payload)
  Ok(udp)
end
