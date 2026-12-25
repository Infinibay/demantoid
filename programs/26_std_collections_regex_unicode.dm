# Program 26: 100% Generic Collections, Algorithms, Unicode NFC/NFD/Graphemes, Formatting,
# Thompson NFA Regex (ParseError) & Glob Matching
#
# Showcases:
#   - `std.col.iter`: `Iterator[T]`, `RangeIter`, `ArrayIter[T]`
#   - `std.col.map` & `std.col.set`: 100% generic `Map[K, V]`, `map.tally`, generic `Set[T]`
#   - `std.col.deque`: 100% generic `Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `BitVec`, `UnionFind`
#   - `std.col.array`, `std.col.algo` & `std.col.range`: generic `array.uniq`/`zip`/`join`/`min`/`max`,
#                                                        generic `algo.sort!` (introsort), `binary_search`,
#                                                        `dedup!`, `levenshtein`, `IntRange` + `range.intersect`
#   - `std.text.string`, `std.text.unicode`, `std.text.fmt`: string transforms, Unicode NFC/NFD + case
#                                                            folding + grapheme clusters + display width,
#                                                            radix/grouped/human-bytes/table formatting
#   - `std.text.regex` & `std.text.glob`: linear-time O(N*M) Thompson NFA regex with `ParseError`
#                                         and glob pattern matching/filtering

module StdCollectionsRegexUnicodeSuite

import std.col.iter
import std.col.map
import std.col.set
import std.col.deque
import std.col.array
import std.col.algo
import std.col.range
import std.text.string
import std.text.unicode
import std.text.fmt
import std.text.regex
import std.text.glob

# ============================================================
# 1. Generic Collections: Map[K, V], Set[T], Deque[T], BinaryHeap[T], LruCache[K, V]
# ============================================================

def test_generic_collections
  puts "  [1/6] Testing generic Map[K,V], Set[T], Deque[T], BinaryHeap[T], LruCache[K,V], BitVec & DSU ..."

  # Generic Map[String, String] & Map[Int64, Int64]
  m = Map[String, String].new
  m.set!("lang", "demantoid")
  m.set!("gc", "zero")
  m.set!("verifier", "native")
  assert m.size == 3 && m.has?("lang")
  assert m.get("lang").unwrap_or("") == "demantoid"
  assert m.get_or("missing", "default") == "default"
  assert m.delete!("gc").unwrap_or("") == "zero"
  assert m.size == 2 && m.get("gc").none?

  im = Map[Int64, Int64].new
  im.set!(1000, 42)
  im.set!(-50, 99)
  assert im.get(1000).unwrap_or(-1) == 42 && im.get(-50).unwrap_or(-1) == 99

  # map.tally[String]
  words = Array[String].new
  words.push!("ruby")
  words.push!("rust")
  words.push!("ruby")
  words.push!("demantoid")
  words.push!("ruby")
  counts = map.tally(words)
  assert counts.get("ruby").unwrap_or(-1) == 3
  assert counts.get("rust").unwrap_or(-1) == 1

  # Generic Set[String] & Set[Int64]
  s1 = Set[String].new
  assert s1.add!("a".to_string) && s1.add!("b".to_string) && s1.add!("c".to_string)
  assert !s1.add!("b".to_string)
  s2 = Set[String].new
  _ = s2.add!("b".to_string)
  _ = s2.add!("c".to_string)
  _ = s2.add!("d".to_string)
  s3 = Set[String].new
  _ = s3.add!("x".to_string)

  assert s1.union(s2).size == 4
  inter = s1.intersection(s2)
  assert inter.size == 2 && inter.has?("b".to_string) && inter.has?("c".to_string)
  diff = s1.difference(s2)
  assert diff.size == 1 && diff.has?("a".to_string)
  assert inter.subset?(s1) && s1.disjoint?(s3) && !s1.disjoint?(s2)

  # Generic Deque[Int64] & Deque[String]
  dq = Deque[Int64].new
  i = 0
  while i < 20
    if (i % 2) == 0
      dq.push_back!(i)
    else
      dq.push_front!(i)
    end
    i += 1
  end
  assert dq.size == 20 && dq.front.unwrap_or(-1) == 19 && dq.back.unwrap_or(-1) == 18
  assert dq.pop_front!.unwrap_or(-1) == 19 && dq.pop_back!.unwrap_or(-1) == 18 && dq.size == 18

  dqs = Deque[String].new
  dqs.push_back!("mid".to_string)
  dqs.push_front!("first".to_string)
  dqs.push_back!("last".to_string)
  assert dqs.get(0).unwrap_or("") == "first" && dqs.get(2).unwrap_or("") == "last"
  assert dqs.pop_front!.unwrap_or("") == "first" && dqs.pop_back!.unwrap_or("") == "last"

  # Generic BinaryHeap[Int64] (min-heap)
  heap = BinaryHeap[Int64].new
  vals = [42, 7, 19, -3, 100, 7, 0, 15]
  i = 0
  while i < vals.size.to_int
    heap.push!(vals[i])
    i += 1
  end
  assert heap.peek.unwrap_or(-999) == -3
  sorted_out = Array[Int64].new
  while Some(v) = heap.pop!
    sorted_out.push!(v)
  end
  assert array.join(sorted_out, ",") == "-3,0,7,7,15,19,42,100"

  # Generic LruCache[String, Int64]
  lru = LruCache[String, Int64].with_capacity(3)
  lru.put!("a".to_string, 1)
  lru.put!("b".to_string, 2)
  lru.put!("c".to_string, 3)
  assert lru.size == 3
  assert lru.get!("a".to_string).unwrap_or(-1) == 1
  lru.put!("d".to_string, 4) # evicts LRU "b"
  assert !lru.has?("b".to_string)
  assert lru.has?("a".to_string) && lru.has?("c".to_string) && lru.has?("d".to_string)

  # BitVec & UnionFind
  bv1 = BitVec.new
  bv1.set!(0)
  bv1.set!(64)
  bv1.set!(200)
  bv2 = BitVec.new
  bv2.set!(64)
  bv2.set!(128)
  assert bv1.union(bv2).count == 4
  assert bv1.intersect(bv2).count == 1 && bv1.intersect(bv2).has?(64)

  dsu = UnionFind.new(6)
  assert dsu.union!(0, 1) && dsu.union!(1, 2) && !dsu.union!(0, 2)
  assert dsu.connected!(0, 2) && !dsu.connected!(2, 3) && dsu.component_size!(1) == 3

  puts "        PASS"
end

# ============================================================
# 2. Iterators, Generic Array Utils, Generic Algo & IntRange
# ============================================================

def test_iter_array_algo_range
  puts "  [2/6] Testing std.col.iter, array, algo (generic sort!) & range ..."

  # RangeIter & ArrayIter[T]
  ri = iter.range_iter_step(0, 10, 2)
  assert ri.sum! == 20 # 0 + 2 + 4 + 6 + 8
  ai = iter.array_iter([10, 20, 30])
  assert ai.peek.unwrap_or(-1) == 10 && ai.next!.unwrap_or(-1) == 10 && ai.remaining == 2

  # Generic array helpers
  assert array.min([9, -4, 7]).unwrap_or(0) == -4
  assert array.max([9, -4, 7]).unwrap_or(0) == 9
  assert array.contains?([1, 2, 3], 2) && array.index_of([1, 2, 3], 3).unwrap_or(-1) == 2
  assert array.join(array.uniq([3, 1, 3, 2, 1, 4]), ",") == "3,1,2,4"
  z = array.zip([1, 2, 3], [10, 20])
  assert z.size == 2_u64
  za, zb = z[1]
  assert za == 2 && zb == 20
  assert array.sum_i64([1, 2, 3, 4]) == 10 && array.product_i64([1, 2, 3, 4]) == 24

  # Generic algo.sort! on both Int64 and String!
  nums = [42, -5, 19, 0, 7, 7, -100, 3]
  algo.sort!(mut nums)
  assert algo.sorted?(nums)
  assert array.join(nums, ",") == "-100,-5,0,3,7,7,19,42"
  assert algo.binary_search(nums, 19).unwrap_or(-1) == 6
  assert algo.binary_search(nums, 18).none?
  assert algo.lower_bound(nums, 7) == 4 && algo.upper_bound(nums, 7) == 6
  algo.dedup!(mut nums)
  assert array.join(nums, ",") == "-100,-5,0,3,7,19,42"

  names = Array[String].new
  names.push!("zeta")
  names.push!("alpha")
  names.push!("mu")
  names.push!("beta")
  algo.sort!(mut names)
  assert algo.sorted?(names)
  assert names[0] == "alpha" && names[3] == "zeta"
  assert algo.binary_search(names, "mu".to_string).unwrap_or(-1) == 2
  assert algo.levenshtein("kitten", "sitting") == 3

  # IntRange & range.intersect
  r1 = IntRange.inclusive(0, 10)
  assert array.join(r1.step_array(3), ",") == "0,3,6,9"
  inter = range.intersect(IntRange.inclusive(2, 8), IntRange.exclusive(5, 12)) or return
  assert array.join(inter.to_array, ",") == "5,6,7,8"
  assert range.intersect(IntRange.inclusive(2, 8), IntRange.exclusive(10, 15)).none?

  puts "        PASS"
end

# ============================================================
# 3. std.text.unicode — UTF-8, NFC/NFD, Case Folding & Graphemes
# ============================================================

def test_unicode
  puts "  [3/6] Testing std.text.unicode (UTF-8, NFC/NFD, case_fold_eq?, graphemes & width) ..."

  assert unicode.valid?("Hello 世界 🚀")
  mut bad_overlong = String.new
  bad_overlong.push_byte!(0xC0_u8)
  bad_overlong.push_byte!(0xAF_u8)
  assert !unicode.valid?(bad_overlong)

  sample = "Aé日🚀"
  cps = unicode.codepoints(sample)
  assert cps.size == 4_u64 && cps[0] == 65 && cps[1] == 233 && cps[2] == 26085 && cps[3] == 128640
  assert unicode.char_count(sample) == 4
  assert unicode.encode_char(55296).err? # surrogate rejected

  # Display width: ASCII=1, CJK=2, Emoji=2, Combining acute (U+0301)=0
  assert unicode.display_width("日本語") == 6
  assert unicode.display_width("🚀💎") == 4
  e_decomposed = "e" + unicode.encode_char(0x0301).unwrap_or("") # 'e' + COMBINING ACUTE ACCENT
  e_precomposed = "é"                                    # U+00E9
  assert unicode.display_width(e_decomposed) == 1

  # Unicode NFC / NFD normalization!
  nfd = unicode.normalize_nfd("café")
  assert unicode.char_count(nfd) == 5 # c, a, f, e, U+0301
  nfc = unicode.normalize_nfc(nfd)
  assert nfc == "café" && unicode.char_count(nfc) == 4
  assert unicode.normalize_nfc(e_decomposed) == e_precomposed

  # Unicode case folding (NFD-aware + non-ASCII Latin/Greek)
  assert unicode.to_lower("CAFÉ") == "café"
  assert unicode.to_upper("café") == "CAFÉ"
  assert unicode.case_fold_eq?("CAFÉ", "caf" + e_decomposed)
  assert unicode.case_fold_eq?("Café", "café")
  assert !unicode.case_fold_eq?("café", "tea")

  # Grapheme cluster segmentation!
  gs = unicode.graphemes("caf" + e_decomposed + "!")
  assert gs.size == 5_u64
  assert gs[3] == e_decomposed
  assert unicode.grapheme_count("caf" + e_decomposed + "!") == 5

  assert unicode.reverse("Hello 世界 🚀!") == "!🚀 界世 olleH"
  assert unicode.truncate("café日本語🚀", 6) == "café日本"

  puts "        PASS"
end

# ============================================================
# 4. std.text.string & std.text.fmt
# ============================================================

def test_string_and_fmt
  puts "  [4/6] Testing std.text.string & std.text.fmt ..."

  indented = "    def foo\n      bar = 1\n\n    end"
  assert string.dedent(indented) == "def foo\n  bar = 1\n\nend"
  assert string.snake_case("HelloWorld") == "hello_world"
  assert string.pascal_case("hello_world-from demantoid") == "HelloWorldFromDemantoid"
  assert string.title_case("hello world-from demantoid") == "Hello World-From Demantoid"
  assert string.count_substr("bananana", "na") == 3
  assert string.replace("foo bar foo", "foo", "baz") == "baz bar baz"

  assert fmt.hex_u64(0xdeadbeef_u64, false) == "deadbeef"
  assert fmt.hex_u64(0xdeadbeef_u64, true) == "DEADBEEF"
  assert fmt.bin_u64(42_u64) == "101010"
  assert fmt.oct_u64(493_u64) == "755"
  assert fmt.int_grouped(-1234567890, "_") == "-1_234_567_890"
  assert fmt.pad_left("42", 5, "0") == "00042"
  assert fmt.pad_right("日本", 6, " ") == "日本  "
  assert fmt.bytes_human(1536_u64) == "1.50 KiB"
  assert fmt.sci_f64(12345.0, 2) == "1.23e+04"

  headers = Array[String].new
  headers.push!("Module")
  headers.push!("Status")
  rows = Array[Array[String]].new
  r1 = Array[String].new
  r1.push!("regex")
  r1.push!("OK")
  rows.push!(take r1)
  tbl = fmt.table(headers, rows)
  assert tbl.contains?("| Module | Status |") && tbl.contains?("| regex  | OK     |")

  puts "        PASS"
end

# ============================================================
# 5. std.text.regex — Thompson NFA Linear-Time O(N*M) + ParseError
# ============================================================

def test_regex
  puts "  [5/6] Testing std.text.regex (Thompson NFA + ParseError + ReDoS resistance) ..."

  # Compile errors return structured ParseError
  if Err(e_bad) = Regex.compile("(abc")
    assert !e_bad.message.empty?
  else
    assert false
  end
  assert Regex.compile("abc)").err?
  assert Regex.compile("[a-z").err?
  assert Regex.compile("[z-a]").err?
  assert Regex.compile("*abc").err?
  assert Regex.compile("abc\\").err?

  re_anchor = Regex.compile("^hello.*world$") or return
  assert re_anchor.is_match?("hello demantoid world")
  assert !re_anchor.is_match?("say hello world")

  re_email = Regex.compile("[a-zA-Z0-9._-]+@[a-z0-9-]+\\.[a-z]+") or return
  m_email = re_email.find("contact: dev_team@demantoid-lang.org today!") or return
  assert m_email.as_str == "dev_team@demantoid-lang.org"

  re_num = Regex.compile("\\d+") or return
  all_nums = re_num.find_all("a=10, b=205, c=3")
  assert all_nums.size == 3_u64
  assert all_nums[0].as_str == "10" && all_nums[1].as_str == "205" && all_nums[2].as_str == "3"

  re_ws = Regex.compile("\\s+") or return
  assert re_ws.replace("a   b\t\tc", "-") == "a-b\t\tc"
  assert re_ws.replace_all("a   b\t\tc  d", "-") == "a-b-c-d"
  parts = re_ws.split("one  two\tthree\nfour")
  assert parts.size == 4_u64 && parts[0] == "one" && parts[3] == "four"

  # ReDoS pathological test: (a+)+b against 60 'a's + 'c' (linear time!)
  t0 = Clock.monotonic_ns
  re_redos = Regex.compile("(a+)+b") or return
  assert !re_redos.is_match?(string.repeat("a", 60) + "c")
  assert re_redos.is_match?(string.repeat("a", 60) + "b")
  re_cox = Regex.compile(string.repeat("a?", 25) + string.repeat("a", 25)) or return
  assert re_cox.is_match?(string.repeat("a", 25))
  assert !re_cox.is_match?(string.repeat("a", 24))
  elapsed_ms = (Clock.monotonic_ns - t0) / 1000000
  assert elapsed_ms < 1000

  puts "        PASS (ReDoS tests completed in #{elapsed_ms} ms)"
end

# ============================================================
# 6. std.text.glob
# ============================================================

def test_glob
  puts "  [6/6] Testing std.text.glob ..."

  assert glob.match?("src/**/*.dm", "src/col/map.dm")
  assert glob.match?("*.dm", "main.dm")
  assert !glob.match?("*.dm", "main.rs")
  assert glob.match?("file_?.txt", "file_1.txt")
  assert !glob.match?("file_?.txt", "file_12.txt")

  files = Array[String].new
  files.push!("std/col/map.dm")
  files.push!("std/col/set.dm")
  files.push!("README.md")
  files.push!("std/net/http.dm")
  matched = glob.filter("std/col/*.dm", files)
  assert matched.size == 2_u64 && matched[0] == "std/col/map.dm" && matched[1] == "std/col/set.dm"

  puts "        PASS"
end

def main -> Int64
  puts "=== Program 26: Generic std.col + std.text (Unicode NFC/NFD/Graphemes, Regex, Glob) ==="
  test_generic_collections
  test_iter_array_algo_range
  test_unicode
  test_string_and_fmt
  test_regex
  test_glob
  puts "ALL PROGRAM 26 (COLLECTIONS / TEXT / UNICODE / REGEX / GLOB) TESTS PASSED!"
  0
end
