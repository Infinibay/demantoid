# Ejemplo 05 (MUY BAJO NIVEL #2): Parser de Paquetes Ethernet + IPv4 + UDP Zero-Copy
# Demuestra:
# - Procesamiento de paquetes de red crudos directamente desde un buffer NIC/DMA (`Bytes`)
# - `view struct` encadenados: 0 copias, 0 alocaciones en heap, 0 `<'a>`
# - Verificación formal `verified total`: el compilador PRUEBA que ningún offset se sale
#   del frame (CERO buffer over-reads estilo Heartbleed, CERO bounds-checks en runtime!)

module NetPacketParser
  no_alloc

const ETH_HEADER_LEN: Size  = 14
const ETHERTYPE_IPV4: UInt16 = 0x0800
const IP_PROTO_UDP: UInt8    = 17
const UDP_HEADER_LEN: Size   = 8

# Todas estas vistas son `view struct`: existen solo en registros/stack durante el procesamiento
# del paquete y comparten el buffer crudo de la NIC en 0 copias y 0 <'a>.
view struct EthFrame
  dst_mac: Bytes   # siempre 6 bytes
  src_mac: Bytes   # siempre 6 bytes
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

# Helper verificado de lectura big-endian sin bounds-check en runtime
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

# 1. Capa 2 — Ethernet
verified total def parse_ethernet(frame: Bytes) -> Result[EthFrame, NetError]
  return Err(NetError::TruncatedFrame) if frame.size < ETH_HEADER_LEN

  # El verificador nativo ya probó `frame.size >= 14`: todos los slices y lecturas compilan SIN chequeos en runtime
  Ok(EthFrame.new(
    dst_mac:   frame[0...6],
    src_mac:   frame[6...12],
    ethertype: read_be_u16(frame, 12),
    payload:   frame[14..]
  ))
end

# 2. Capa 3 — IPv4 (maneja `IHL` variable y `total_len` malicioso de la red!)
verified total def parse_ipv4(pkt: Bytes) -> Result[Ipv4Packet, NetError]
  return Err(NetError::InvalidIpv4Header) if pkt.size < 20

  version = pkt[0] >> 4
  ihl     = (pkt[0] & 0x0F).to_size * 4
  return Err(NetError::InvalidIpv4Header) if version != 4 || ihl < 20 || ihl > pkt.size

  total_len = read_be_u16(pkt, 2).to_size
  # Evita bug clásico de paquetes forjados donde total_len < ihl o total_len > pkt.size
  return Err(NetError::InvalidIpv4Header) if total_len < ihl || total_len > pkt.size

  Ok(Ipv4Packet.new(
    ihl_bytes: ihl,
    protocol:  pkt[9],
    src_ip:    read_be_u32(pkt, 12),
    dst_ip:    read_be_u32(pkt, 16),
    payload:   pkt[ihl...total_len] # Probado: `ihl <= total_len <= pkt.size`!
  ))
end

# 3. Capa 4 — UDP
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

# Pipeline completo: de bytes crudos de la NIC directo a datagrama UDP en ~15 instrucciones
verified total def inspect_dns_query(nic_frame: Bytes) -> Result[UdpDatagram, NetError]
  eth = try parse_ethernet(nic_frame)
  return Err(NetError::UnsupportedEthertype) unless eth.ethertype == ETHERTYPE_IPV4

  ip = try parse_ipv4(eth.payload)
  return Err(NetError::NotUdp) unless ip.protocol == IP_PROTO_UDP

  udp = try parse_udp(ip.payload)
  Ok(udp)
end
