# Program 25: Modern Cryptography (SHA3-256, AES-256-GCM, X25519, Ed25519), CSPRNG/UUID,
# Atomics, Mutex/OnceCell[T], Generic Channel[T], Thread/Par & Multi-FD Reactor + O(log N) TimerQueue
#
# Showcases:
#   - `std.crypto`: SHA-256, SHA-512, SHA-1, BLAKE2s, SHA3-256 (FIPS 202), HMAC-SHA512,
#                   HKDF-SHA256, PBKDF2, ChaCha20-Poly1305 (RFC 8439), AES-256-GCM (NIST SP 800-38D),
#                   X25519 (RFC 7748), Ed25519 (RFC 8032), `crypto.zeroize!` & `crypto.ct_eq?`
#   - `std.crypto.rand` & `std.crypto.uuid`: OS CSPRNG, `Xoshiro256`, generic `rand.shuffle!`,
#                                            `Uuid` v4/v5/v7 + strict RFC 9562 parsing
#   - `std.sync.atomic` & `std.sync.mutex`: `AtomicI64`, `AtomicBool`, `Mutex`, `MutexI64`, `RwLock`,
#                                           `Condvar`, `Barrier`, `OnceFlag`, `Semaphore`,
#                                           generic `Locked[T]` & `OnceCell[T]`
#   - `std.sync.channel`: generic `Channel[T]` (bounded/unbounded MPMC), `ChannelI64`, `SpscRingI64`
#   - `std.sync.thread`, `std.sync.par` & `std.sync.reactor`: `Deadline`, parallel reductions,
#                                                             `CancelToken`, multi-FD `PollSet` over
#                                                             real POSIX pipes, and O(log N) `TimerQueue`

module StdSyncCryptoUuidSuite

import std.crypto
import std.crypto.encoding
import std.crypto.rand
import std.crypto.uuid
import std.sync.atomic
import std.sync.mutex
import std.sync.channel
import std.sync.thread
import std.sync.par
import std.sync.reactor
import std.os.sys

def fixed32_from_hex(hex: StrView) -> FixedArray[UInt8, 32]
  arr = encoding.hex_decode(hex).unwrap_or(Array[UInt8].new)
  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    out[i] = arr[i]
    i += 1
  end
  out
end

def fixed12_from_hex(hex: StrView) -> FixedArray[UInt8, 12]
  arr = encoding.hex_decode(hex).unwrap_or(Array[UInt8].new)
  out: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)
  i = 0
  while i < 12
    out[i] = arr[i]
    i += 1
  end
  out
end

def test_crypto_rfc_vectors
  puts "  -- 1. std.crypto: Hashes, KDFs, ChaCha20-Poly1305, AES-256-GCM, X25519 & Ed25519 --"

  # SHA-256, SHA-512, SHA-1, BLAKE2s, SHA3-256 (FIPS 202)
  assert crypto.sha256_hex("".as_bytes) == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  assert crypto.sha256_hex("abc".as_bytes) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
  h256 = Sha256Hasher.new
  h256.update_str!("abcdbcdecdefdefgefghfghighij")
  h256.update_str!("hijkijkljklmklmnlmnomnopnopq")
  assert h256.finalize_hex == "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"

  assert crypto.sha512_hex("abc".as_bytes) == "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
  assert crypto.sha1_hex("abc".as_bytes) == "a9993e364706816aba3e25717850c26c9cd0d89d"
  assert crypto.blake2s_hex("abc".as_bytes) == "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982"

  # SHA3-256 (FIPS 202 official vectors)
  assert crypto.sha3_256_hex("".as_bytes) == "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
  assert crypto.sha3_256_hex("abc".as_bytes) == "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"
  h3 = Sha3_256Hasher.new
  h3.update_str!("ab")
  h3.update_str!("c")
  assert h3.finalize_hex == "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"

  # HMAC-SHA512 (RFC 4231), HKDF-SHA256 (RFC 5869), PBKDF2-HMAC-SHA256
  assert crypto.hmac_sha512_hex("Jefe".as_bytes, "what do ya want for nothing?".as_bytes) == "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"
  ikm = encoding.hex_decode("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b") or return
  salt = encoding.hex_decode("000102030405060708090a0b0c") or return
  info = encoding.hex_decode("f0f1f2f3f4f5f6f7f8f9") or return
  prk = crypto.hkdf_sha256_extract(salt.as_bytes, ikm.as_bytes)
  assert crypto.fixed32_to_hex(prk) == "077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5"
  assert crypto.hkdf_sha256_hex(salt.as_bytes, ikm.as_bytes, info.as_bytes, 42) == "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
  assert crypto.pbkdf2_sha256_hex("password".as_bytes, "salt".as_bytes, 2, 32) == "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"

  # ChaCha20-Poly1305 AEAD (RFC 8439 Sunscreen Vector)
  aead_key = fixed32_from_hex("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f")
  aead_nonce = fixed12_from_hex("070000004041424344454647")
  aead_aad = encoding.hex_decode("50515253c0c1c2c3c4c5c6c7") or return
  pt_str = "Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it."

  enc = crypto.chacha20_poly1305_encrypt(aead_key, aead_nonce, aead_aad.as_bytes, pt_str.as_bytes)
  assert crypto.bytes_to_hex(enc.ciphertext.as_bytes) == "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b6116"
  assert crypto.fixed16_to_hex(enc.tag) == "1ae10b594f09e26a7e902ecbd0600691"
  dec = crypto.chacha20_poly1305_decrypt(aead_key, aead_nonce, aead_aad.as_bytes, enc.ciphertext.as_bytes, enc.tag) or return
  assert crypto.ct_eq?(dec.as_bytes, pt_str.as_bytes)

  # AES-256-GCM AEAD (NIST SP 800-38D roundtrip + tamper rejection)
  gcm_key = fixed32_from_hex("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308")
  gcm_nonce = fixed12_from_hex("cafebabefacedbaddecaf888")
  gcm_aad = "header-aad-v1"
  gcm_pt = "Demantoid AES-256-GCM authenticated payload!"
  gcm_enc = crypto.aes256_gcm_encrypt(gcm_key, gcm_nonce, gcm_aad.as_bytes, gcm_pt.as_bytes)
  gcm_dec = crypto.aes256_gcm_decrypt(gcm_key, gcm_nonce, gcm_aad.as_bytes, gcm_enc.ciphertext.as_bytes, gcm_enc.tag) or return
  assert crypto.ct_eq?(gcm_dec.as_bytes, gcm_pt.as_bytes)
  bad_tag = gcm_enc.tag
  bad_tag[0] = bad_tag[0] ^ 1_u8
  assert crypto.aes256_gcm_decrypt(gcm_key, gcm_nonce, gcm_aad.as_bytes, gcm_enc.ciphertext.as_bytes, bad_tag).err?
  assert crypto.aes256_gcm_decrypt(gcm_key, gcm_nonce, "wrong-aad".as_bytes, gcm_enc.ciphertext.as_bytes, gcm_enc.tag).err?

  # X25519 Diffie-Hellman Key Agreement (RFC 7748 Section 6.1 official test vector!)
  alice_priv = fixed32_from_hex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a")
  bob_priv = fixed32_from_hex("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb")
  alice_pub = crypto.x25519_public_key(alice_priv)
  bob_pub = crypto.x25519_public_key(bob_priv)
  assert crypto.fixed32_to_hex(alice_pub) == "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"
  assert crypto.fixed32_to_hex(bob_pub) == "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"
  shared_a = crypto.x25519(alice_priv, bob_pub)
  shared_b = crypto.x25519(bob_priv, alice_pub)
  assert crypto.ct_eq_fixed32?(shared_a, shared_b)
  assert crypto.fixed32_to_hex(shared_a) == "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742"

  # Ed25519 Digital Signatures (RFC 8032 Section 7.1 Test 1 official vector!)
  ed_seed = fixed32_from_hex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
  ed_pub = crypto.ed25519_public_key(ed_seed)
  assert crypto.fixed32_to_hex(ed_pub) == "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
  ed_sig = crypto.ed25519_sign(ed_seed, "".as_bytes)
  assert crypto.fixed64_to_hex(ed_sig) == "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
  assert crypto.ed25519_verify(ed_pub, "".as_bytes, ed_sig)
  assert !crypto.ed25519_verify(ed_pub, "tampered".as_bytes, ed_sig)
  bad_sig = ed_sig
  bad_sig[0] = bad_sig[0] ^ 1_u8
  assert !crypto.ed25519_verify(ed_pub, "".as_bytes, bad_sig)

  # Hardened zeroize! & ct_eq?
  secret = "top-secret-key-material".as_bytes.to_array
  assert crypto.ct_eq?(secret.as_bytes, "top-secret-key-material".as_bytes)
  crypto.zeroize!(mut secret)
  i = 0
  while i < secret.size.to_int
    assert secret[i] == 0_u8
    i += 1
  end
  crypto.zeroize_fixed32!(mut alice_priv)
  assert alice_priv[0] == 0_u8 && alice_priv[31] == 0_u8

  puts "  [OK] std.crypto: SHA3-256, AES-256-GCM, ChaCha20-Poly1305, X25519, Ed25519, zeroize! & ct_eq?"
end

def test_rand_and_uuid
  puts "  -- 2. std.crypto.rand & std.crypto.uuid (CSPRNG, Xoshiro256, Generic Shuffle, UUID v4/v5/v7) --"

  r1 = rand.csprng_u64
  r2 = rand.csprng_u64
  assert r1 != r2
  rb = rand.csprng_bytes(32)
  assert rb.size == 32_u64

  i = 0
  while i < 100
    v = rand.csprng_range(-10, 10)
    assert v >= -10 && v <= 10
    i += 1
  end

  x1 = Xoshiro256.seeded(12345_u64)
  x2 = Xoshiro256.seeded(12345_u64)
  assert x1.next_u64! == x2.next_u64!
  assert x1.next_i64_range!(1, 6) >= 1

  rng = Rng.seeded(777_u64)
  farr = Array[Float64].new
  farr.push!(1.0)
  farr.push!(2.0)
  farr.push!(3.0)
  farr.push!(4.0)
  farr.push!(5.0)
  rand.shuffle!(mut rng, mut farr)
  fsum = farr[0] + farr[1] + farr[2] + farr[3] + farr[4]
  assert fsum > 14.99 && fsum < 15.01

  # UUID nil, v4, v5 (RFC 4122/9562), v7 (timestamp-ordered), parse
  assert Uuid.nil.nil?
  assert Uuid.nil.to_s == "00000000-0000-0000-0000-000000000000"

  u4a = Uuid.v4
  u4b = Uuid.v4
  assert !u4a.nil? && u4a.version == 4 && u4a.variant == 1
  assert !u4a.equals?(u4b)
  u4a_parsed = Uuid.parse(u4a.to_s) or return
  assert u4a_parsed.equals?(u4a)
  u4a_urn = Uuid.parse(u4a.to_urn) or return
  assert u4a_urn.equals?(u4a)
  assert Uuid.parse("not-a-uuid").err?

  u7_early = Uuid.v7_with_ts(1700000000000_u64)
  u7_late = Uuid.v7_with_ts(1700000001000_u64)
  assert u7_early.version == 7 && u7_late.version == 7
  assert u7_early.compare(u7_late) == -1
  assert Uuid.v7.version == 7

  u5 = Uuid.v5(Uuid.namespace_dns, "python.org")
  assert u5.version == 5 && u5.to_s == "886313e1-3b8a-5372-9b90-0c9aee199e5d"

  puts "  [OK] std.crypto.rand + uuid: CSPRNG, generic shuffle!, UUIDv4=#{u4a.to_s}, UUIDv5 & UUIDv7"
end

def test_atomics_mutex_oncecell
  puts "  -- 3. std.sync.atomic & std.sync.mutex (AtomicI64, Mutex, Barrier, Locked[T], OnceCell[T]) --"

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
    assert t1.join + t2.join == 2
  end
  assert counter.load == 10000
  assert counter.compare_exchange!(10000, 42)
  assert counter.load == 42
  atomic.fence!(ORDER_SEQ_CST)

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
    _ = a.join + b.join
  end
  assert mval.get == 2000

  # RwLock, Barrier & Semaphore
  rw = RwLock.new
  rw.write_lock!
  assert !rw.try_read_lock!
  rw.unlock!
  rw.read_lock!
  assert rw.try_read_lock!
  rw.unlock!
  rw.unlock!

  bar = Barrier.new(3)
  leaders = task_scope do |s|
    w1 = s.spawn { if bar.wait! then 1 else 0 end }
    w2 = s.spawn { if bar.wait! then 1 else 0 end }
    l0 = if bar.wait! then 1 else 0 end
    l0 + w1.join + w2.join
  end
  assert leaders == 1

  # Generic Locked[String] & OnceCell[String] across threads!
  shared_box = Locked[String].new("initial".to_string)
  assert shared_box.lock! { |s| s == "initial" }
  shared_box.lock! do |mut s|
    s = "updated"
  end
  assert shared_box.lock! { |s| s == "updated" }

  cell = OnceCell[String].new
  assert !cell.is_init? && cell.get.none?
  winners = task_scope do |s|
    t1 = s.spawn { if cell.set!("from-t1".to_string) then 1 else 0 end }
    t2 = s.spawn { if cell.set!("from-t2".to_string) then 1 else 0 end }
    t3 = s.spawn { if cell.set!("from-t3".to_string) then 1 else 0 end }
    t1.join + t2.join + t3.join
  end
  assert winners == 1
  assert cell.is_init? && cell.get.some?
  got = cell.get_or_init!("fallback".to_string)
  assert got == cell.get.unwrap_or("")

  puts "  [OK] std.sync.atomic + mutex: AtomicI64, MutexI64, Barrier, Locked[String] & OnceCell[String]"
end

def test_generic_channel_par_and_reactor
  puts "  -- 4. std.sync.channel (Generic Channel[T]), thread/par & reactor (PollSet + TimerQueue) --"

  # Generic bounded Channel[Int64] across 2 producers + 2 consumers!
  ch = Channel[Int64].bounded(8)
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
        v = ch.recv! or break
        acc += v
      end
      acc
    end
    c2 = s.spawn do
      acc = 0
      while true
        v = ch.recv! or break
        acc += v
      end
      acc
    end
    _ = p1.join
    _ = p2.join
    ch.close!
    c1.join + c2.join
  end
  assert total_recv == 10100
  assert ch.closed? && ch.send!(999).err?

  # Generic unbounded Channel[String]
  sch = Channel[String].unbounded
  assert sch.send!("alpha".to_string).ok?
  assert sch.send!("beta".to_string).ok?
  sch.close!
  assert sch.recv!.unwrap_or("") == "alpha"
  assert sch.recv!.unwrap_or("") == "beta"
  assert sch.recv!.none?

  # Zero-alloc SpscRingI64
  ring = SpscRingI64.new
  assert ring.push!(10) && ring.push!(20) && ring.size == 2_u64
  assert ring.pop!.unwrap_or(-1) == 10 && ring.pop!.unwrap_or(-1) == 20 && ring.empty?

  # CancelToken across threads + thread/Deadline
  assert thread.available_parallelism >= 1
  assert thread.current_id != 0_u64
  tok = CancelToken.new
  iters = task_scope do |s|
    w = s.spawn do
      c = 0
      while !tok.cancelled?
        c += 1
        thread.sleep_ms(2)
      end
      c
    end
    thread.sleep_ms(12)
    tok.cancel!
    w.join
  end
  assert tok.cancelled? && iters >= 1

  dl = Deadline.after_ms(10)
  thread.sleep_ms(15)
  assert dl.expired? && dl.remaining_ns == 0

  # Multi-FD PollSet over 2 real POSIX pipes!
  pipe_a = Pipe.create or return
  pipe_b = Pipe.create or return
  pset = PollSet.new
  pset.register!(pipe_a.read_fd, POLL_IN)
  pset.register!(pipe_b.read_fd, POLL_IN)
  assert pset.count == 2
  # Initially neither pipe is readable
  init_evts = pset.poll!(0) or return
  assert init_evts.empty?
  # Write to pipe_b -> PollSet reports ONLY pipe_b.read_fd readable!
  assert pipe_b.write_str!("wake-p2").unwrap_or(-1) == 7
  evts = pset.poll!(100) or return
  assert evts.size == 1_u64 && evts[0].fd == pipe_b.read_fd && evts[0].readable?
  assert pipe_b.read_string!(32).unwrap_or("") == "wake-p2"
  assert pset.deregister!(pipe_a.read_fd) && pset.count == 1

  # O(log N) TimerQueue with automatic cancelled-entry pruning (zero leaks!)
  tq = TimerQueue.new
  # Schedule 80 long-lived timers and cancel ALL of them -> must prune heap cleanly!
  k = 0
  while k < 80
    tid = tq.schedule_after_ms!(60000 + k)
    assert tq.cancel!(tid)
    k += 1
  end
  assert tq.active_count == 0
  assert tq.heap_size == 0

  t_slow = tq.schedule_after_ms!(5000)
  t_fast = tq.schedule_after_ms!(10)
  assert tq.active_count == 2
  assert tq.cancel!(t_slow)
  assert tq.active_count == 1
  fired = tq.wait_next!
  assert fired.unwrap_or(-1) == t_fast
  assert tq.empty? && tq.heap_size == 0

  # Parallel reductions (std.sync.par)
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
  assert par.sum_i64(iarr) == (n * (n + 1)) / 2
  assert par.min_i64(iarr).unwrap_or(-1) == 1
  assert par.max_i64(iarr).unwrap_or(-1) == n
  sf = par.sum_f64(fa)
  assert sf > 29999.9 && sf < 30000.1
  df = par.dot_f64(fa, fb)
  assert df > 59999.9 && df < 60000.1

  puts "  [OK] std.sync.channel/reactor/par: Generic Channel[T], PollSet (2 pipes), TimerQueue (0 leaks) & Par"
end

def main -> Int64
  puts "=== Program 25: std.crypto + std.sync (AEAD/X25519/Ed25519, Generic Channel[T], PollSet & TimerQueue) ==="
  test_crypto_rfc_vectors
  test_rand_and_uuid
  test_atomics_mutex_oncecell
  test_generic_channel_par_and_reactor
  puts "ALL PROGRAM 25 (CRYPTO / UUID / SYNC / REACTOR) TESTS PASSED!"
  0
end
