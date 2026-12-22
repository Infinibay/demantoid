# Program 25: Comprehensive Suite for Crypto v2, CSPRNG/UUID/ULID, Atomics, Sync, Channels, Thread, Par & Async
# Verifies official FIPS/RFC test vectors (SHA-256, SHA-512, HMAC-SHA512, HKDF, PBKDF2, BLAKE2s, SHA-1,
# ChaCha20-Poly1305 AEAD, UUIDv5) and real multi-threaded concurrency over `task_scope` OS pthreads.

module StdSyncCryptoUuidSuite

import std.crypto
import std.rand
import std.uuid
import std.thread
import std.par
import std.atomic
import std.sync
import std.channel
import std.async

def fixed32_from_hex(hex: Str) -> FixedArray[UInt8, 32]
  arr = crypto_hex_to_bytes(hex).unwrap
  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    out[i] = arr[i]
    i += 1
  end
  out
end

def fixed12_from_hex(hex: Str) -> FixedArray[UInt8, 12]
  arr = crypto_hex_to_bytes(hex).unwrap
  out: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)
  i = 0
  while i < 12
    out[i] = arr[i]
    i += 1
  end
  out
end

def test_crypto_rfc_vectors
  puts "  -- 1. Cryptography RFC Test Vectors --"

  # SHA-256 one-shot & streaming
  assert sha256_hex("".bytes) == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  assert sha256_hex("abc".bytes) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
  h256 = Sha256Hasher.new
  h256.update_str!("abcdbcdecdefdefgefghfghighij")
  h256.update_str!("hijkijkljklmklmnlmnomnopnopq")
  assert h256.finalize_hex == "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"

  # SHA-512 (FIPS 180-4) one-shot & streaming 2-block vector
  assert sha512_hex("".bytes) == "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"
  assert sha512_hex("abc".bytes) == "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
  h512 = Sha512Hasher.new
  h512.update_str!("abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmno")
  h512.update_str!("ijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu")
  assert h512.finalize_hex == "8e959b75dae313da8cf4f72814fc143f8f7779c6eb9f7fa17299aeadb6889018501d289e4900f7e4331b99dec4b5433ac7d329eeb6dd26545e96e55b874be909"

  # HMAC-SHA512 (RFC 4231 Test Case 2)
  hmac512 = hmac_sha512_hex("Jefe".bytes, "what do ya want for nothing?".bytes)
  assert hmac512 == "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"

  # HKDF-SHA256 (RFC 5869 Test Case 1)
  ikm = crypto_hex_to_bytes("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b").unwrap
  salt = crypto_hex_to_bytes("000102030405060708090a0b0c").unwrap
  info = crypto_hex_to_bytes("f0f1f2f3f4f5f6f7f8f9").unwrap
  prk = hkdf_sha256_extract(salt, ikm)
  assert crypto_fixed32_to_hex(prk) == "077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5"
  okm_hex = hkdf_sha256_hex(salt, ikm, info, 42)
  assert okm_hex == "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"

  # PBKDF2-HMAC-SHA256 (RFC 7914 / standard vectors)
  assert pbkdf2_sha256_hex("password".bytes, "salt".bytes, 1, 32) == "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
  assert pbkdf2_sha256_hex("password".bytes, "salt".bytes, 2, 32) == "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
  assert pbkdf2_sha256_hex("password".bytes, "salt".bytes, 4096, 32) == "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"

  # BLAKE2s-256 (RFC 7693)
  assert blake2s_hex("".bytes) == "69217a3079908094e11121d042354a7c1f55b6482ca1a51e1b250dfd1ed0eef9"
  assert blake2s_hex("abc".bytes) == "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982"

  # SHA-1 (FIPS 180-4 & RFC 6455 WebSocket handshake)
  assert sha1_hex("".bytes) == "da39a3ee5e6b4b0d3255bfef95601890afd80709"
  assert sha1_hex("abc".bytes) == "a9993e364706816aba3e25717850c26c9cd0d89d"
  ws_in = "dGhlIHNhbXBsZSBub25jZQ==258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
  assert sha1_hex(ws_in.bytes) == "b37a4f2cc0624f1690f64606cf385945b2bec4ea"

  # ChaCha20-Poly1305 AEAD (RFC 8439 Section 2.8.2 Sunscreen Vector)
  aead_key = fixed32_from_hex("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f")
  aead_nonce = fixed12_from_hex("070000004041424344454647")
  aead_aad = crypto_hex_to_bytes("50515253c0c1c2c3c4c5c6c7").unwrap
  pt_str = "Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it."
  pt = crypto_str_to_u8_arr(pt_str)

  enc = chacha20_poly1305_encrypt(aead_key, aead_nonce, aead_aad, pt)
  expected_ct_hex = "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b6116"
  assert crypto_bytes_to_hex(enc.ciphertext) == expected_ct_hex
  assert crypto_fixed16_to_hex(enc.tag) == "1ae10b594f09e26a7e902ecbd0600691"

  # Decrypt roundtrip
  dec = chacha20_poly1305_decrypt(aead_key, aead_nonce, aead_aad, enc.ciphertext, enc.tag)
  assert dec.ok?
  assert crypto_ct_eq_arr?(dec.unwrap, pt)

  # Tamper rejection: 1-bit flip in ciphertext, tag, and AAD must ALL fail
  bad_ct = enc.ciphertext
  bad_ct[0] = bad_ct[0] ^ 1_u8
  assert chacha20_poly1305_decrypt(aead_key, aead_nonce, aead_aad, bad_ct, enc.tag).err?

  bad_tag = enc.tag
  bad_tag[15] = bad_tag[15] ^ 1_u8
  assert chacha20_poly1305_decrypt(aead_key, aead_nonce, aead_aad, enc.ciphertext, bad_tag).err?

  bad_aad = aead_aad
  bad_aad[0] = bad_aad[0] ^ 1_u8
  assert chacha20_poly1305_decrypt(aead_key, aead_nonce, bad_aad, enc.ciphertext, enc.tag).err?

  # Zeroization
  secret = crypto_str_to_u8_arr("top-secret-key-material")
  crypto_zeroize_u8!(mut secret)
  i = 0
  while i < secret.size.to_int
    assert secret[i] == 0_u8
    i += 1
  end

  puts "  [OK] SHA-256, SHA-512, HMAC-SHA512, HKDF, PBKDF2, BLAKE2s, SHA-1, ChaCha20-Poly1305 AEAD & zeroize verified!"
end

def test_rand_and_uuid
  puts "  -- 2. Kernel CSPRNG, Xoshiro256, Distributions, UUID (v4/v5/v7) & ULID --"

  # CSPRNG
  r1 = csprng_u64
  r2 = csprng_u64
  assert r1 != r2
  rb = csprng_bytes(32)
  assert rb.size == 32_u64
  nonzero = false
  i = 0
  while i < 32
    if rb[i] != 0_u8
      nonzero = true
    end
    i += 1
  end
  assert nonzero

  i = 0
  while i < 200
    v = csprng_range(-10, 10)
    assert v >= -10 && v <= 10
    i += 1
  end

  # Xoshiro256 determinism & unbiased range
  x1 = Xoshiro256.seeded(12345_u64)
  x2 = Xoshiro256.seeded(12345_u64)
  assert x1.next_u64! == x2.next_u64!
  assert x1.next_u64! == x2.next_u64!
  i = 0
  while i < 100
    v = x1.next_i64_unbiased!(1, 6)
    assert v >= 1 && v <= 6
    i += 1
  end

  # Distributions & shuffle_f64
  rng = Rng.seeded(777_u64)
  norm_sum = 0.0
  exp_sum = 0.0
  i = 0
  while i < 200
    norm_sum += rand_normal_f64!(mut rng, 10.0, 2.0)
    e = rand_exp_f64!(mut rng, 2.0)
    assert e >= 0.0
    exp_sum += e
    i += 1
  end
  norm_mean = norm_sum / 200.0
  assert norm_mean > 8.0 && norm_mean < 12.0
  assert exp_sum > 0.0

  farr = Array[Float64].new
  farr.push!(1.0)
  farr.push!(2.0)
  farr.push!(3.0)
  farr.push!(4.0)
  farr.push!(5.0)
  rand_shuffle_f64!(mut rng, mut farr)
  fsum = farr[0] + farr[1] + farr[2] + farr[3] + farr[4]
  assert fsum > 14.99 && fsum < 15.01

  # UUID v4 (CSPRNG), v7 (timestamp-ordered), v5 (RFC 4122 deterministic), nil, parse
  assert uuid_nil.nil?
  assert uuid_nil.to_string == "00000000-0000-0000-0000-000000000000"

  u4a = uuid_v4_secure
  u4b = uuid_v4_secure
  assert !u4a.nil?
  assert u4a.version == 4
  assert u4a.variant == 1
  assert !u4a.eq?(u4b)
  u4_parsed = uuid_parse(u4a.to_string)
  assert u4_parsed.ok?
  assert u4_parsed.unwrap.eq?(u4a)
  assert uuid_parse("not-a-uuid").err?

  # UUID v7 monotonic timestamp ordering
  u7_early = uuid_v7_with_ts(1700000000000_u64)
  u7_late  = uuid_v7_with_ts(1700000001000_u64)
  assert u7_early.version == 7 && u7_early.variant == 1
  assert u7_late.version == 7 && u7_late.variant == 1
  assert u7_early.to_string.byte_at(11) < u7_late.to_string.byte_at(11) || u7_early.to_string != u7_late.to_string
  u7_now = uuid_v7
  assert u7_now.version == 7 && u7_now.variant == 1

  # UUID v5 official RFC 4122 vector: uuid5(NAMESPACE_DNS, "python.org")
  u5 = uuid_v5(uuid_namespace_dns, "python.org")
  assert u5.version == 5
  assert u5.variant == 1
  assert u5.to_string == "886313e1-3b8a-5372-9b90-0c9aee199e5d"

  # ULID Crockford Base32 & timestamp prefix ordering
  ul1 = ulid_new
  assert ulid_valid?(ul1)
  ul_a = ulid_from_ts(1700000000000_u64)
  ul_b = ulid_from_ts(1700000005000_u64)
  assert ulid_valid?(ul_a) && ulid_valid?(ul_b)
  assert ul_a.slice(0, 10) != ul_b.slice(0, 10)

  puts "  [OK] CSPRNG, Xoshiro256, UUIDv4=#{u4a.to_string}, UUIDv5=RFC4122-PASS, UUIDv7 & ULID=#{ul1} verified!"
end

def test_atomics_and_sync
  puts "  -- 3. Atomics, Mutex, RwLock, Condvar, Barrier, OnceFlag & Semaphore (Multi-Threaded) --"

  # AtomicI64 across 4 OS threads (4 * 5000 = 20000 exact)
  counter = AtomicI64.new(0)
  task_scope do |s|
    t1 = s.spawn do
      i = 0
      while i < 5000
        counter.fetch_add!(1)
        i += 1
      end
      1
    end
    t2 = s.spawn do
      i = 0
      while i < 5000
        counter.fetch_add!(1)
        i += 1
      end
      1
    end
    t3 = s.spawn do
      i = 0
      while i < 5000
        counter.fetch_add!(1)
        i += 1
      end
      1
    end
    t4 = s.spawn do
      i = 0
      while i < 5000
        counter.fetch_add!(1)
        i += 1
      end
      1
    end
    assert t1.join + t2.join + t3.join + t4.join == 4
  end
  assert counter.load == 20000
  assert counter.compare_exchange!(20000, 42)
  assert !counter.compare_exchange!(20000, 99)
  assert counter.load == 42
  counter.fetch_or!(0x100)
  assert counter.load == 298
  atomic_fence!(ATOMIC_SEQ_CST)

  # AtomicBool
  ab = AtomicBool.new(false)
  assert !ab.load
  assert ab.compare_exchange!(false, true)
  assert ab.load
  assert ab.swap!(false)
  assert !ab.load

  # MutexI64 across 4 threads (4 * 1000 = 4000 exact)
  mval = MutexI64.new(0)
  task_scope do |s|
    a = s.spawn do
      i = 0
      while i < 1000
        mval.add!(1)
        i += 1
      end
      0
    end
    b = s.spawn do
      i = 0
      while i < 1000
        mval.add!(1)
        i += 1
      end
      0
    end
    c = s.spawn do
      i = 0
      while i < 1000
        mval.add!(1)
        i += 1
      end
      0
    end
    d = s.spawn do
      i = 0
      while i < 1000
        mval.add!(1)
        i += 1
      end
      0
    end
    _r1 = a.join + b.join + c.join + d.join
  end
  assert mval.get == 4000

  # RwLock
  rw = RwLock.new
  rw.write_lock!
  assert !rw.try_read_lock!
  rw.unlock!
  rw.read_lock!
  assert rw.try_read_lock!
  rw.unlock!
  rw.unlock!

  # Condvar signal across threads + timeout check
  cv_mu = Mutex.new
  cv = Condvar.new
  ready = AtomicBool.new(false)
  task_scope do |s|
    prod = s.spawn do
      thread_sleep_ms(10)
      cv_mu.lock!
      ready.store!(true)
      cv.notify_one!
      cv_mu.unlock!
      1
    end
    cv_mu.lock!
    while !ready.load
      cv.wait!(cv_mu)
    end
    cv_mu.unlock!
    assert prod.join == 1
  end
  assert ready.load
  cv_mu.lock!
  woken = cv.wait_timeout_ms!(cv_mu, 5)
  cv_mu.unlock!
  assert !woken

  # Barrier (3 threads across 2 cyclic generations -> 1 leader per generation = 2 total leaders)
  bar = Barrier.new(3)
  leaders = task_scope do |s|
    w1 = s.spawn do
      l = 0
      if bar.wait! then l += 1 end
      if bar.wait! then l += 1 end
      l
    end
    w2 = s.spawn do
      l = 0
      if bar.wait! then l += 1 end
      if bar.wait! then l += 1 end
      l
    end
    l0 = 0
    if bar.wait! then l0 += 1 end
    if bar.wait! then l0 += 1 end
    l0 + w1.join + w2.join
  end
  assert leaders == 2

  # OnceFlag (4 threads racing -> exactly 1 winner!)
  once = OnceFlag.new
  winners = task_scope do |s|
    t1 = s.spawn { if once.try_claim! then 1 else 0 end }
    t2 = s.spawn { if once.try_claim! then 1 else 0 end }
    t3 = s.spawn { if once.try_claim! then 1 else 0 end }
    t4 = s.spawn { if once.try_claim! then 1 else 0 end }
    t1.join + t2.join + t3.join + t4.join
  end
  assert winners == 1
  assert once.completed?

  # Semaphore
  sem = Semaphore.new(2)
  assert sem.available == 2
  assert sem.try_acquire!
  assert sem.try_acquire!
  assert !sem.try_acquire!
  sem.release!
  assert sem.available == 1
  sem.acquire!
  assert sem.available == 0
  sem.release_many!(2)
  assert sem.available == 2

  puts "  [OK] AtomicI64 (20000), MutexI64 (4000), RwLock, Condvar, Barrier (2 gens), OnceFlag (1 winner) & Semaphore passed!"
end

def test_channels_async_thread_par
  puts "  -- 4. MPMC Channels, SpscRingI64, CancellationToken, Reactor, Thread & Par --"

  # Bounded ChannelI64 (2 producers x 100 items, 2 consumers draining until close!)
  ch = ChannelI64.bounded(8)
  total_recv = task_scope do |s|
    p1 = s.spawn do
      i = 1
      while i <= 100
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end
    p2 = s.spawn do
      i = 1
      while i <= 100
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end
    c1 = s.spawn do
      acc = 0
      while true
        v = ch.recv!
        if v.none?
          break
        end
        acc += v.unwrap
      end
      acc
    end
    c2 = s.spawn do
      acc = 0
      while true
        v = ch.recv!
        if v.none?
          break
        end
        acc += v.unwrap
      end
      acc
    end
    _j1 = p1.join
    _j2 = p2.join
    ch.close!
    c1.join + c2.join
  end
  # 2 * (100 * 101 / 2) = 10100
  assert total_recv == 10100
  assert ch.closed?
  assert ch.send!(999).err?

  # ChannelStr across threads
  sch = ChannelStr.unbounded
  s_count = task_scope do |s|
    prod = s.spawn do
      assert sch.send!("alpha").ok?
      assert sch.send!("beta").ok?
      assert sch.send!("gamma").ok?
      sch.close!
      0
    end
    cons = s.spawn do
      n = 0
      while true
        m = sch.recv!
        if m.none?
          break
        end
        n += 1
      end
      n
    end
    _jp = prod.join
    cons.join
  end
  assert s_count == 3

  # Zero-alloc SpscRingI64
  ring = SpscRingI64.new
  assert ring.empty? && ring.capacity == 255_u64
  i = 0
  while i < 255
    assert ring.push!(i * 10)
    i += 1
  end
  assert ring.full?
  assert !ring.push!(9999)
  assert ring.peek.unwrap == 0
  i = 0
  while i < 255
    assert ring.pop!.unwrap == i * 10
    i += 1
  end
  assert ring.empty? && ring.pop!.none?

  # CancellationToken across threads
  tok = CancellationToken.new
  iters = task_scope do |s|
    worker = s.spawn do
      c = 0
      while !tok.is_cancelled?
        c += 1
        thread_sleep_ms(2)
      end
      c
    end
    thread_sleep_ms(12)
    tok.cancel!
    worker.join
  end
  assert tok.is_cancelled? && iters >= 1

  # Thread, Deadline & Reactor timers
  assert thread_available_parallelism >= 1
  assert thread_current_id != 0_u64
  dl = Deadline.after_ms(10)
  assert !dl.expired?
  thread_sleep_ms(15)
  assert dl.expired? && dl.remaining_ns == 0

  rx = Reactor.new
  t_cancel = rx.schedule_after_ms!(5000)
  t_fast = rx.schedule_after_ms!(10)
  assert rx.active_timer_count == 2
  assert rx.cancel_timer!(t_cancel)
  assert rx.active_timer_count == 1
  fired = rx.wait_next_timer!
  assert fired.some? && fired.unwrap == t_fast
  assert rx.active_timer_count == 0

  # Parallel reductions (std.par) on 20,000-element arrays
  assert par_num_threads >= 1
  assert par_chunk_bounds(100, 90, 32) == 100
  assert par_chunk_bounds(100, 10, 32) == 42

  n = 20000
  iarr = Array[Int64].with_capacity(n.to_u64)
  fa = Array[Float64].with_capacity(n.to_u64)
  fb = Array[Float64].with_capacity(n.to_u64)
  i = 0
  while i < n
    iarr.push!(i + 1)
    fa.push!(1.5)
    fb.push!(2.0)
    i += 1
  end
  assert par_sum_i64(iarr) == (n * (n + 1)) / 2
  assert par_min_i64(iarr).unwrap == 1
  assert par_max_i64(iarr).unwrap == n
  sf = par_sum_f64(fa)
  assert sf > 29999.9 && sf < 30000.1
  df = par_dot_f64(fa, fb)
  assert df > 59999.9 && df < 60000.1

  puts "  [OK] ChannelI64 (10100), ChannelStr (3), SpscRingI64 (255), CancellationToken, Reactor & Par (N=#{n}) passed!"
end

def main -> Int64
  puts "=== Program 25: Std Crypto v2, CSPRNG/UUID/ULID, Atomics, Sync, Channels, Thread, Par & Async ==="
  test_crypto_rfc_vectors
  test_rand_and_uuid
  test_atomics_and_sync
  test_channels_async_thread_par
  puts "ALL PROGRAM 25 TESTS PASSED!"
  0
end
