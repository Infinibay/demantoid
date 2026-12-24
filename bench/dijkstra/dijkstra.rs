// Classic Graph Benchmark: Dijkstra Shortest Paths (CSR + Binary Min-Heap)
// 20,000 nodes, 120,000 directed edges in CSR adjacency arrays.
// Runs Dijkstra from 5 source nodes, printing total reachable count and distance sum.

#[derive(Clone, Copy)]
struct HeapEntry {
    dist: i64,
    node: i64,
}

#[inline(always)]
fn heap_push(heap: &mut Vec<HeapEntry>, dist: i64, node: i64) {
    let mut idx = heap.len();
    heap.push(HeapEntry { dist, node });
    while idx > 0 {
        let parent = (idx - 1) >> 1;
        if heap[idx].dist < heap[parent].dist {
            heap.swap(idx, parent);
            idx = parent;
        } else {
            break;
        }
    }
}

#[inline(always)]
fn heap_pop(heap: &mut Vec<HeapEntry>) -> HeapEntry {
    let top = heap[0];
    let last = heap.pop().unwrap();
    let len = heap.len();
    if len > 0 {
        heap[0] = last;
        let mut idx = 0usize;
        loop {
            let left = (idx << 1) + 1;
            let right = left + 1;
            let mut smallest = idx;
            if left < len && heap[left].dist < heap[smallest].dist {
                smallest = left;
            }
            if right < len && heap[right].dist < heap[smallest].dist {
                smallest = right;
            }
            if smallest == idx {
                break;
            }
            heap.swap(idx, smallest);
            idx = smallest;
        }
    }
    top
}

fn main() {
    let n: usize = 20_000;
    let deg: usize = 6;
    let m: usize = n * deg;
    let inf: i64 = 0x3FFF_FFFF_FFFF_FFFF;

    let mut row_ptr = Vec::with_capacity(n + 1);
    let mut col_idx = Vec::with_capacity(m);
    let mut weights = Vec::with_capacity(m);
    let mut dist = vec![inf; n];
    let mut heap: Vec<HeapEntry> = Vec::with_capacity(65536);

    let mut state: u64 = 0xCAFEBABE12345678;
    for u in 0..n {
        row_ptr.push(u * deg);
        for _ in 0..deg {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let v = ((state >> 16) % (n as u64)) as usize;
            let w = (((state >> 32) % 1000) + 1) as i64;
            col_idx.push(v);
            weights.push(w);
        }
    }
    row_ptr.push(m);

    let mut total_reachable: i64 = 0;
    let mut total_dist_sum: i64 = 0;

    for run in 0..5 {
        let src = run * 4000;
        for d in dist.iter_mut() {
            *d = inf;
        }
        dist[src] = 0;
        heap.clear();
        heap_push(&mut heap, 0, src as i64);

        while !heap.is_empty() {
            let cur = heap_pop(&mut heap);
            let d = cur.dist;
            let u = cur.node as usize;
            if d > dist[u] {
                continue;
            }
            let start = row_ptr[u];
            let end = row_ptr[u + 1];
            for ei in start..end {
                let v = col_idx[ei];
                let nd = d + weights[ei];
                if nd < dist[v] {
                    dist[v] = nd;
                    heap_push(&mut heap, nd, v as i64);
                }
            }
        }

        for i in 0..n {
            if dist[i] < inf {
                total_reachable += 1;
                total_dist_sum += dist[i];
            }
        }
    }

    println!("{} {}", total_reachable, total_dist_sum);
}
