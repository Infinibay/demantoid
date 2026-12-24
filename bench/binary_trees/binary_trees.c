/* Computer Language Benchmarks Game: binary-trees (arena-backed)
 * Allocates, traverses, and frees complete binary trees up to depth 16.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    int32_t left;
    int32_t right;
} Node;

typedef struct {
    Node *data;
    int32_t len;
    int32_t cap;
} Arena;

static void arena_init(Arena *a, int32_t cap) {
    a->data = (Node *)malloc((size_t)cap * sizeof(Node));
    a->len = 0;
    a->cap = cap;
}

static void arena_free(Arena *a) {
    free(a->data);
}

static int32_t make_tree(Arena *a, int depth) {
    int32_t idx = a->len++;
    if (depth == 0) {
        a->data[idx].left = -1;
        a->data[idx].right = -1;
        return idx;
    }
    int32_t l = make_tree(a, depth - 1);
    int32_t r = make_tree(a, depth - 1);
    a->data[idx].left = l;
    a->data[idx].right = r;
    return idx;
}

static int64_t check_tree(const Arena *a, int32_t idx) {
    int32_t l = a->data[idx].left;
    if (l < 0) {
        return 1;
    }
    return 1 + check_tree(a, l) + check_tree(a, a->data[idx].right);
}

int main(void) {
    const int min_depth = 4;
    const int max_depth = 16;
    const int stretch_depth = max_depth + 1;

    {
        Arena stretch;
        arena_init(&stretch, (1 << (stretch_depth + 1)));
        int32_t root = make_tree(&stretch, stretch_depth);
        printf("stretch tree of depth %d\t check: %lld\n",
               stretch_depth, (long long)check_tree(&stretch, root));
        arena_free(&stretch);
    }

    Arena long_lived;
    arena_init(&long_lived, (1 << (max_depth + 1)));
    int32_t long_root = make_tree(&long_lived, max_depth);

    for (int depth = min_depth; depth <= max_depth; depth += 2) {
        int iterations = 1 << (max_depth - depth + min_depth);
        int64_t check = 0;
        int32_t cap = (1 << (depth + 1));
        for (int i = 0; i < iterations; i++) {
            Arena a;
            arena_init(&a, cap);
            int32_t root = make_tree(&a, depth);
            check += check_tree(&a, root);
            arena_free(&a);
        }
        printf("%d\t trees of depth %d\t check: %lld\n",
               iterations, depth, (long long)check);
    }

    printf("long lived tree of depth %d\t check: %lld\n",
           max_depth, (long long)check_tree(&long_lived, long_root));
    arena_free(&long_lived);
    return 0;
}
