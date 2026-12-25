# Demantoid Standard Library — Unified Structured Data DOM (ValueArena)
# Shared O(1) indexed arena representation across JSON, TOML, and YAML.

module StdDataValue

import std.prelude
import std.col.map

# ============================================================
# Formally Verified Arena Index & Tag Kernels
# ============================================================

pub verified total def arena_valid_id?(id: Int64, count: Int64) -> res: Bool
  requires count >= 0
  ensures  res == (id >= 0 && id < count)

  id >= 0 && id < count
end

pub verified total def arena_next_id(count: Int64) -> res: Int64
  requires count >= 0 && count < Int64::MAX
  ensures  res == count && res >= 0

  count
end

# ============================================================
# 1. ValueKind
# ============================================================

pub enum ValueKind = Null | Bool | Int | Float | Str | Array | Object

impl Equatable for ValueKind
  pub def equals?(other: Self) -> Bool
    match self
      when ValueKind::Null
        match other
          when ValueKind::Null then true
          when _ then false
        end
      when ValueKind::Bool
        match other
          when ValueKind::Bool then true
          when _ then false
        end
      when ValueKind::Int
        match other
          when ValueKind::Int then true
          when _ then false
        end
      when ValueKind::Float
        match other
          when ValueKind::Float then true
          when _ then false
        end
      when ValueKind::Str
        match other
          when ValueKind::Str then true
          when _ then false
        end
      when ValueKind::Array
        match other
          when ValueKind::Array then true
          when _ then false
        end
      when ValueKind::Object
        match other
          when ValueKind::Object then true
          when _ then false
        end
    end
  end
end

impl Printable for ValueKind
  pub def to_s -> String
    match self
      when ValueKind::Null then "null"
      when ValueKind::Bool then "bool"
      when ValueKind::Int then "int"
      when ValueKind::Float then "float"
      when ValueKind::Str then "str"
      when ValueKind::Array then "array"
      when ValueKind::Object then "object"
    end
  end
end

# ============================================================
# 2. ValueNode & ValueArena (O(1) Object Lookup via Map)
# ============================================================

pub struct ValueNode
  kind: ValueKind
  bool_val: Bool
  int_val: Int64
  float_val: Float64
  str_val: String
  elems: Array[Int64]
  obj_keys: Array[String]
  obj_map: Map[String, Int64]
end

def empty_node(kind: ValueKind) -> ValueNode
  ValueNode.new(
    kind: kind,
    bool_val: false,
    int_val: 0,
    float_val: 0.0,
    str_val: "",
    elems: Array[Int64].new,
    obj_keys: Array[String].new,
    obj_map: Map[String, Int64].with_capacity(0)
  )
end

def parse_nonneg_index(seg: StrView) -> Int64
  len = seg.size
  return -1 if len == 0
  if len > 1 && seg.byte_at(0) == 48_u8
    return -1
  end
  acc = 0
  i = 0
  while i < len
    b = seg.byte_at(i)
    return -1 if b < 48_u8 || b > 57_u8
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  acc
end

pub struct ValueArena
  nodes: Array[ValueNode]
  root: Int64
end

impl ValueArena
  pub def new -> ValueArena
    ValueArena.new(nodes: Array[ValueNode].new, root: -1)
  end

  pub def with_capacity(n: Int64) -> ValueArena
    cap = if n <= 0 then 0_u64 else n.to_u64 end
    ValueArena.new(nodes: Array[ValueNode].with_capacity(cap), root: -1)
  end

  pub def size -> Int64
    @nodes.size.to_int
  end

  pub def len -> Int64
    @nodes.size.to_int
  end

  pub def empty? -> Bool
    @nodes.empty?
  end

  pub def set_root!(id: Int64)
    @root = id
  end

  # --- Builders ---

  pub def add_null! -> Int64
    id = @nodes.size.to_int
    @nodes.push!(empty_node(ValueKind::Null))
    id
  end

  pub def add_bool!(v: Bool) -> Int64
    id = @nodes.size.to_int
    @nodes.push!(ValueNode.new(
      kind: ValueKind::Bool,
      bool_val: v,
      int_val: 0,
      float_val: 0.0,
      str_val: "",
      elems: Array[Int64].new,
      obj_keys: Array[String].new,
      obj_map: Map[String, Int64].with_capacity(0)
    ))
    id
  end

  pub def add_int!(v: Int64) -> Int64
    id = @nodes.size.to_int
    @nodes.push!(ValueNode.new(
      kind: ValueKind::Int,
      bool_val: false,
      int_val: v,
      float_val: v.to_f64,
      str_val: "",
      elems: Array[Int64].new,
      obj_keys: Array[String].new,
      obj_map: Map[String, Int64].with_capacity(0)
    ))
    id
  end

  pub def add_float!(v: Float64) -> Int64
    id = @nodes.size.to_int
    @nodes.push!(ValueNode.new(
      kind: ValueKind::Float,
      bool_val: false,
      int_val: 0,
      float_val: v,
      str_val: "",
      elems: Array[Int64].new,
      obj_keys: Array[String].new,
      obj_map: Map[String, Int64].with_capacity(0)
    ))
    id
  end

  pub def add_str!(v: StrView) -> Int64
    id = @nodes.size.to_int
    @nodes.push!(ValueNode.new(
      kind: ValueKind::Str,
      bool_val: false,
      int_val: 0,
      float_val: 0.0,
      str_val: v.to_string,
      elems: Array[Int64].new,
      obj_keys: Array[String].new,
      obj_map: Map[String, Int64].with_capacity(0)
    ))
    id
  end

  pub def add_array! -> Int64
    id = @nodes.size.to_int
    @nodes.push!(empty_node(ValueKind::Array))
    id
  end

  pub def add_object! -> Int64
    id = @nodes.size.to_int
    @nodes.push!(empty_node(ValueKind::Object))
    id
  end

  pub def array_push!(arr_id: Int64, child_id: Int64)
    return if arr_id < 0 || arr_id >= @nodes.size.to_int
    match @nodes[arr_id].kind
      when ValueKind::Array
        @nodes[arr_id].elems.push!(child_id)
      when _
        return
    end
  end

  pub def object_set!(obj_id: Int64, key: StrView, val_id: Int64)
    return if obj_id < 0 || obj_id >= @nodes.size.to_int
    match @nodes[obj_id].kind
      when ValueKind::Object
        ks = key.to_string
        if !@nodes[obj_id].obj_map.has?(key)
          @nodes[obj_id].obj_keys.push!(ks.clone)
        end
        @nodes[obj_id].obj_map.set!(ks, val_id)
      when _
        return
    end
  end

  # --- Readers ---

  pub def kind(id: Int64) -> ValueKind
    return ValueKind::Null if id < 0 || id >= @nodes.size.to_int
    @nodes[id].kind
  end

  pub def is_null?(id: Int64) -> Bool
    return true if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Null then true
      when _ then false
    end
  end

  pub def null?(id: Int64) -> Bool
    is_null?(id)
  end

  pub def as_bool(id: Int64) -> Option[Bool]
    return None if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Bool then Some(@nodes[id].bool_val)
      when _ then None
    end
  end

  pub def as_int(id: Int64) -> Option[Int64]
    return None if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Int then Some(@nodes[id].int_val)
      when _ then None
    end
  end

  pub def as_float(id: Int64) -> Option[Float64]
    return None if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Float then Some(@nodes[id].float_val)
      when _ then None
    end
  end

  pub def as_number(id: Int64) -> Option[Float64]
    return None if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Float then Some(@nodes[id].float_val)
      when ValueKind::Int then Some(@nodes[id].int_val.to_f64)
      when _ then None
    end
  end

  pub def as_str(id: Int64) -> Option[StrView]
    return None if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Str then Some(@nodes[id].str_val.as_str)
      when _ then None
    end
  end

  pub def array_len(id: Int64) -> Int64
    return 0 if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Array then @nodes[id].elems.size.to_int
      when _ then 0
    end
  end

  pub def array_at(id: Int64, idx: Int64) -> Option[Int64]
    return None if id < 0 || id >= @nodes.size.to_int || idx < 0
    match @nodes[id].kind
      when ValueKind::Array
        if idx < @nodes[id].elems.size.to_int
          Some(@nodes[id].elems[idx])
        else
          None
        end
      when _
        None
    end
  end

  pub def object_len(id: Int64) -> Int64
    return 0 if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Object then @nodes[id].obj_keys.size.to_int
      when _ then 0
    end
  end

  pub def object_get(id: Int64, key: StrView) -> Option[Int64]
    return None if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Object
        @nodes[id].obj_map.get(key)
      when _
        None
    end
  end

  pub def object_has?(id: Int64, key: StrView) -> Bool
    return false if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Object
        @nodes[id].obj_map.has?(key)
      when _
        false
    end
  end

  pub def object_keys(id: Int64) -> Array[String]
    out = Array[String].new
    return out if id < 0 || id >= @nodes.size.to_int
    match @nodes[id].kind
      when ValueKind::Object
        n = @nodes[id].obj_keys.size.to_int
        i = 0
        while i < n
          out.push!(@nodes[id].obj_keys[i].clone)
          i += 1
        end
        out
      when _
        out
    end
  end

  # Navigates dot-separated paths (e.g. "server.tls.port" or "items.0.name") in O(depth).
  pub def path(id: Int64, dot_path: StrView) -> Option[Int64]
    return None if id < 0 || id >= @nodes.size.to_int
    return Some(id) if dot_path.empty?
    cur = id
    rest = dot_path
    while !rest.empty?
      dot = rest.find_char('.')
      seg = if d = dot then rest.slice(0, d) else rest end
      nxt = match kind(cur)
        when ValueKind::Object
          object_get(cur, seg)
        when ValueKind::Array
          idx = parse_nonneg_index(seg)
          if idx >= 0 then array_at(cur, idx) else None end
        when _
          None
      end
      if next_id = nxt
        cur = next_id
      else
        return None
      end
      if d = dot
        rest = rest.slice(d + 1, rest.size)
      else
        break
      end
    end
    Some(cur)
  end

  # --- Ergonomic Field Helpers (used by `#[derive(Serialize, Deserialize)]` & app code) ---

  pub def obj_set_str!(obj_id: Int64, key: StrView, val: StrView)
    vid = add_str!(val)
    object_set!(obj_id, key, vid)
  end

  pub def obj_set_int!(obj_id: Int64, key: StrView, val: Int64)
    vid = add_int!(val)
    object_set!(obj_id, key, vid)
  end

  pub def obj_set_float!(obj_id: Int64, key: StrView, val: Float64)
    vid = add_float!(val)
    object_set!(obj_id, key, vid)
  end

  pub def obj_set_bool!(obj_id: Int64, key: StrView, val: Bool)
    vid = add_bool!(val)
    object_set!(obj_id, key, vid)
  end

  pub def obj_set_null!(obj_id: Int64, key: StrView)
    vid = add_null!
    object_set!(obj_id, key, vid)
  end

  pub def obj_get_str(obj_id: Int64, key: StrView) -> Option[String]
    id_opt = object_get(obj_id, key)
    return None if id_opt.none?
    s_opt = as_str(id_opt.unwrap)
    if s_opt.some?
      Some(s_opt.unwrap.to_string)
    else
      None
    end
  end

  pub def obj_get_int(obj_id: Int64, key: StrView) -> Option[Int64]
    id_opt = object_get(obj_id, key)
    return None if id_opt.none?
    as_int(id_opt.unwrap)
  end

  pub def obj_get_float(obj_id: Int64, key: StrView) -> Option[Float64]
    id_opt = object_get(obj_id, key)
    return None if id_opt.none?
    as_number(id_opt.unwrap)
  end

  pub def obj_get_bool(obj_id: Int64, key: StrView) -> Option[Bool]
    id_opt = object_get(obj_id, key)
    return None if id_opt.none?
    as_bool(id_opt.unwrap)
  end
end
