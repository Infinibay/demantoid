# Classic Graph Benchmark: Dijkstra Shortest Paths (CSR + Binary Min-Heap)
# 20,000 nodes, 120,000 directed edges in CSR adjacency arrays.
# Runs Dijkstra from 5 source nodes, printing total reachable count and distance sum.

module BenchDijkstra

struct HeapEntry
  dist: Int64
  node: Int64
end

def heap_push!(mut heap: Array[HeapEntry], dist: Int64, node: Int64)
  idx = heap.len
  heap.push!(HeapEntry.new(dist: dist, node: node))
  while idx > 0
    parent = (idx - 1) >> 1
    if heap[idx].dist < heap[parent].dist
      tmp = heap[idx]
      heap[idx] = heap[parent]
      heap[parent] = tmp
      idx = parent
    else
      break
    end
  end
end

def heap_pop!(mut heap: Array[HeapEntry]) -> HeapEntry
  top = heap[0]
  last_idx = heap.len - 1
  last = heap[last_idx]
  heap.pop!
  len = heap.len
  if len > 0
    heap[0] = last
    idx = 0
    while true
      left = (idx << 1) + 1
      right = left + 1
      smallest = idx
      if left < len && heap[left].dist < heap[smallest].dist
        smallest = left
      end
      if right < len && heap[right].dist < heap[smallest].dist
        smallest = right
      end
      if smallest == idx
        break
      end
      tmp = heap[idx]
      heap[idx] = heap[smallest]
      heap[smallest] = tmp
      idx = smallest
    end
  end
  top
end

def main
  n = 20_000
  deg = 6
  m = n * deg
  inf = 0x3FFF_FFFF_FFFF_FFFF

  mut row_ptr = Array[Int64].with_capacity((n + 1).to_u64)
  mut col_idx = Array[Int64].with_capacity(m.to_u64)
  mut weights = Array[Int64].with_capacity(m.to_u64)
  mut dist = Array[Int64].with_capacity(n.to_u64)
  mut heap = Array[HeapEntry].with_capacity(65536_u64)

  state: UInt64 = 0xCAFEBABE12345678_u64
  u = 0
  while u < n
    row_ptr.push!(u * deg)
    dist.push!(inf)
    e = 0
    while e < deg
      state = state * 6364136223846793005_u64 + 1442695040888963407_u64
      v = ((state >> 16_u64) % n.to_u64).to_i64
      w = (((state >> 32_u64) % 1000_u64) + 1_u64).to_i64
      col_idx.push!(v)
      weights.push!(w)
      e += 1
    end
    u += 1
  end
  row_ptr.push!(m)

  total_reachable = 0
  total_dist_sum = 0

  run = 0
  while run < 5
    src = run * 4000
    i = 0
    while i < n
      dist[i] = inf
      i += 1
    end
    dist[src] = 0
    heap.clear!
    heap_push!(mut heap, 0, src)

    while heap.len > 0
      cur = heap_pop!(mut heap)
      d = cur.dist
      cur_u = cur.node
      if d > dist[cur_u]
        next
      end
      start = row_ptr[cur_u]
      stop = row_ptr[cur_u + 1]
      ei = start
      while ei < stop
        v = col_idx[ei]
        nd = d + weights[ei]
        if nd < dist[v]
          dist[v] = nd
          heap_push!(mut heap, nd, v)
        end
        ei += 1
      end
    end

    i = 0
    while i < n
      if dist[i] < inf
        total_reachable += 1
        total_dist_sum += dist[i]
      end
      i += 1
    end
    run += 1
  end

  puts "#{total_reachable} #{total_dist_sum}"
end
