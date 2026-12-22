# Demantoid Standard Library — Scoped Regions (Phase-Bound Arenas & Verified Alignment)

module StdRegion

# Uso idiomático de regiones en Demantoid:
#
#   region do |arena|
#     s = arena.alloc_string("temporal en la arena")
#     puts "Bytes usados: #{arena.used}"
#   end # <-- liberación determinista de toda la región sin GC

# Verified arena alignment & budget kernels (Lean 4)
pub verified total def region_align_down(used: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  ensures  res == used - (used % align)

  used - (used % align)
end

pub verified total def region_align_up(used: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  requires used <= UInt64::MAX - align
  ensures  ((used % align) == 0 ==> res == used)
  ensures  ((used % align) != 0 ==> res == used + (align - (used % align)))

  rem = used % align
  if rem == 0
    used
  else
    used + (align - rem)
  end
end

pub verified total def region_pad_bytes(used: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  requires used <= UInt64::MAX - align
  ensures  ((used % align) == 0 ==> res == 0)
  ensures  ((used % align) != 0 ==> res == align - (used % align))

  rem = used % align
  if rem == 0
    0
  else
    align - rem
  end
end

pub verified total def region_align8_up(used: UInt64) -> res: UInt64
  requires used <= UInt64::MAX - 8
  ensures  res >= used && res < used + 8 && (res % 8) == 0

  rem = used % 8
  if rem == 0
    used
  else
    used + (8 - rem)
  end
end

pub verified total def region_align_page_up(used: UInt64) -> res: UInt64
  requires used <= UInt64::MAX - 4096
  ensures  res >= used && res < used + 4096 && (res % 4096) == 0

  rem = used % 4096
  if rem == 0
    used
  else
    used + (4096 - rem)
  end
end

pub verified total def region_kb(n: UInt64) -> res: UInt64
  requires n <= 18014398509481983
  ensures  res == n * 1024

  n * 1024
end

pub verified total def region_mb(n: UInt64) -> res: UInt64
  requires n <= 17592186044415
  ensures  res == n * 1048576

  n * 1048576
end

pub verified total def region_gb(n: UInt64) -> res: UInt64
  requires n <= 17179869183
  ensures  res == n * 1073741824

  n * 1073741824
end

pub verified total def region_is_aligned?(addr: UInt64, align: UInt64) -> res: Bool
  requires align > 0
  ensures  res == ((addr % align) == 0)

  (addr % align) == 0
end

# Human-readable byte formatter (e.g. "512 B", "4.0 KB", "2.5 MB", "1.0 GB")
pub def region_format_bytes(bytes: Size) -> String
  if bytes < 1024_u64
    return "#{bytes} B"
  end
  if bytes < 1048576_u64
    whole = bytes / 1024_u64
    tenth = ((bytes % 1024_u64) * 10_u64) / 1024_u64
    return "#{whole}.#{tenth} KB"
  end
  if bytes < 1073741824_u64
    whole = bytes / 1048576_u64
    tenth = ((bytes % 1048576_u64) * 10_u64) / 1048576_u64
    return "#{whole}.#{tenth} MB"
  end
  whole = bytes / 1073741824_u64
  tenth = ((bytes % 1073741824_u64) * 10_u64) / 1073741824_u64
  "#{whole}.#{tenth} GB"
end

# Helper para formatear estadísticas de una región activa.
pub def region_report(name: Str, used_bytes: Size) -> String
  "[region:#{name}] #{used_bytes} bytes asignados (liberación determinista al cerrar bloque)"
end
