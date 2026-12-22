# Demantoid Standard Library — Cross-Domain Integration & Micro-Benchmark Suite
# Imports modules across all 4 stdlib domains (Low-Level, Systems, Web/Ruby, DataSci)
# and benchmarks hot paths using Stopwatch (std.time) with strict correctness checks.

module StdlibBenchmarks

import std.time
import std.bits
import std.checksum
import std.ringbuf
import std.crypto
import std.encoding
import std.map
import std.json
import std.md
import std.csv
import std.algo
import std.stats
import std.linalg
import std.string
import std.io
import std.math

def bench_print_row(name: Str, us: Int64, detail: Str)
  label = str_ljust(name, 34, " ")
  ms_str = fmt_f64(us.to_f64 / 1000.0, 3)
  ms_pad = str_rjust(ms_str, 9, " ")
  puts "  #{label} | #{ms_pad} ms | #{detail}"
end

def bench_make_64kb_buf -> String
  # Deterministic 64 KiB (65,536 bytes) payload
  chunk = "Demantoid-64B-Payload-0123456789ABCDEF-BenchmarkBlock-LLVM23!!\n"
  # 63 bytes? Let's make exact 64 bytes:
  block64 = "Demantoid-64B-Payload-0123456789ABCDEF-BenchmarkBlock-LLVM23!!!\n"
  buf = StringBuf.with_capacity(65536)
  i = 0
  while i < 1024
    buf << block64
    i += 1
  end
  buf.freeze
end

def bench_strmap -> Int64
  # Pre-build 5,000 keys and values so benchmark measures StrMap ops directly
  n = 5000
  keys = Array[String].with_capacity(n.to_u64)
  vals = Array[String].with_capacity(n.to_u64)
  i = 0
  while i < n
    keys.push!("key_item_#{i}")
    vals.push!("val_#{i * 7}")
    i += 1
  end

  sw = Stopwatch.start
  m = StrMap.new
  i = 0
  while i < n
    m.set!(keys[i].as_str, vals[i].as_str)
    i += 1
  end
  insert_us = sw.elapsed_us

  sw.reset!
  hits = 0
  i = 0
  while i < n
    if m.has?(keys[i].as_str)
      hits += 1
    end
    i += 1
  end
  lookup_us = sw.elapsed_us

  if m.size != n || hits != n
    error_msg("StrMap benchmark verification failed!")
    return -1
  end

  total_us = insert_us + lookup_us
  detail = "ins=#{insert_us}us, get=#{lookup_us}us, size=#{m.size}"
  bench_print_row("StrMap (5k ins + 5k has?)", total_us, detail)
  total_us
end

def bench_sort_and_bsearch -> Int64
  n = 10000
  arr_f = Array[Float64].with_capacity(n.to_u64)
  arr_i = Array[Int64].with_capacity(n.to_u64)
  # Deterministic LCG pseudo-random floats & sorted ints
  state: UInt64 = 0x123456789ABCDEF0_u64
  i = 0
  while i < n
    state = state * 6364136223846793005_u64 + 1442695040888963407_u64
    v = ((state >> 33_u64) & 0xFFFFF_u64).to_i64
    arr_f.push!(v.to_f64 * 0.125)
    arr_i.push!(i * 3)
    i += 1
  end

  sw = Stopwatch.start
  sort_f64!(mut arr_f)
  sort_us = sw.elapsed_us

  if !sorted_f64?(arr_f)
    error_msg("sort_f64! benchmark verification failed!")
    return -1
  end

  # Verify Welford mean consistency on sorted array
  mean_v = stat_mean(arr_f)

  sw.reset!
  found = 0
  q = 0
  while q < 5000
    target = ((q * 7919) % n) * 3
    idx = bsearch_i64(arr_i, target)
    if idx >= 0
      found += 1
    end
    q += 1
  end
  bsearch_us = sw.elapsed_us

  if found != 5000 || !is_finite?(mean_v)
    error_msg("bsearch_i64 benchmark verification failed!")
    return -1
  end

  total_us = sort_us + bsearch_us
  detail = "sort10k=#{sort_us}us, bsearch5k=#{bsearch_us}us, ok=#{found}"
  bench_print_row("sort_f64!(10k) + bsearch(5k)", total_us, detail)
  total_us
end

def bench_matmul -> Int64
  dim = 64
  a = Matrix.zeros(dim, dim)
  b = Matrix.zeros(dim, dim)
  r = 0
  while r < dim
    c = 0
    while c < dim
      a.set!(r, c, ((r + c) % 13).to_f64 * 0.5)
      b.set!(r, c, ((r * 3 + c) % 11).to_f64 * 0.25)
      c += 1
    end
    r += 1
  end

  sw = Stopwatch.start
  c_mat = matmul(a, b)
  us = sw.elapsed_us

  tr = c_mat.trace
  if c_mat.rows != dim || c_mat.cols != dim || tr <= 0.0
    error_msg("matmul benchmark verification failed!")
    return -1
  end

  tr_s = fmt_f64(tr, 2)
  bench_print_row("matmul (64x64 dense f64)", us, "trace=#{tr_s}")
  us
end

def bench_crypto_and_crc -> Int64
  payload = bench_make_64kb_buf
  data = payload.bytes
  nbytes = data.size.to_i64

  # CRC-32 IEEE on 64 KB x 10 iterations = 640 KB for stable timing
  sw = Stopwatch.start
  crc_last: UInt32 = 0_u32
  rep = 0
  while rep < 10
    crc_last = crc32_ieee(data)
    rep += 1
  end
  crc_us = sw.elapsed_us
  crc_mbps = if crc_us > 0 then ((nbytes * 10).to_f64 / 1048576.0) / (crc_us.to_f64 / 1000000.0) else 0.0 end

  # Verify standard vector too
  if crc32_ieee("123456789".bytes) != 0xCBF43926_u32 || crc_last == 0_u32
    error_msg("crc32_ieee benchmark verification failed!")
    return -1
  end
  bench_print_row("crc32_ieee (64KB x10 = 640KB)", crc_us, "#{fmt_f64(crc_mbps, 1)} MB/s, crc=#{crc_last}")

  # SHA-256 on 64 KB x 10 iterations = 640 KB
  sw.reset!
  digest = ""
  rep = 0
  while rep < 10
    digest = sha256_hex(data)
    rep += 1
  end
  sha_us = sw.elapsed_us
  sha_mbps = if sha_us > 0 then ((nbytes * 10).to_f64 / 1048576.0) / (sha_us.to_f64 / 1000000.0) else 0.0 end

  if digest.size.to_int != 64 || sha256_hex("abc".bytes) != "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    error_msg("sha256_hex benchmark verification failed!")
    return -1
  end
  bench_print_row("sha256_hex (64KB x10 = 640KB)", sha_us, "#{fmt_f64(sha_mbps, 1)} MB/s, hex=#{digest.slice(0, 12)}..")

  # Encoding: base64_encode + hex_encode on 64 KB
  sw.reset!
  b64 = base64_encode(data)
  hx = hex_encode(data)
  enc_us = sw.elapsed_us
  if b64.size.to_int != base64_encoded_len(nbytes) || hx.size.to_int != nbytes * 2
    error_msg("encoding benchmark verification failed!")
    return -1
  end
  bench_print_row("base64 + hex encode (64KB)", enc_us, "b64=#{b64.size}B, hex=#{hx.size}B")

  crc_us + sha_us + enc_us
end

def bench_json -> Int64
  doc = "{\"service\":\"demantoid-api\",\"version\":2,\"active\":true,\"server\":{\"host\":\"0.0.0.0\",\"tls\":{\"enabled\":true,\"port\":8443,\"cipher\":\"TLS_AES_256_GCM\"}},\"tags\":[\"fast\",\"verified\",\"zero-gc\"],\"metrics\":{\"p99\":1.25,\"rps\":42000}}"

  sw = Stopwatch.start
  ok_count = 0
  i = 0
  while i < 5000
    if json_valid?(doc)
      port = json_path_raw(doc, "server.tls.port")
      if port == "8443"
        ok_count += 1
      end
    end
    i += 1
  end
  us = sw.elapsed_us

  if ok_count != 5000
    error_msg("json benchmark verification failed!")
    return -1
  end
  bench_print_row("json_valid? + path_raw (5k)", us, "ok=#{ok_count}")
  us
end

def bench_csv -> Int64
  # Build a 25-row CSV table
  buf = StringBuf.with_capacity(2048)
  buf << "id,name,region,latency_ms,status,notes\n"
  r = 0
  while r < 25
    buf << "#{r},worker_#{r},us-east-#{r % 4},#{12 + r}.5,ok,\"batch,item #{r}\"\n"
    r += 1
  end
  csv_doc = buf.freeze

  sw = Stopwatch.start
  ok_count = 0
  i = 0
  while i < 2000
    row_idx = i % 25
    val = csv_get_by_header(csv_doc, row_idx, "status")
    if val == "ok"
      ok_count += 1
    end
    i += 1
  end
  us = sw.elapsed_us

  if ok_count != 2000
    error_msg("csv benchmark verification failed!")
    return -1
  end
  bench_print_row("csv_get_by_header (2k lookups)", us, "ok=#{ok_count}")
  us
end

def bench_markdown -> Int64
  doc = "# Demantoid Release Notes\n\nWelcome to **Demantoid** — *Ruby ergonomics* with `zero-GC` speed and [Lean 4 proofs](https://demantoid.dev).\n\n## Highlights\n\n- Native **LLVM 23** codegen with `no_alloc` embedded support\n- Formal verification of ~~100~~ **152** theorems\n- Fast `StrMap`, `Matrix`, and `SHA-256` in pure Demantoid\n\n1. Compile with `-O2`\n2. Verify with `dm verify`\n3. Ship safe binaries with `<T>` & `&` escaped\n\n```ruby\ndef main\n  puts \"Hello <World> & Friends\"\nend\n```\n\n> Zero GC pauses, predictable tail latency.\n"

  sw = Stopwatch.start
  total_bytes = 0
  i = 0
  while i < 1000
    html = md_to_html(doc)
    total_bytes += html.size.to_int
    i += 1
  end
  us = sw.elapsed_us

  sample = md_to_html(doc)
  if !sample.contains?("<strong>Demantoid</strong>") || !sample.contains?("&lt;World&gt;") || total_bytes <= 0
    error_msg("md_to_html benchmark verification failed!")
    return -1
  end
  bench_print_row("md_to_html (1k renders)", us, "out=#{sample.size}B/render")
  us
end

def bench_ringbuf -> Int64
  rb = RingBuf256.new
  sw = Stopwatch.start
  acc: UInt64 = 0_u64
  i = 0
  while i < 100000
    rb.push!((i & 255).to_u8)
    rb.push!(((i + 1) & 255).to_u8)
    acc += rb.pop_or_zero!.to_u64
    acc += rb.pop_or_zero!.to_u64
    i += 1
  end
  us = sw.elapsed_us

  # Verify bit ops integration too
  pop = bit_popcount(acc)
  if !rb.empty? || acc == 0_u64 || pop == 0_u64
    error_msg("RingBuf256 benchmark verification failed!")
    return -1
  end
  bench_print_row("RingBuf256 (100k x2 push/pop)", us, "acc=#{acc}, popcnt=#{pop}")
  us
end

def main
  puts section_banner("Demantoid Stdlib Micro-Benchmarks")
  print_divider(76)
  total_us = 0
  total_us += bench_strmap
  total_us += bench_sort_and_bsearch
  total_us += bench_matmul
  total_us += bench_crypto_and_crc
  total_us += bench_json
  total_us += bench_csv
  total_us += bench_markdown
  total_us += bench_ringbuf
  print_divider(76)
  puts "  TOTAL SUITE TIME: #{fmt_f64(total_us.to_f64 / 1000.0, 3)} ms"
end
