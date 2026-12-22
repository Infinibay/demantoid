# Demantoid Standard Library — Myers Line Diff & Unified Diff

module StdDiff

# ============================================================
# Verified Diff Window & Bound Kernels (Lean 4 Proved)
# ============================================================

pub verified total def diff_max_edits(na: Int64, nb: Int64) -> res: Int64
  requires na >= 0 && nb >= 0 && na <= 1000000000 && nb <= 1000000000
  ensures  res == na + nb && res >= na && res >= nb

  na + nb
end

pub verified total def diff_hunk_start(idx: Int64, context: Int64) -> res: Int64
  requires idx >= 0 && idx <= 1000000000
  requires context >= 0 && context <= 1000000000
  ensures  res >= 0 && res <= idx

  if idx > context
    idx - context
  else
    0
  end
end

pub verified total def diff_hunk_end(idx: Int64, context: Int64, total: Int64) -> res: Int64
  requires idx >= 0 && idx <= total && total <= 1000000000
  requires context >= 0 && context <= 1000000000
  ensures  res >= idx && res <= total

  if idx + context < total
    idx + context
  else
    total
  end
end

# ============================================================
# Diff Operation Enum
# ============================================================

pub enum DiffOp = Equal(String) | Delete(String) | Insert(String)

def diff_split_lines(text: Str) -> Array[String]
  out = Array[String].new
  len = text.size.to_int
  return out if len == 0
  pos = 0
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw = if nl < 0 then rest else rest.slice(0, nl) end
    out.push!(raw.strip_suffix("\r").to_string)
    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

# ============================================================
# Myers Shortest Edit Script (O((N+M)D) Line Diff)
# ============================================================

pub def diff_lines(a: Str, b: Str) -> Array[DiffOp]
  la = diff_split_lines(a)
  lb = diff_split_lines(b)
  n = la.size.to_int
  m = lb.size.to_int

  out = Array[DiffOp].new
  if n == 0
    j = 0
    while j < m
      out.push!(DiffOp::Insert(lb[j].to_string))
      j += 1
    end
    return out
  end
  if m == 0
    i = 0
    while i < n
      out.push!(DiffOp::Delete(la[i].to_string))
      i += 1
    end
    return out
  end

  max_d = n + m
  v_len = 2 * max_d + 1
  offset = max_d
  v = Array[Int64].with_capacity(v_len.to_u64)
  i = 0
  while i < v_len
    v.push!(0)
    i += 1
  end

  trace = Array[Array[Int64]].new
  final_d = max_d
  d = 0
  found = false

  while d <= max_d && !found
    k = -d
    while k <= d
      x = if k == -d || (k != d && v[offset + k - 1] < v[offset + k + 1])
        v[offset + k + 1]
      else
        v[offset + k - 1] + 1
      end
      y = x - k
      while x < n && y < m && la[x] == lb[y]
        x += 1
        y += 1
      end
      v[offset + k] = x
      if x >= n && y >= m
        found = true
      end
      k += 2
    end

    # Snapshot only the active band [-d .. d] (2*d + 1 entries)
    snap = Array[Int64].with_capacity((2 * d + 1).to_u64)
    sk = -d
    while sk <= d
      snap.push!(v[offset + sk])
      sk += 1
    end
    trace.push!(take snap)

    if found
      final_d = d
      break
    end
    d += 1
  end

  # Backtrack from (n, m) to (0, 0)
  rev_ops = Array[DiffOp].with_capacity((n + m).to_u64)
  x = n
  y = m
  cur_d = final_d

  while cur_d > 0
    prev_snap = trace[cur_d - 1]
    prev_off = cur_d - 1
    k = x - y
    prev_k = if k == -cur_d || (k != cur_d && prev_snap[prev_off + k - 1] < prev_snap[prev_off + k + 1])
      k + 1
    else
      k - 1
    end
    prev_x = prev_snap[prev_off + prev_k]
    prev_y = prev_x - prev_k

    while x > prev_x && y > prev_y
      rev_ops.push!(DiffOp::Equal(la[x - 1].to_string))
      x -= 1
      y -= 1
    end

    if x == prev_x
      rev_ops.push!(DiffOp::Insert(lb[prev_y].to_string))
    else
      rev_ops.push!(DiffOp::Delete(la[prev_x].to_string))
    end
    x = prev_x
    y = prev_y
    cur_d -= 1
  end

  while x > 0 && y > 0
    rev_ops.push!(DiffOp::Equal(la[x - 1].to_string))
    x -= 1
    y -= 1
  end

  # Reverse into forward order
  ri = rev_ops.size.to_int - 1
  while ri >= 0
    op = match rev_ops[ri]
      when DiffOp::Equal(s) then DiffOp::Equal(s.to_string)
      when DiffOp::Delete(s) then DiffOp::Delete(s.to_string)
      when DiffOp::Insert(s) then DiffOp::Insert(s.to_string)
    end
    out.push!(op)
    ri -= 1
  end
  out
end

pub def diff_edit_distance_lines(a: Str, b: Str) -> Int64
  ops = diff_lines(a, b)
  n = ops.size.to_int
  edits = 0
  i = 0
  while i < n
    is_edit = match ops[i]
      when DiffOp::Equal(s) then false
      when DiffOp::Delete(s) then true
      when DiffOp::Insert(s) then true
    end
    if is_edit
      edits += 1
    end
    i += 1
  end
  edits
end

# ============================================================
# Unified Diff Formatter (POSIX `diff -u` style)
# ============================================================

def diff_op_is_equal?(op: DiffOp) -> Bool
  match op
    when DiffOp::Equal(s) then true
    when DiffOp::Delete(s) then false
    when DiffOp::Insert(s) then false
  end
end

pub def diff_unified(a: Str, b: Str, label_a: Str, label_b: Str, context: Int64) -> String
  ops = diff_lines(a, b)
  n = ops.size.to_int
  ctx = if context < 0 then 0 else context end

  # Track 1-based line numbers before each op
  old_line = Array[Int64].with_capacity((n + 1).to_u64)
  new_line = Array[Int64].with_capacity((n + 1).to_u64)
  ol = 1
  nl = 1
  has_changes = false
  i = 0
  while i < n
    old_line.push!(ol)
    new_line.push!(nl)
    kind = match ops[i]
      when DiffOp::Equal(s) then 0
      when DiffOp::Delete(s) then 1
      when DiffOp::Insert(s) then 2
    end
    if kind == 0
      ol += 1
      nl += 1
    elsif kind == 1
      ol += 1
      has_changes = true
    else
      nl += 1
      has_changes = true
    end
    i += 1
  end
  old_line.push!(ol)
  new_line.push!(nl)

  return "" if !has_changes

  buf = StringBuf.with_capacity(256_u64)
  buf << "--- "
  buf << label_a
  buf << "\n+++ "
  buf << label_b
  buf << "\n"

  # Collect hunk intervals [h_start, h_end) in ops
  i = 0
  while i < n
    # Skip leading equal lines
    while i < n && diff_op_is_equal?(ops[i])
      i += 1
    end
    break if i >= n

    h_start = diff_hunk_start(i, ctx)
    h_end = diff_hunk_end(i + 1, ctx, n)

    # Extend hunk across nearby changes
    scan = i + 1
    while scan < n
      if !diff_op_is_equal?(ops[scan])
        cand_start = diff_hunk_start(scan, ctx)
        if cand_start <= h_end
          h_end = diff_hunk_end(scan + 1, ctx, n)
        else
          break
        end
      end
      scan += 1
    end

    # Count old and new lines in [h_start, h_end)
    old_cnt = 0
    new_cnt = 0
    k = h_start
    while k < h_end
      kind = match ops[k]
        when DiffOp::Equal(s) then 0
        when DiffOp::Delete(s) then 1
        when DiffOp::Insert(s) then 2
      end
      if kind == 0
        old_cnt += 1
        new_cnt += 1
      elsif kind == 1
        old_cnt += 1
      else
        new_cnt += 1
      end
      k += 1
    end

    old_start = if old_cnt == 0 then old_line[h_start] - 1 else old_line[h_start] end
    new_start = if new_cnt == 0 then new_line[h_start] - 1 else new_line[h_start] end
    if old_start < 0
      old_start = 0
    end
    if new_start < 0
      new_start = 0
    end

    buf << "@@ -#{old_start},#{old_cnt} +#{new_start},#{new_cnt} @@\n"

    k = h_start
    while k < h_end
      match ops[k]
        when DiffOp::Equal(s)
          buf.push_byte!(32_u8)
          buf << s
          buf.push_byte!(10_u8)
        when DiffOp::Delete(s)
          buf.push_byte!(45_u8)
          buf << s
          buf.push_byte!(10_u8)
        when DiffOp::Insert(s)
          buf.push_byte!(43_u8)
          buf << s
          buf.push_byte!(10_u8)
      end
      k += 1
    end

    i = h_end
  end

  buf.freeze
end
