# Demantoid Standard Library — Thompson NFA Linear-Time Regex Engine (O(N*M), 100% ReDoS-Free)
# Supports: literals, `.`, `^`, `$`, `*`, `+`, `?`, `|`, `(...)`, `[a-z]`, `[^a-z]`,
#           `\d`, `\w`, `\s`, `\D`, `\W`, `\S`, and backslash escapes (`\.`, `\*`, `\\`, `\n`, `\t`, etc.)

module StdTextRegex

import std.prelude
import std.error

# ============================================================
# Verified Search Forward-Progress Kernel (Formally Verified)
# ============================================================

pub verified total def next_search_pos(pos: Int64, match_start: Int64, match_end: Int64) -> res: Int64
  requires pos >= 0 && match_start >= pos && match_end >= match_start && match_end <= 1000000000
  ensures  res > pos
  ensures  match_end > match_start ==> res == match_end
  ensures  match_end == match_start ==> res == match_end + 1

  if match_end > match_start
    match_end
  else
    match_end + 1
  end
end

def valid_state?(state: Int64, num_states: Int64) -> Bool
  state >= 0 && state < num_states
end

def span_valid?(start: Int64, finish: Int64, text_len: Int64) -> Bool
  start >= 0 && start <= finish && finish <= text_len
end

# ============================================================
# Public Match Result Type
# ============================================================

pub struct RegexMatch
  start: Int64
  finish: Int64
  text: String

  invariant @start >= 0 && @start <= @finish
end

impl RegexMatch
  pub verified total def len -> res: Int64
    ensures res == @finish - @start && res >= 0

    @finish - @start
  end

  pub verified total def empty? -> res: Bool
    ensures res == (@start >= @finish)

    @start >= @finish
  end

  pub def as_str -> StrView
    @text
  end
end

impl Printable for RegexMatch
  pub def to_s -> String
    @text.clone
  end
end

impl Equatable for RegexMatch
  pub def equals?(other: Self) -> Bool
    @start == other.start && @finish == other.finish && @text == other.text
  end
end

# ============================================================
# NFA Opcodes & Internal Compiler
#   0 = MATCH
#   1 = LITERAL (arg = byte)
#   2 = ANY ('.', any byte except '\n')
#   3 = SPLIT (epsilon -> out1, out2)
#   4 = JUMP (epsilon -> out1)
#   5 = ANCHOR_START ('^', pos == 0)
#   6 = ANCHOR_END ('$', pos == len)
#   7 = CHAR_CLASS (arg = class_idx into 4*UInt64 bitmap table)
# ============================================================

struct RegexCompiler
  pat: String
  plen: Int64
  pos: Int64
  depth: Int64
  err: String
  err_pos: Int64
  has_err: Bool
end

def class_set_bit!(mut classes: Array[UInt64], cid: Int64, b: Int64)
  return if b < 0 || b > 255
  word = cid * 4 + (b >> 6)
  bit = b & 63
  classes[word] = classes[word] | (1_u64 << bit.to_u64)
end

def class_set_range!(mut classes: Array[UInt64], cid: Int64, lo: Int64, hi: Int64)
  c = lo
  while c <= hi
    class_set_bit!(mut classes, cid, c)
    c += 1
  end
end

def class_negate!(mut classes: Array[UInt64], cid: Int64)
  all_ones = 0xFFFFFFFFFFFFFFFF_u64
  base = cid * 4
  classes[base] = classes[base] ^ all_ones
  classes[base + 1] = classes[base + 1] ^ all_ones
  classes[base + 2] = classes[base + 2] ^ all_ones
  classes[base + 3] = classes[base + 3] ^ all_ones
end

def class_add_shorthand!(mut classes: Array[UInt64], cid: Int64, kind: UInt8)
  if kind == 100_u8 # 'd' -> [0-9]
    class_set_range!(mut classes, cid, 48, 57)
  elsif kind == 68_u8 # 'D' -> [^0-9]
    class_set_range!(mut classes, cid, 0, 47)
    class_set_range!(mut classes, cid, 58, 255)
  elsif kind == 119_u8 # 'w' -> [0-9A-Za-z_]
    class_set_range!(mut classes, cid, 48, 57)
    class_set_range!(mut classes, cid, 65, 90)
    class_set_bit!(mut classes, cid, 95)
    class_set_range!(mut classes, cid, 97, 122)
  elsif kind == 87_u8 # 'W' -> [^0-9A-Za-z_]
    c = 0
    while c <= 255
      is_w = (c >= 48 && c <= 57) || (c >= 65 && c <= 90) || c == 95 || (c >= 97 && c <= 122)
      if !is_w
        class_set_bit!(mut classes, cid, c)
      end
      c += 1
    end
  elsif kind == 115_u8 # 's' -> [ \t\n\r\v\f]
    class_set_bit!(mut classes, cid, 9)
    class_set_bit!(mut classes, cid, 10)
    class_set_bit!(mut classes, cid, 11)
    class_set_bit!(mut classes, cid, 12)
    class_set_bit!(mut classes, cid, 13)
    class_set_bit!(mut classes, cid, 32)
  elsif kind == 83_u8 # 'S' -> [^ \t\n\r\v\f]
    c = 0
    while c <= 255
      is_s = c == 9 || c == 10 || c == 11 || c == 12 || c == 13 || c == 32
      if !is_s
        class_set_bit!(mut classes, cid, c)
      end
      c += 1
    end
  end
end

def class_test?(classes: Array[UInt64], cid: Int64, b: UInt8) -> Bool
  bi = b.to_i64
  word = cid * 4 + (bi >> 6)
  bit = (bi & 63).to_u64
  ((classes[word] >> bit) & 1_u64) != 0_u64
end

def escape_byte(b: UInt8) -> UInt8
  if b == 110_u8
    10_u8  # \n
  elsif b == 114_u8
    13_u8  # \r
  elsif b == 116_u8
    9_u8   # \t
  elsif b == 102_u8
    12_u8  # \f
  elsif b == 118_u8
    11_u8  # \v
  else
    b
  end
end

def is_shorthand?(b: UInt8) -> Bool
  b == 100_u8 || b == 68_u8 || b == 119_u8 || b == 87_u8 || b == 115_u8 || b == 83_u8
end

pub struct Regex
  ops: Array[UInt8]
  arg: Array[Int64]
  out1: Array[Int64]
  out2: Array[Int64]
  classes: Array[UInt64]
  start: Int64
  num_states: Int64
end

impl RegexCompiler
  def create(pat: StrView) -> RegexCompiler
    RegexCompiler.new(
      pat: pat.to_string,
      plen: pat.size,
      pos: 0,
      depth: 0,
      err: "",
      err_pos: 0,
      has_err: false
    )
  end

  def fail!(msg: StrView)
    if !@has_err
      @has_err = true
      @err = msg.to_string
      @err_pos = @pos
    end
  end

  def add_state!(mut re: Regex, op: UInt8, a: Int64, o1: Int64, o2: Int64) -> Int64
    id = re.ops.size.to_int
    re.ops.push!(op)
    re.arg.push!(a)
    re.out1.push!(o1)
    re.out2.push!(o2)
    id
  end

  def alloc_class!(mut re: Regex) -> Int64
    cid = re.classes.size.to_int / 4
    re.classes.push!(0_u64)
    re.classes.push!(0_u64)
    re.classes.push!(0_u64)
    re.classes.push!(0_u64)
    cid
  end

  def parse_expr!(mut re: Regex) -> (Int64, Int64)
    left_s, left_e = parse_concat!(mut re)
    return (-1, -1) if @has_err

    while @pos < @plen && @pat.byte_at(@pos) == 124_u8 # '|'
      @pos += 1
      right_s, right_e = parse_concat!(mut re)
      return (-1, -1) if @has_err
      split_id = add_state!(mut re, 3_u8, 0, left_s, right_s)
      join_id = add_state!(mut re, 4_u8, 0, -1, -1)
      re.out1[left_e] = join_id
      re.out1[right_e] = join_id
      left_s = split_id
      left_e = join_id
    end
    (left_s, left_e)
  end

  def parse_concat!(mut re: Regex) -> (Int64, Int64)
    has_frag = false
    frag_s = -1
    frag_e = -1

    while @pos < @plen && !@has_err
      b = @pat.byte_at(@pos)
      break if b == 124_u8 || b == 41_u8 # '|' or ')'
      rs, r_end = parse_repeat!(mut re)
      return (-1, -1) if @has_err
      if !has_frag
        frag_s = rs
        frag_e = r_end
        has_frag = true
      else
        re.out1[frag_e] = rs
        frag_e = r_end
      end
    end

    if !has_frag
      empty_id = add_state!(mut re, 4_u8, 0, -1, -1)
      return (empty_id, empty_id)
    end
    (frag_s, frag_e)
  end

  def parse_repeat!(mut re: Regex) -> (Int64, Int64)
    fs, fe = parse_atom!(mut re)
    return (-1, -1) if @has_err

    while @pos < @plen
      b = @pat.byte_at(@pos)
      if b == 42_u8 # '*'
        @pos += 1
        end_id = add_state!(mut re, 4_u8, 0, -1, -1)
        split_id = add_state!(mut re, 3_u8, 0, fs, end_id)
        re.out1[fe] = split_id
        fs = split_id
        fe = end_id
      elsif b == 43_u8 # '+'
        @pos += 1
        end_id = add_state!(mut re, 4_u8, 0, -1, -1)
        split_id = add_state!(mut re, 3_u8, 0, fs, end_id)
        re.out1[fe] = split_id
        fe = end_id
      elsif b == 63_u8 # '?'
        @pos += 1
        end_id = add_state!(mut re, 4_u8, 0, -1, -1)
        split_id = add_state!(mut re, 3_u8, 0, fs, end_id)
        re.out1[fe] = end_id
        fs = split_id
        fe = end_id
      else
        break
      end
    end
    (fs, fe)
  end

  def parse_class!(mut re: Regex) -> (Int64, Int64)
    @pos += 1
    if @pos >= @plen
      fail!("unclosed character class")
      return (-1, -1)
    end

    cid = alloc_class!(mut re)
    neg = false
    if @pat.byte_at(@pos) == 94_u8 # '^'
      neg = true
      @pos += 1
    end

    first = true
    closed = false
    while @pos < @plen
      b = @pat.byte_at(@pos)
      if b == 93_u8 && !first # ']'
        @pos += 1
        closed = true
        break
      end
      first = false

      if b == 92_u8 # '\'
        @pos += 1
        if @pos >= @plen
          fail!("trailing backslash in character class")
          return (-1, -1)
        end
        esc = @pat.byte_at(@pos)
        @pos += 1
        if is_shorthand?(esc)
          class_add_shorthand!(mut re.classes, cid, esc)
        else
          ch_lo = escape_byte(esc).to_i64
          if @pos + 1 < @plen && @pat.byte_at(@pos) == 45_u8 && @pat.byte_at(@pos + 1) != 93_u8
            @pos += 1
            hi_b = read_class_atom_byte!
            return (-1, -1) if @has_err
            if ch_lo > hi_b
              fail!("invalid character class range")
              return (-1, -1)
            end
            class_set_range!(mut re.classes, cid, ch_lo, hi_b)
          else
            class_set_bit!(mut re.classes, cid, ch_lo)
          end
        end
      else
        @pos += 1
        ch_lo = b.to_i64
        if @pos + 1 < @plen && @pat.byte_at(@pos) == 45_u8 && @pat.byte_at(@pos + 1) != 93_u8
          @pos += 1
          hi_b = read_class_atom_byte!
          return (-1, -1) if @has_err
          if ch_lo > hi_b
            fail!("invalid character class range")
            return (-1, -1)
          end
          class_set_range!(mut re.classes, cid, ch_lo, hi_b)
        else
          class_set_bit!(mut re.classes, cid, ch_lo)
        end
      end
    end

    if !closed
      fail!("unclosed character class")
      return (-1, -1)
    end

    if neg
      class_negate!(mut re.classes, cid)
    end

    sid = add_state!(mut re, 7_u8, cid, -1, -1)
    (sid, sid)
  end

  def read_class_atom_byte! -> Int64
    if @pos >= @plen
      fail!("unclosed character class range")
      return -1
    end
    b = @pat.byte_at(@pos)
    @pos += 1
    if b == 92_u8
      if @pos >= @plen
        fail!("trailing backslash in character class range")
        return -1
      end
      esc = @pat.byte_at(@pos)
      @pos += 1
      return escape_byte(esc).to_i64
    end
    b.to_i64
  end

  def parse_atom!(mut re: Regex) -> (Int64, Int64)
    if @pos >= @plen
      fail!("unexpected end of pattern")
      return (-1, -1)
    end
    b = @pat.byte_at(@pos)
    if b == 40_u8 # '('
      if @depth >= 128
        fail!("regex group nesting depth exceeded")
        return (-1, -1)
      end
      @pos += 1
      @depth += 1
      gs, ge = parse_expr!(mut re)
      @depth -= 1
      return (-1, -1) if @has_err
      if @pos >= @plen || @pat.byte_at(@pos) != 41_u8
        fail!("unclosed group '('")
        return (-1, -1)
      end
      @pos += 1
      return (gs, ge)
    elsif b == 91_u8 # '['
      return parse_class!(mut re)
    elsif b == 46_u8 # '.'
      @pos += 1
      sid = add_state!(mut re, 2_u8, 0, -1, -1)
      return (sid, sid)
    elsif b == 94_u8 # '^'
      @pos += 1
      sid = add_state!(mut re, 5_u8, 0, -1, -1)
      return (sid, sid)
    elsif b == 36_u8 # '$'
      @pos += 1
      sid = add_state!(mut re, 6_u8, 0, -1, -1)
      return (sid, sid)
    elsif b == 42_u8 || b == 43_u8 || b == 63_u8 # '*', '+', '?'
      fail!("quantifier has nothing to repeat")
      return (-1, -1)
    elsif b == 92_u8 # '\'
      @pos += 1
      if @pos >= @plen
        fail!("trailing backslash in pattern")
        return (-1, -1)
      end
      esc = @pat.byte_at(@pos)
      @pos += 1
      if is_shorthand?(esc)
        cid = alloc_class!(mut re)
        class_add_shorthand!(mut re.classes, cid, esc)
        sid = add_state!(mut re, 7_u8, cid, -1, -1)
        return (sid, sid)
      else
        lit = escape_byte(esc).to_i64
        sid = add_state!(mut re, 1_u8, lit, -1, -1)
        return (sid, sid)
      end
    else
      @pos += 1
      sid = add_state!(mut re, 1_u8, b.to_i64, -1, -1)
      return (sid, sid)
    end
    (-1, -1)
  end
end

# ============================================================
# Public Compiled Regex Struct & Thompson NFA Simulator
# ============================================================

impl Regex
  pub def compile(pat: StrView) -> Result[Regex, ParseError]
    re = Regex.new(
      ops: Array[UInt8].with_capacity(32_u64),
      arg: Array[Int64].with_capacity(32_u64),
      out1: Array[Int64].with_capacity(32_u64),
      out2: Array[Int64].with_capacity(32_u64),
      classes: Array[UInt64].new,
      start: 0,
      num_states: 0
    )
    c = RegexCompiler.create(pat)
    root_s, root_e = c.parse_expr!(mut re)
    if c.has_err
      return Err(ParseError.at_src(pat, c.err_pos, c.err))
    end
    if c.pos < c.plen
      return Err(ParseError.at_src(pat, c.pos, "unexpected ')' in regex pattern"))
    end
    match_id = c.add_state!(mut re, 0_u8, 0, -1, -1)
    re.out1[root_e] = match_id
    re.start = root_s
    re.num_states = re.ops.size.to_int
    Ok(take re)
  end

  # Leftmost-longest O(N*M) Thompson NFA search starting at `from_pos`
  def find_from(text: StrView, from_pos: Int64) -> Option[(Int64, Int64)]
    tlen = text.size
    return None if from_pos < 0 || from_pos > tlen || @num_states <= 0

    ns = @num_states
    eps_vis = Array[Int64].with_capacity(ns.to_u64)
    step_vis = Array[Int64].with_capacity(ns.to_u64)
    i = 0
    while i < ns
      eps_vis.push!(0)
      step_vis.push!(0)
      i += 1
    end

    curr_st = Array[Int64].with_capacity(ns.to_u64)
    curr_sp = Array[Int64].with_capacity(ns.to_u64)
    closed_st = Array[Int64].with_capacity(ns.to_u64)
    closed_sp = Array[Int64].with_capacity(ns.to_u64)
    next_st = Array[Int64].with_capacity(ns.to_u64)
    next_sp = Array[Int64].with_capacity(ns.to_u64)
    dfs_stack = Array[Int64].with_capacity(ns.to_u64)

    best_start = -1
    best_end = -1
    gen = 0
    pos = from_pos

    while pos <= tlen
      gen += 1

      if best_start < 0
        curr_st.push!(@start)
        curr_sp.push!(pos)
      end

      break if curr_st.empty?

      closed_st.clear!
      closed_sp.clear!
      ci = 0
      clen = curr_st.size.to_int
      while ci < clen
        s0 = curr_st[ci]
        sp0 = curr_sp[ci]
        if best_start >= 0 && sp0 > best_start
          break
        end
        if valid_state?(s0, ns) && eps_vis[s0] != gen
          dfs_stack.clear!
          dfs_stack.push!(s0)
          eps_vis[s0] = gen
          while !dfs_stack.empty?
            u = dfs_stack.pop!
            op = @ops[u]
            if op == 4_u8 # JUMP
              nxt = @out1[u]
              if valid_state?(nxt, ns) && eps_vis[nxt] != gen
                eps_vis[nxt] = gen
                dfs_stack.push!(nxt)
              end
            elsif op == 3_u8 # SPLIT
              n2 = @out2[u]
              n1 = @out1[u]
              if valid_state?(n2, ns) && eps_vis[n2] != gen
                eps_vis[n2] = gen
                dfs_stack.push!(n2)
              end
              if valid_state?(n1, ns) && eps_vis[n1] != gen
                eps_vis[n1] = gen
                dfs_stack.push!(n1)
              end
            elsif op == 5_u8 # ANCHOR_START '^'
              if pos == 0
                nxt = @out1[u]
                if valid_state?(nxt, ns) && eps_vis[nxt] != gen
                  eps_vis[nxt] = gen
                  dfs_stack.push!(nxt)
                end
              end
            elsif op == 6_u8 # ANCHOR_END '$'
              if pos == tlen
                nxt = @out1[u]
                if valid_state?(nxt, ns) && eps_vis[nxt] != gen
                  eps_vis[nxt] = gen
                  dfs_stack.push!(nxt)
                end
              end
            else
              closed_st.push!(u)
              closed_sp.push!(sp0)
            end
          end
        end
        ci += 1
      end

      k = 0
      klen = closed_st.size.to_int
      while k < klen
        u = closed_st[k]
        sp = closed_sp[k]
        if @ops[u] == 0_u8 # MATCH
          if best_start < 0 || sp < best_start || (sp == best_start && pos > best_end)
            best_start = sp
            best_end = pos
          end
        end
        k += 1
      end

      break if pos == tlen

      b = text.byte_at(pos)
      next_st.clear!
      next_sp.clear!
      k = 0
      while k < klen
        u = closed_st[k]
        sp = closed_sp[k]
        if best_start >= 0 && sp > best_start
          break
        end
        op = @ops[u]
        matched = if op == 1_u8 # LITERAL
          b.to_i64 == @arg[u]
        elsif op == 2_u8 # ANY (not '\n')
          b != 10_u8
        elsif op == 7_u8 # CHAR_CLASS
          class_test?(@classes, @arg[u], b)
        else
          false
        end
        if matched
          nxt = @out1[u]
          if valid_state?(nxt, ns) && step_vis[nxt] != gen
            step_vis[nxt] = gen
            next_st.push!(nxt)
            next_sp.push!(sp)
          end
        end
        k += 1
      end

      curr_st.clear!
      curr_sp.clear!
      ni = 0
      nlen = next_st.size.to_int
      while ni < nlen
        curr_st.push!(next_st[ni])
        curr_sp.push!(next_sp[ni])
        ni += 1
      end

      if curr_st.empty? && best_start >= 0
        break
      end

      pos += 1
    end

    if best_start >= 0 && span_valid?(best_start, best_end, tlen)
      Some((best_start, best_end))
    else
      None
    end
  end

  pub def is_match?(text: StrView) -> Bool
    find_from(text, 0).some?
  end

  pub def find(text: StrView) -> Option[RegexMatch]
    m = find_from(text, 0)
    match m
      when Some((s, e)) then Some(RegexMatch.new(start: s, finish: e, text: text.slice(s, e).to_string))
      when None then None
    end
  end

  pub def find_all(text: StrView) -> Array[RegexMatch]
    out = Array[RegexMatch].new
    tlen = text.size
    pos = 0
    while pos <= tlen
      m = find_from(text, pos)
      if m.none?
        break
      end
      s, e = m.unwrap
      out.push!(RegexMatch.new(start: s, finish: e, text: text.slice(s, e).to_string))
      pos = next_search_pos(pos, s, e)
    end
    out
  end

  pub def replace(text: StrView, repl: StrView) -> String
    m = find_from(text, 0)
    return text.to_string if m.none?
    s, e = m.unwrap
    tlen = text.size
    mut buf = String.with_capacity(tlen + repl.size)
    buf << text.slice(0, s)
    buf << repl
    buf << text.slice(e, tlen)
    buf
  end

  pub def replace_all(text: StrView, repl: StrView) -> String
    tlen = text.size
    mut buf = String.with_capacity(tlen + 16)
    pos = 0
    last_emit = 0
    while pos <= tlen
      m = find_from(text, pos)
      if m.none?
        break
      end
      s, e = m.unwrap
      if s > last_emit
        buf << text.slice(last_emit, s)
      end
      buf << repl
      last_emit = e
      if e > s
        pos = e
      else
        if e < tlen
          buf.push_byte!(text.byte_at(e))
          last_emit = e + 1
        end
        pos = e + 1
      end
    end
    if last_emit < tlen
      buf << text.slice(last_emit, tlen)
    end
    buf
  end

  pub def split(text: StrView) -> Array[String]
    out = Array[String].new
    tlen = text.size
    pos = 0
    last_emit = 0
    while pos <= tlen
      m = find_from(text, pos)
      if m.none?
        break
      end
      s, e = m.unwrap
      out.push!(text.slice(last_emit, s).to_string)
      last_emit = e
      pos = next_search_pos(pos, s, e)
    end
    out.push!(text.slice(last_emit, tlen).to_string)
    out
  end
end

# ============================================================
# Convenience Module-Scoped Helpers
# ============================================================

pub def compile(pat: StrView) -> Result[Regex, ParseError]
  Regex.compile(pat)
end

pub def is_match?(pat: StrView, text: StrView) -> Bool
  r = Regex.compile(pat)
  match r
    when Ok(re) then re.is_match?(text)
    when Err(e) then false
  end
end

pub def find(pat: StrView, text: StrView) -> Option[RegexMatch]
  r = Regex.compile(pat)
  match r
    when Ok(re) then re.find(text)
    when Err(e) then None
  end
end

pub def find_all(pat: StrView, text: StrView) -> Array[RegexMatch]
  r = Regex.compile(pat)
  match r
    when Ok(re) then re.find_all(text)
    when Err(e) then Array[RegexMatch].new
  end
end

pub def replace_all(pat: StrView, text: StrView, repl: StrView) -> String
  r = Regex.compile(pat)
  match r
    when Ok(re) then re.replace_all(text, repl)
    when Err(e) then text.to_string
  end
end
