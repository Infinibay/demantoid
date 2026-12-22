# Demantoid Standard Library — Cross-Domain Integration & Micro-Benchmark Suite
# Benchmarks upgraded hierarchical stdlib hot paths using Instant (std.os.time)
# with strict correctness checks across collections, math/linalg, crypto, formats, compression, and core/mem.

module StdlibBenchmarks

import std.prelude
import std.os.time
import std.core.bits
import std.core.checksum
import std.core.mem
import std.crypto
import std.crypto.encoding
import std.col.map
import std.col.algo
import std.data.json
import std.data.csv
import std.io.compress
import std.io.bytes
import std.math
import std.math.stats
import std.math.linalg
import std.text.string

def bench_print_row(name: Str, us: Int64, detail: Str)
  label = string.ljust(name, 34, " ")
  ms_str = math.fmt_f64(us.to_f64 / 1000.0, 3)
  ms_pad = string.rjust(ms_str, 9, " ")
  puts "  #{label} | #{ms_pad} ms | #{detail}"
end

def bench_make_64kb_buf -> String
  block64 = "Demantoid-64B-Payload-0123456789ABCDEF-BenchmarkBlock-LLVM23!!!\n"
  buf = StringBuf.with_capacity(65536)
  i = 0
  while i < 1024
    buf << block64
    i += 1
  end
  buf.freeze
end

def bench_generic_map -> Int64
  n = 5000
  keys = Array[String].with_capacity(n.to_u64)
  i = 0
  while i < n
    keys.push!("key_item_#{i}")
    i += 1
  end

  t0 = Instant.now
  m = Map[String, Int64].new
  i = 0
  while i < n
    m.set!(keys[i], i * 7)
    i += 1
  end
  insert_us = t0.elapsed.as_us

  t1 = Instant.now
  hits = 0
  i = 0
  while i < n
    if m.has?(keys[i])
      hits += 1
    end
    i += 1
  end
  lookup_us = t1.elapsed.as_us

  if m.size != n || hits != n
    puts "ERROR: Map[String, Int64] benchmark verification failed!"
    return -1
  end

  total_us = insert_us + lookup_us
  detail = "ins=#{insert_us}us, get=#{lookup_us}us, size=#{m.size}"
  bench_print_row("Map[String,Int64] (5k ins+has?)", total_us, detail)
  total_us
end

def bench_sort_and_bsearch -> Int64
  n = 10000
  arr_f = Array[Float64].with_capacity(n.to_u64)
  arr_i = Array[Int64].with_capacity(n.to_u64)
  state: UInt64 = 0x123456789ABCDEF0_u64
  i = 0
  while i < n
    state = state * 6364136223846793005_u64 + 1442695040888963407_u64
    v = ((state >> 33_u64) & 0xFFFFF_u64).to_i64
    arr_f.push!(v.to_f64 * 0.125)
    arr_i.push!(i * 3)
    i += 1
  end

  t0 = Instant.now
  algo.sort!(mut arr_f)
  sort_us = t0.elapsed.as_us

  if !algo.sorted?(arr_f)
    puts "ERROR: algo.sort! benchmark verification failed!"
    return -1
  end

  mean_v = stats.mean(arr_f)

  t1 = Instant.now
  found = 0
  q = 0
  while q < 5000
    target = ((q * 7919) % n) * 3
    if algo.binary_search(arr_i, target).some?
      found += 1
    end
    q += 1
  end
  bsearch_us = t1.elapsed.as_us

  if found != 5000 || !math.finite?(mean_v)
    puts "ERROR: algo.binary_search benchmark verification failed!"
    return -1
  end

  total_us = sort_us + bsearch_us
  detail = "sort10k=#{sort_us}us, bsearch5k=#{bsearch_us}us, ok=#{found}"
  bench_print_row("algo.sort!(10k) + bsearch(5k)", total_us, detail)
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

  t0 = Instant.now
  c_mat = linalg.matmul(a, b).unwrap
  us = t0.elapsed.as_us

  tr = c_mat.trace
  if c_mat.rows != dim || c_mat.cols != dim || tr <= 0.0
    puts "ERROR: linalg.matmul benchmark verification failed!"
    return -1
  end

  tr_s = math.fmt_f64(tr, 2)
  bench_print_row("linalg.matmul (64x64 SIMD f64)", us, "trace=#{tr_s}")
  us
end

def bench_crypto_and_crc -> Int64
  payload = bench_make_64kb_buf
  data = payload.bytes
  nbytes = data.size.to_i64

  # CRC-32 IEEE on 64 KB x 10 iterations = 640 KB
  t0 = Instant.now
  crc_last: UInt32 = 0_u32
  rep = 0
  while rep < 10
    crc_last = checksum.crc32_ieee(data)
    rep += 1
  end
  crc_us = t0.elapsed.as_us
  crc_mbps = if crc_us > 0 then ((nbytes * 10).to_f64 / 1048576.0) / (crc_us.to_f64 / 1000000.0) else 0.0 end

  if checksum.crc32_ieee("123456789".bytes) != 0xCBF43926_u32 || crc_last == 0_u32
    puts "ERROR: checksum.crc32_ieee benchmark verification failed!"
    return -1
  end
  bench_print_row("crc32_ieee (64KB x10 = 640KB)", crc_us, "#{math.fmt_f64(crc_mbps, 1)} MB/s, crc=#{crc_last}")

  # SHA-256 on 64 KB x 10 iterations = 640 KB
  t1 = Instant.now
  digest = ""
  rep = 0
  while rep < 10
    digest = crypto.sha256_hex(data)
    rep += 1
  end
  sha_us = t1.elapsed.as_us
  sha_mbps = if sha_us > 0 then ((nbytes * 10).to_f64 / 1048576.0) / (sha_us.to_f64 / 1000000.0) else 0.0 end

  if digest.size.to_int != 64 || crypto.sha256_hex("abc".bytes) != "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    puts "ERROR: crypto.sha256_hex benchmark verification failed!"
    return -1
  end
  bench_print_row("sha256_hex (64KB x10 = 640KB)", sha_us, "#{math.fmt_f64(sha_mbps, 1)} MB/s, hex=#{digest.slice(0, 12)}..")

  # Encoding: base64_encode + hex_encode on 64 KB
  t2 = Instant.now
  b64 = encoding.base64_encode(data)
  hx = encoding.hex_encode(data)
  enc_us = t2.elapsed.as_us
  if b64.size.to_int != encoding.base64_encoded_len(nbytes) || hx.size.to_int != nbytes * 2
    puts "ERROR: encoding benchmark verification failed!"
    return -1
  end
  bench_print_row("base64 + hex encode (64KB)", enc_us, "b64=#{b64.size}B, hex=#{hx.size}B")

  crc_us + sha_us + enc_us
end

def bench_json -> Int64
  doc = "{\"service\":\"demantoid-api\",\"version\":2,\"active\":true,\"server\":{\"host\":\"0.0.0.0\",\"tls\":{\"enabled\":true,\"port\":8443,\"cipher\":\"TLS_AES_256_GCM\"}},\"tags\":[\"fast\",\"verified\",\"zero-gc\"],\"metrics\":{\"p99\":1.25,\"rps\":42000}}"

  t0 = Instant.now
  ok_count = 0
  i = 0
  while i < 5000
    if json.valid?(doc)
      if port = json.path_raw(doc, "server.tls.port")
        if port == "8443"
          ok_count += 1
        end
      end
    end
    i += 1
  end
  us = t0.elapsed.as_us

  if ok_count != 5000
    puts "ERROR: json benchmark verification failed!"
    return -1
  end
  bench_print_row("json.valid? + path_raw (5k)", us, "ok=#{ok_count}")
  us
end

def bench_csv -> Int64
  buf = StringBuf.with_capacity(2048)
  buf << "id,name,region,latency_ms,status,notes\n"
  r = 0
  while r < 25
    buf << "#{r},worker_#{r},us-east-#{r % 4},#{12 + r}.5,ok,\"batch,item #{r}\"\n"
    r += 1
  end
  csv_doc = buf.freeze

  t0 = Instant.now
  ok_count = 0
  i = 0
  while i < 2000
    row_idx = i % 25
    if val = csv.get_by_header(csv_doc, row_idx, "status")
      if val == "ok"
        ok_count += 1
      end
    end
    i += 1
  end
  us = t0.elapsed.as_us

  if ok_count != 2000
    puts "ERROR: csv benchmark verification failed!"
    return -1
  end
  bench_print_row("csv.get_by_header (2k lookups)", us, "ok=#{ok_count}")
  us
end

def bench_compress -> Int64
  # Repetitive 4 KiB payload for pure-Demantoid Gzip RFC 1952 compress + decompress
  sb = StringBuf.with_capacity(4096)
  r = 0
  while r < 64
    sb << "Demantoid-ZeroGC-Verified-LLVM23-Gzip-Benchmark-Line-012345678!\n"
    r += 1
  end
  raw_str = sb.freeze
  raw_bytes = raw_str.bytes.to_array

  t0 = Instant.now
  gz_len = 0
  ok_count = 0
  i = 0
  while i < 25
    gz = compress.gzip_compress(raw_bytes)
    gz_len = gz.size.to_int
    back = compress.gzip_decompress(gz, 8192).unwrap
    if back.size == raw_bytes.size && bytes.eq?(back.as_bytes, raw_bytes.as_bytes)
      ok_count += 1
    end
    i += 1
  end
  us = t0.elapsed.as_us

  if ok_count != 25 || gz_len >= raw_bytes.size.to_int
    puts "ERROR: compress.gzip benchmark verification failed!"
    return -1
  end
  bench_print_row("gzip_compress+decomp (4KB x25)", us, "#{raw_bytes.size}B -> #{gz_len}B, ok=#{ok_count}")
  us
end

def bench_ringbuf -> Int64
  rb = RingBuf256.new
  t0 = Instant.now
  acc: UInt64 = 0_u64
  i = 0
  while i < 100000
    rb.push!((i & 255).to_u8)
    rb.push!(((i + 1) & 255).to_u8)
    acc += rb.pop_or_zero!.to_u64
    acc += rb.pop_or_zero!.to_u64
    i += 1
  end
  us = t0.elapsed.as_us

  pop = bits.popcount(acc)
  if !rb.empty? || acc == 0_u64 || pop == 0_u64
    puts "ERROR: RingBuf256 benchmark verification failed!"
    return -1
  end
  bench_print_row("RingBuf256 (100k x2 push/pop)", us, "acc=#{acc}, popcnt=#{pop}")
  us
end

def main -> Int64
  puts "=== Demantoid Stdlib Micro-Benchmarks ==="
  puts "----------------------------------------------------------------------------"
  total_us = 0
  t = bench_generic_map
  return 1 if t < 0
  total_us += t
  t = bench_sort_and_bsearch
  return 1 if t < 0
  total_us += t
  t = bench_matmul
  return 1 if t < 0
  total_us += t
  t = bench_crypto_and_crc
  return 1 if t < 0
  total_us += t
  t = bench_json
  return 1 if t < 0
  total_us += t
  t = bench_csv
  return 1 if t < 0
  total_us += t
  t = bench_compress
  return 1 if t < 0
  total_us += t
  t = bench_ringbuf
  return 1 if t < 0
  total_us += t
  puts "----------------------------------------------------------------------------"
  puts "  TOTAL SUITE TIME: #{math.fmt_f64(total_us.to_f64 / 1000.0, 3)} ms"
  0
end
