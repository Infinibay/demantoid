/* Classic Graph Benchmark: Dijkstra Shortest Paths (CSR + Binary Min-Heap)
 * 20,000 nodes, 120,000 directed edges in CSR adjacency arrays.
 * Runs Dijkstra from 5 source nodes, printing total reachable count and distance sum.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    int64_t dist;
    int64_t node;
} HeapEntry;

static inline void heap_push(HeapEntry **heap_ptr, int64_t *len_ptr, int64_t *cap_ptr, int64_t dist, int64_t node) {
    int64_t len = *len_ptr;
    if (len >= *cap_ptr) {
        int64_t new_cap = (*cap_ptr) * 2;
        *heap_ptr = (HeapEntry *)realloc(*heap_ptr, (size_t)new_cap * sizeof(HeapEntry));
        *cap_ptr = new_cap;
    }
    HeapEntry *heap = *heap_ptr;
    int64_t idx = len;
    heap[idx].dist = dist;
    heap[idx].node = node;
    *len_ptr = len + 1;

    while (idx > 0) {
        int64_t parent = (idx - 1) >> 1;
        if (heap[idx].dist < heap[parent].dist) {
            HeapEntry tmp = heap[idx];
            heap[idx] = heap[parent];
            heap[parent] = tmp;
            idx = parent;
        } else {
            break;
        }
    }
}

static inline HeapEntry heap_pop(HeapEntry *heap, int64_t *len_ptr) {
    HeapEntry top = heap[0];
    int64_t len = *len_ptr - 1;
    *len_ptr = len;
    if (len > 0) {
        heap[0] = heap[len];
        int64_t idx = 0;
        for (;;) {
            int64_t left = (idx << 1) + 1;
            int64_t right = left + 1;
            int64_t smallest = idx;
            if (left < len && heap[left].dist < heap[smallest].dist) {
                smallest = left;
            }
            if (right < len && heap[right].dist < heap[smallest].dist) {
                smallest = right;
            }
            if (smallest == idx) break;
            HeapEntry tmp = heap[idx];
            heap[idx] = heap[smallest];
            heap[smallest] = tmp;
            idx = smallest;
        }
    }
    return top;
}

int main(void) {
    const int64_t n = 20000;
    const int64_t deg = 6;
    const int64_t m = n * deg;
    const int64_t inf = 0x3FFFFFFFFFFFFFFFLL;

    int64_t *row_ptr = (int64_t *)malloc((size_t)(n + 1) * sizeof(int64_t));
    int64_t *col_idx = (int64_t *)malloc((size_t)m * sizeof(int64_t));
    int64_t *weights = (int64_t *)malloc((size_t)m * sizeof(int64_t));
    int64_t *dist = (int64_t *)malloc((size_t)n * sizeof(int64_t));

    int64_t heap_cap = 65536;
    HeapEntry *heap = (HeapEntry *)malloc((size_t)heap_cap * sizeof(HeapEntry));
    if (!row_ptr || !col_idx || !weights || !dist || !heap) return 1;

    uint64_t state = 0xCAFEBABE12345678ULL;
    for (int64_t u = 0; u < n; u++) {
        row_ptr[u] = u * deg;
        for (int64_t e = 0; e < deg; e++) {
            state = state * 6364136223846793005ULL + 1442695040888963407ULL;
            int64_t v = (int64_t)((state >> 16) % (uint64_t)n);
            int64_t w = (int64_t)(((state >> 32) % 1000ULL) + 1ULL);
            col_idx[u * deg + e] = v;
            weights[u * deg + e] = w;
        }
    }
    row_ptr[n] = m;

    int64_t total_reachable = 0;
    int64_t total_dist_sum = 0;

    for (int64_t run = 0; run < 5; run++) {
        int64_t src = run * 4000;
        for (int64_t i = 0; i < n; i++) dist[i] = inf;
        dist[src] = 0;

        int64_t heap_len = 0;
        heap_push(&heap, &heap_len, &heap_cap, 0, src);

        while (heap_len > 0) {
            HeapEntry cur = heap_pop(heap, &heap_len);
            int64_t d = cur.dist;
            int64_t u = cur.node;
            if (d > dist[u]) continue;

            int64_t start = row_ptr[u];
            int64_t end = row_ptr[u + 1];
            for (int64_t ei = start; ei < end; ei++) {
                int64_t v = col_idx[ei];
                int64_t nd = d + weights[ei];
                if (nd < dist[v]) {
                    dist[v] = nd;
                    heap_push(&heap, &heap_len, &heap_cap, nd, v);
                }
            }
        }

        for (int64_t i = 0; i < n; i++) {
            if (dist[i] < inf) {
                total_reachable++;
                total_dist_sum += dist[i];
            }
        }
    }

    printf("%lld %lld\n", (long long)total_reachable, (long long)total_dist_sum);
    free(row_ptr);
    free(col_idx);
    free(weights);
    free(dist);
    free(heap);
    return 0;
}
