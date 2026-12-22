# Program 26: Domain 8 — Collections, Thompson NFA Regex, Unicode, Fmt, Diff & Upgraded Stdlib Suite
# Exercises ALL 11 modules end-to-end:
#   NEW:      std.regex, std.unicode, std.fmt, std.diff, std.collections
#   UPGRADED: std.map, std.set, std.array, std.algo, std.range, std.string

module StdCollectionsRegexUnicodeSuite
import std.regex
import std.unicode
import std.fmt
import std.diff
import std.collections
import std.map
import std.set
import std.array
import std.algo
import std.range
import std.string

# ============================================================
# 1. std.regex — Thompson NFA Linear-Time O(N*M) ReDoS-Free
# ============================================================

def test_regex
  puts "[1/11] Testing std.regex (Thompson NFA + ReDoS resistance) ..."

  # Compile errors on malformed patterns
  assert Regex.compile("(abc").err?
  assert Regex.compile("abc)").err?
  assert Regex.compile("[a-z").err?
  assert Regex.compile("[z-a]").err?
  assert Regex.compile("*abc").err?
  assert Regex.compile("abc\\").err?

  # Literals, anchors, dot, alternation, grouping
  re_anchor = Regex.compile("^hello.*world$").unwrap
  assert re_anchor.is_match?("hello demantoid world")
  assert !re_anchor.is_match?("say hello world")
  assert !re_anchor.is_match?("hello world!")
  assert !re_anchor.is_match?("hello\nworld")

  re_alt = Regex.compile("^(cat|dog|fox)+$").unwrap
  assert re_alt.is_match?("catdogfoxcat")
  assert !re_alt.is_match?("catbird")

  # Character classes, negated classes, shorthands, escapes
  re_email = Regex.compile("[a-zA-Z0-9._-]+@[a-z0-9-]+\\.[a-z]+").unwrap
  m_email = re_email.find_str("contact: dev_team@demantoid-lang.org today!")
  assert m_email.some?
  assert m_email.unwrap == "dev_team@demantoid-lang.org"

  re_num = Regex.compile("\\d+").unwrap
  span = re_num.find("id=4209, count=7")
  assert span.some?
  s0, e0 = span.unwrap
  assert s0 == 3 && e0 == 7
  all_nums = re_num.find_all("a=10, b=205, c=3")
  assert all_nums.size.to_int == 3
  assert all_nums[0] == "10" && all_nums[1] == "205" && all_nums[2] == "3"

  re_non_digit = Regex.compile("\\D+").unwrap
  assert re_non_digit.find_str("123abc456").unwrap == "abc"

  re_neg_cls = Regex.compile("[^aeiou]+").unwrap
  assert re_neg_cls.find_str("aei_xyz_ou").unwrap == "_xyz_"

  re_word = Regex.compile("\\w+").unwrap
  words = re_word.find_all("  foo_1, bar-2; baz3  ")
  assert words.size.to_int == 4
  assert words[0] == "foo_1" && words[1] == "bar" && words[2] == "2" && words[3] == "baz3"

  # Replace first, replace all, split
  re_ws = Regex.compile("\\s+").unwrap
  assert re_ws.replace_first("a   b\t\tc", "-") == "a-b\t\tc"
  assert re_ws.replace_all("a   b\t\tc  d", "-") == "a-b-c-d"
  parts = re_ws.split("one  two\tthree\nfour")
  assert parts.size.to_int == 4
  assert parts[0] == "one" && parts[1] == "two" && parts[2] == "three" && parts[3] == "four"

  # Escaped metacharacters
  re_lit = Regex.compile("a\\*b\\+c\\?\\[0\\]").unwrap
  assert re_lit.is_match?("prefix a*b+c?[0] suffix")
  assert !re_lit.is_match?("aaabbc0")

  # ReDoS pathological benchmark: (a+)+b against 60 'a's + 'c' (2^60 in backtrackers!)
  t0 = Clock.monotonic_ns
  re_redos1 = Regex.compile("(a+)+b").unwrap
  evil = repeat_str("a", 60) + "c"
  assert !re_redos1.is_match?(evil)
  assert re_redos1.is_match?(repeat_str("a", 60) + "b")

  # Russ Cox classic a?^25 a^25 against 25 'a's
  re_redos2 = Regex.compile(repeat_str("a?", 25) + repeat_str("a", 25)).unwrap
  assert re_redos2.is_match?(repeat_str("a", 25))
  assert !re_redos2.is_match?(repeat_str("a", 24))
  elapsed_ms = (Clock.monotonic_ns - t0) / 1000000
  assert elapsed_ms < 1000

  # Verified kernel sanity
  assert regex_span_valid?(2, 5, 10)
  assert regex_span_len(2, 5) == 3

  puts "      std.regex PASS (ReDoS tests completed in #{elapsed_ms} ms)"
end

# ============================================================
# 2. std.unicode — UTF-8 Validation, Codepoints, CJK, Emojis
# ============================================================

def test_unicode
  puts "[2/11] Testing std.unicode (UTF-8, CJK, emojis, combining marks) ..."

  # Valid UTF-8
  assert utf8_valid?("")
  assert utf8_valid?("Demantoid")
  assert utf8_valid?("café")
  assert utf8_valid?("日本語")
  assert utf8_valid?("🚀💎✨")
  assert utf8_valid?("Hello 世界 🚀")

  # Invalid UTF-8 byte sequences (constructed via StringBuf.push_byte!)
  bad_cont = StringBuf.new
  bad_cont.push_byte!(0x80_u8)
  assert !utf8_valid?(bad_cont.freeze)

  bad_overlong = StringBuf.new
  bad_overlong.push_byte!(0xC0_u8)
  bad_overlong.push_byte!(0xAF_u8)
  assert !utf8_valid?(bad_overlong.freeze)

  bad_surrogate = StringBuf.new
  bad_surrogate.push_byte!(0xED_u8)
  bad_surrogate.push_byte!(0xA0_u8)
  bad_surrogate.push_byte!(0x80_u8)
  assert !utf8_valid?(bad_surrogate.freeze)

  bad_trunc = StringBuf.new
  bad_trunc.push_byte!(0xF0_u8)
  bad_trunc.push_byte!(0x9F_u8)
  bad_trunc.push_byte!(0x9A_u8)
  assert !utf8_valid?(bad_trunc.freeze)

  bad_high = StringBuf.new
  bad_high.push_byte!(0xF4_u8)
  bad_high.push_byte!(0x90_u8)
  bad_high.push_byte!(0x80_u8)
  bad_high.push_byte!(0x80_u8)
  assert !utf8_valid?(bad_high.freeze)

  # Codepoints & encoding roundtrips
  sample = "Aé日🚀"
  cps = utf8_codepoints(sample)
  assert cps.size.to_int == 4
  assert cps[0] == 65         # 'A'
  assert cps[1] == 233        # 'é' U+00E9
  assert cps[2] == 26085      # '日' U+65E5
  assert cps[3] == 128640     # '🚀' U+1F680
  assert utf8_char_count(sample) == 4

  rebuilt = utf8_encode_cp(65) + utf8_encode_cp(233) + utf8_encode_cp(26085) + utf8_encode_cp(128640)
  assert rebuilt == sample
  assert utf8_encode_cp(-1) == ""
  assert utf8_encode_cp(55296) == ""     # surrogate rejected
  assert utf8_encode_cp(1114112) == ""   # > U+10FFFF rejected

  # Display width: ASCII=1, CJK=2, Emoji=2, Combining acute (U+0301)=0
  assert utf8_display_width("hello") == 5
  assert utf8_display_width("日本語") == 6
  assert utf8_display_width("🚀💎") == 4
  e_acute = "e" + utf8_encode_cp(769) # 'e' + U+0301 combining acute accent
  assert utf8_char_count(e_acute) == 2
  assert utf8_display_width(e_acute) == 1
  assert utf8_display_width("Hi 世界!") == 8

  # Unicode whitespace
  assert unicode_is_whitespace?(32)
  assert unicode_is_whitespace?(9)
  assert unicode_is_whitespace?(160)    # NBSP
  assert unicode_is_whitespace?(12288)  # Ideographic space
  assert !unicode_is_whitespace?(65)

  # UTF-8-safe reverse & truncate
  rev = unicode_reverse("Hello 世界 🚀!")
  assert utf8_valid?(rev)
  assert rev == "!🚀 界世 olleH"

  trunc = unicode_truncate("café日本語🚀", 6)
  assert utf8_valid?(trunc)
  assert trunc == "café日本"
  assert unicode_truncate("🚀💎", 1) == "🚀"
  assert unicode_truncate("abc", 0) == ""

  puts "      std.unicode PASS"
end

# ============================================================
# 3. std.fmt — Radix, Grouping, Padding, Bytes, Scientific & Tables
# ============================================================

def test_fmt
  puts "[3/11] Testing std.fmt (hex/bin/oct, grouping, bytes, sci, tables) ..."

  assert fmt_hex_u64(0_u64) == "0"
  assert fmt_hex_u64(255_u64) == "ff"
  assert fmt_hex_u64(0xdeadbeef_u64) == "deadbeef"
  assert fmt_hex_upper_u64(0xdeadbeef_u64) == "DEADBEEF"
  assert fmt_bin_u64(0_u64) == "0"
  assert fmt_bin_u64(42_u64) == "101010"
  assert fmt_oct_u64(0_u64) == "0"
  assert fmt_oct_u64(493_u64) == "755"

  assert fmt_int_grouped(0, ",") == "0"
  assert fmt_int_grouped(999, ",") == "999"
  assert fmt_int_grouped(1000, ",") == "1,000"
  assert fmt_int_grouped(1234567, ",") == "1,234,567"
  assert fmt_int_grouped(-1234567890, "_") == "-1_234_567_890"

  assert fmt_pad_left("42", 5, "0") == "00042"
  assert fmt_pad_right("hi", 5, ".") == "hi..."
  assert fmt_center("hi", 6, "-") == "--hi--"
  # UTF-8 wide char display-width padding: "日本" has width 4 -> needs 2 spaces for width 6
  assert fmt_pad_right("日本", 6, " ") == "日本  "

  assert fmt_bytes_human(0) == "0 B"
  assert fmt_bytes_human(512) == "512 B"
  assert fmt_bytes_human(1536) == "1.50 KiB"
  assert fmt_bytes_human(1572864) == "1.50 MiB"
  assert fmt_bytes_human(2147483648) == "2.00 GiB"

  assert fmt_sci_f64(0.0, 2) == "0.00e+00"
  assert fmt_sci_f64(12345.0, 2) == "1.23e+04"
  assert fmt_sci_f64(-0.0045, 2) == "-4.50e-03"
  assert fmt_sci_f64(9.999, 2) == "1.00e+01"

  headers = Array[String].new
  headers.push!("Module")
  headers.push!("Status")
  rows = Array[Array[String]].new
  r1 = Array[String].new
  r1.push!("regex")
  r1.push!("OK")
  r2 = Array[String].new
  r2.push!("unicode")
  r2.push!("PASS")
  rows.push!(take r1)
  rows.push!(take r2)
  tbl = fmt_table(headers, rows)
  assert tbl.contains?("| Module  | Status |")
  assert tbl.contains?("| regex   | OK     |")
  assert tbl.contains?("| unicode | PASS   |")

  puts "      std.fmt PASS"
end

# ============================================================
# 4. std.diff — Myers Line Diff & Unified Diff
# ============================================================

def test_diff
  puts "[4/11] Testing std.diff (Myers line diff & unified diff) ..."

  a = "line1\nline2\nline3\nline4\nline5"
  b = "line1\nline2_mod\nline3\nline4\nline4_5\nline5"

  assert diff_edit_distance_lines(a, a) == 0
  assert diff_unified(a, a, "a.txt", "b.txt", 2) == ""

  ops = diff_lines(a, b)
  assert diff_edit_distance_lines(a, b) == 3

  # Reconstruct `b` from Equal + Insert ops and `a` from Equal + Delete ops
  rec_a = Array[String].new
  rec_b = Array[String].new
  i = 0
  while i < ops.size.to_int
    match ops[i]
      when DiffOp::Equal(s)
        rec_a.push!(s.to_string)
        rec_b.push!(s.to_string)
      when DiffOp::Delete(s)
        rec_a.push!(s.to_string)
      when DiffOp::Insert(s)
        rec_b.push!(s.to_string)
    end
    i += 1
  end
  assert join_strings(rec_a, "\n") == a
  assert join_strings(rec_b, "\n") == b

  udiff = diff_unified(a, b, "old.dm", "new.dm", 1)
  assert udiff.contains?("--- old.dm\n+++ new.dm\n")
  assert udiff.contains?("@@ ")
  assert udiff.contains?("-line2\n")
  assert udiff.contains?("+line2_mod\n")
  assert udiff.contains?("+line4_5\n")

  puts "      std.diff PASS"
end

# ============================================================
# 5. std.collections — Deque, Heap, LRU, BitVec, DSU, Trie, Graph
# ============================================================

def test_collections
  puts "[5/11] Testing std.collections (Deque, Heap, LRU, BitVec, DSU, Trie, Graph) ..."

  # DequeI64 (circular growth + both ends)
  dq = DequeI64.new
  i = 0
  while i < 20
    if (i % 2) == 0
      dq.push_back!(i)
    else
      dq.push_front!(i)
    end
    i += 1
  end
  assert dq.size == 20
  assert dq.front.unwrap == 19
  assert dq.back.unwrap == 18
  assert dq.pop_front!.unwrap == 19
  assert dq.pop_back!.unwrap == 18
  assert dq.size == 18

  # DequeStr
  dqs = DequeStr.new
  dqs.push_back!("mid")
  dqs.push_front!("first")
  dqs.push_back!("last")
  assert dqs.get(0).unwrap == "first"
  assert dqs.get(1).unwrap == "mid"
  assert dqs.get(2).unwrap == "last"
  assert dqs.pop_front!.unwrap == "first"
  assert dqs.pop_back!.unwrap == "last"
  assert dqs.pop_front!.unwrap == "mid"
  assert dqs.pop_front!.none?

  # MinHeapI64 & MaxHeapI64
  minh = MinHeapI64.new
  maxh = MaxHeapI64.new
  vals = [42, 7, 19, -3, 100, 7, 0, 15]
  i = 0
  while i < vals.size.to_int
    minh.push!(vals[i])
    maxh.push!(vals[i])
    i += 1
  end
  assert minh.peek.unwrap == -3
  assert maxh.peek.unwrap == 100
  sorted_min = minh.to_sorted_array!
  assert join_i64(sorted_min, ",") == "-3,0,7,7,15,19,42,100"
  assert maxh.pop!.unwrap == 100
  assert maxh.pop!.unwrap == 42
  assert maxh.pop!.unwrap == 19

  # LruCacheStr (O(1) recency + capacity eviction)
  lru = LruCacheStr.new(3)
  lru.put!("a", "1")
  lru.put!("b", "2")
  lru.put!("c", "3")
  assert lru.size == 3
  # Touch "a" -> LRU order is now MRU [a, c, b] LRU
  assert lru.get!("a").unwrap == "1"
  # Peek "b" should NOT promote "b"
  assert lru.peek("b").unwrap == "2"
  # Insert "d" -> must evict "b"!
  lru.put!("d", "4")
  assert lru.size == 3
  assert !lru.contains?("b")
  assert lru.contains?("a") && lru.contains?("c") && lru.contains?("d")
  # Update existing "c" -> promotes "c", then insert "e" evicts "a"
  lru.put!("c", "33")
  assert lru.get!("c").unwrap == "33"
  lru.put!("e", "5")
  assert !lru.contains?("a")
  assert lru.remove!("d")
  assert lru.size == 2

  # BitVec
  bv1 = BitVec.new
  bv1.set!(0)
  bv1.set!(63)
  bv1.set!(64)
  bv1.set!(200)
  assert bv1.count == 4
  assert bv1.has?(64) && bv1.has?(200) && !bv1.has?(65)
  bv1.clear!(63)
  assert !bv1.has?(63) && bv1.count == 3

  bv2 = BitVec.new
  bv2.set!(64)
  bv2.set!(128)
  bv2.set!(200)
  bvu = bv1.union(bv2)
  bvi = bv1.intersect(bv2)
  bvd = bv1.difference(bv2)
  assert bvu.count == 4
  assert bvi.count == 2 && bvi.has?(64) && bvi.has?(200)
  assert bvd.count == 1 && bvd.has?(0)

  # UnionFind (DSU)
  dsu = UnionFind.new(6)
  assert dsu.components == 6
  assert dsu.union!(0, 1)
  assert dsu.union!(1, 2)
  assert !dsu.union!(0, 2)
  assert dsu.union!(3, 4)
  assert dsu.components == 3
  assert dsu.connected!(0, 2)
  assert !dsu.connected!(2, 3)
  assert dsu.component_size!(1) == 3
  assert dsu.union!(2, 4)
  assert dsu.component_size!(0) == 5
  assert dsu.components == 2

  # Trie
  trie = Trie.new
  trie.insert!("demantoid")
  trie.insert!("demo")
  trie.insert!("delta")
  trie.insert!("ruby")
  trie.insert!("rust")
  assert trie.size == 5
  assert trie.contains?("demo")
  assert !trie.contains?("dem")
  assert trie.starts_with?("dem")
  de_keys = trie.keys_with_prefix("de")
  assert de_keys.size.to_int == 3
  assert de_keys[0] == "delta" && de_keys[1] == "demantoid" && de_keys[2] == "demo"
  assert trie.remove!("demo")
  assert !trie.contains?("demo") && trie.size == 4

  # IntGraph: BFS, DFS, Dijkstra, Shortest Path, Toposort
  g = IntGraph.new(6)
  g.add_edge!(0, 1, 7)
  g.add_edge!(0, 2, 2)
  g.add_edge!(2, 1, 3)
  g.add_edge!(1, 3, 1)
  g.add_edge!(2, 3, 8)
  g.add_edge!(3, 4, 4)
  # Vertex 5 is isolated (unreachable from 0)

  bfs_ord = g.bfs(0)
  assert bfs_ord.size.to_int == 5
  assert bfs_ord[0] == 0

  dfs_ord = g.dfs(0)
  assert dfs_ord.size.to_int == 5
  assert dfs_ord[0] == 0

  dists = g.dijkstra(0)
  assert dists[0] == 0
  assert dists[2] == 2
  assert dists[1] == 5   # 0 -> 2 -> 1 (2+3 = 5 < 7)
  assert dists[3] == 6   # 0 -> 2 -> 1 -> 3 (5+1 = 6)
  assert dists[4] == 10  # 6 + 4 = 10
  assert dists[5] == -1  # unreachable

  sp = g.shortest_path(0, 4)
  assert sp.some?
  assert join_i64(sp.unwrap, "->") == "0->2->1->3->4"
  assert g.shortest_path(0, 5).none?

  topo = g.toposort
  assert topo.some?
  assert topo.unwrap.size.to_int == 6

  # Adding a cycle breaks toposort -> None
  g.add_edge!(4, 2, 1)
  assert g.toposort.none?

  puts "      std.collections PASS"
end

# ============================================================
# 6. Upgraded std.map — SipHash-2-4, get_opt, merge!, FloatMap, IntIntMap
# ============================================================

def test_map_upgraded
  puts "[6/11] Testing upgraded std.map (SipHash, get_opt, merge!, FloatMap, IntIntMap) ..."

  # Different seeds produce distinct SipHash digests
  h1 = map_siphash24("collision_test", 111_u64, 222_u64)
  h2 = map_siphash24("collision_test", 999_u64, 888_u64)
  assert h1 != h2

  m1 = StrMap.with_seed(0xCAFEBABE12345678_u64)
  m1.set!("lang", "demantoid")
  m1.set!("gc", "none")
  assert m1.get_opt("lang").unwrap == "demantoid"
  assert m1.get_opt("missing").none?

  m2 = StrMap.new
  m2.set!("gc", "zero")
  m2.set!("verifier", "lean4")
  m1.merge!(m2)
  assert m1.size == 3
  assert m1.get("gc") == "zero"
  assert m1.get("verifier") == "lean4"

  im = IntMap.with_seed(42_u64)
  im.inc!("hits", 5)
  assert im.get_opt("hits").unwrap == 5
  assert im.get_opt("nope").none?

  fm = FloatMap.new
  fm.set!("pi", 3.14159)
  fm.set!("e", 2.71828)
  assert fm.get_opt("pi").some?
  assert fm.get_opt("tau").none?
  assert fm.get("pi") > 3.14 && fm.get("pi") < 3.15

  iim = IntIntMap.with_seed(777_u64)
  iim.set!(1000, 42)
  iim.inc!(1000, 8)
  iim.set!(-50, 99)
  assert iim.get_opt(1000).unwrap == 50
  assert iim.get_opt(-50).unwrap == 99
  assert iim.get_opt(123).none?
  assert iim.delete!(-50)
  assert iim.size == 1

  puts "      std.map PASS"
end

# ============================================================
# 7. Upgraded std.set — symmetric_difference, disjoint?, superset?
# ============================================================

def test_set_upgraded
  puts "[7/11] Testing upgraded std.set (symmetric_difference, disjoint?, superset?) ..."

  s1 = StrSet.new
  s1.add!("a")
  s1.add!("b")
  s1.add!("c")

  s2 = StrSet.new
  s2.add!("b")
  s2.add!("c")
  s2.add!("d")

  s3 = StrSet.new
  s3.add!("x")
  s3.add!("y")

  s_sub = StrSet.new
  s_sub.add!("a")
  s_sub.add!("c")

  sym = s1.symmetric_difference(s2)
  assert sym.size == 2 && sym.has?("a") && sym.has?("d") && !sym.has?("b")
  assert !s1.disjoint?(s2)
  assert s1.disjoint?(s3)
  assert s1.superset?(s_sub)
  assert !s_sub.superset?(s1)

  i1 = IntSet.new
  i1.add!(1)
  i1.add!(2)
  i1.add!(3)
  i2 = IntSet.new
  i2.add!(3)
  i2.add!(4)
  isym = set_int_symmetric_difference(i1, i2)
  assert isym.size == 3 && isym.has?(1) && isym.has?(2) && isym.has?(4) && !isym.has?(3)
  assert !set_int_disjoint?(i1, i2)
  assert set_int_superset?(i1, i1)

  puts "      std.set PASS"
end

# ============================================================
# 8. Upgraded std.array — opt, zip, chunk, partition, rotate, O(N) uniq
# ============================================================

def test_array_upgraded
  puts "[8/11] Testing upgraded std.array (opt, zip, chunk, partition, rotate, uniq_fast) ..."

  empty = Array[Int64].new
  assert array_min_i64_opt(empty).none?
  assert array_max_i64_opt(empty).none?
  assert array_min_i64_opt([9, -4, 7]).unwrap == -4
  assert array_max_i64_opt([9, -4, 7]).unwrap == 9

  z = array_zip_i64([1, 2, 3], [10, 20])
  assert z.size.to_int == 2
  za, zb = z[1]
  assert za == 2 && zb == 20

  chunks = array_chunk_i64([1, 2, 3, 4, 5], 2)
  assert chunks.size.to_int == 3
  assert join_i64(chunks[0], ",") == "1,2"
  assert join_i64(chunks[1], ",") == "3,4"
  assert join_i64(chunks[2], ",") == "5"

  lo_p, hi_p = array_partition_i64([5, 1, 8, 3, 10, 2], 5)
  assert join_i64(lo_p, ",") == "1,3,2"
  assert join_i64(hi_p, ",") == "5,8,10"

  rot = [1, 2, 3, 4, 5]
  array_rotate_i64!(mut rot, 2)
  assert join_i64(rot, ",") == "3,4,5,1,2"
  array_rotate_i64!(mut rot, -2)
  assert join_i64(rot, ",") == "1,2,3,4,5"

  # O(N) hash-based order-preserving deduplication
  big = Array[Int64].with_capacity(2000_u64)
  i = 0
  while i < 2000
    big.push!(i % 50)
    i += 1
  end
  u = array_uniq_fast_i64(big)
  assert u.size.to_int == 50
  assert u[0] == 0 && u[49] == 49

  puts "      std.array PASS"
end

# ============================================================
# 9. Upgraded std.algo — Introsort, Mergesort, Bsearch, KMP
# ============================================================

def test_algo_upgraded
  puts "[9/11] Testing upgraded std.algo (introsort, mergesort, bsearch, KMP) ..."

  # Introsort on adversarial organ-pipe / sawtooth / duplicate-heavy input
  a = Array[Int64].with_capacity(500_u64)
  i = 0
  while i < 500
    v = if (i % 2) == 0 then 500 - i else i * 3 % 97 end
    a.push!(v)
    i += 1
  end
  algo_introsort_i64!(mut a)
  assert sorted_i64?(a)

  # Explicit heapsort & stable mergesort
  h_arr = [9, -2, 14, 0, 5, 5, -100, 42]
  algo_heapsort_i64!(mut h_arr)
  assert join_i64(h_arr, ",") == "-100,-2,0,5,5,9,14,42"

  m_arr = [30, 10, 50, 20, 40, 10, -5, 99, 0]
  mergesort_i64!(mut m_arr)
  assert join_i64(m_arr, ",") == "-5,0,10,10,20,30,40,50,99"

  # bsearch_f64 & bsearch_str
  fs = [-2.5, 0.0, 1.25, 3.14, 10.5]
  assert bsearch_f64(fs, 3.14) == 3
  assert bsearch_f64(fs, 2.0) == -1

  ss = Array[String].new
  ss.push!("alpha")
  ss.push!("beta")
  ss.push!("gamma")
  ss.push!("omega")
  assert bsearch_str(ss, "gamma") == 2
  assert bsearch_str(ss, "delta") == -1

  # KMP linear-time substring search (including overlapping occurrences!)
  hits = kmp_find_all("ababa_ababa", "aba")
  assert join_i64(hits, ",") == "0,2,6,8"
  assert kmp_find_all("hello", "xyz").empty?

  puts "      std.algo PASS"
end

# ============================================================
# 10. Upgraded std.range — step_array, range_intersect, reverse_array
# ============================================================

def test_range_upgraded
  puts "[10/11] Testing upgraded std.range (step_array, intersect, reverse_array) ..."

  r1 = IntRange.inclusive(0, 10)
  assert join_i64(r1.step_array(3), ",") == "0,3,6,9"
  assert join_i64(range_reverse_array(IntRange.exclusive(1, 5)), ",") == "4,3,2,1"

  ra = IntRange.inclusive(2, 8)
  rb = IntRange.exclusive(5, 12)
  inter = range_intersect(ra, rb)
  assert inter.some?
  ir = inter.unwrap
  assert join_i64(ir.to_array, ",") == "5,6,7,8"

  rc = IntRange.exclusive(10, 15)
  assert range_intersect(ra, rc).none?

  puts "      std.range PASS"
end

# ============================================================
# 11. Upgraded std.string — dedent, pascal_case, title_case, count_substr
# ============================================================

def test_string_upgraded
  puts "[11/11] Testing upgraded std.string (dedent, pascal_case, title_case, count_substr) ..."

  indented = "    def foo\n      bar = 1\n\n    end"
  assert str_dedent(indented) == "def foo\n  bar = 1\n\nend"

  assert str_pascal_case("hello_world-from demantoid") == "HelloWorldFromDemantoid"
  assert str_title_case("hello world-from demantoid") == "Hello World-From Demantoid"
  assert str_count_substr("bananana", "na") == 3
  assert str_count_substr("aaaa", "aa") == 2
  assert str_count_substr("abc", "") == 0

  puts "      std.string PASS"
end

def main -> Int64
  puts "=== Program 26: Domain 8 Collections, Regex, Unicode, Fmt, Diff & Stdlib Suite ==="
  test_regex
  test_unicode
  test_fmt
  test_diff
  test_collections
  test_map_upgraded
  test_set_upgraded
  test_array_upgraded
  test_algo_upgraded
  test_range_upgraded
  test_string_upgraded
  puts "ALL PROGRAM 26 DOMAIN 8 TESTS PASSED!"
  0
end
