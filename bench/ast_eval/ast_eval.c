/* Arena-based AST Expression Evaluator Benchmark (7-variant enum, 5,000,000 evals) */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef enum {
    EXPR_LIT = 0,
    EXPR_NEG = 1,
    EXPR_ADD = 2,
    EXPR_SUB = 3,
    EXPR_MUL = 4,
    EXPR_DIV = 5,
    EXPR_IFZERO = 6
} ExprKind;

typedef struct {
    ExprKind kind;
    int64_t val;
    int32_t a;
    int32_t b;
    int32_t c;
} Expr;

static int64_t eval_expr(const Expr *arena, int32_t idx) {
    const Expr *e = &arena[idx];
    switch (e->kind) {
        case EXPR_LIT:
            return e->val;
        case EXPR_NEG:
            return -eval_expr(arena, e->a);
        case EXPR_ADD:
            return eval_expr(arena, e->a) + eval_expr(arena, e->b);
        case EXPR_SUB:
            return eval_expr(arena, e->a) - eval_expr(arena, e->b);
        case EXPR_MUL:
            return eval_expr(arena, e->a) * eval_expr(arena, e->b);
        case EXPR_DIV: {
            int64_t l = eval_expr(arena, e->a);
            int64_t r = eval_expr(arena, e->b);
            if (r == 0) return l;
            return l / r;
        }
        case EXPR_IFZERO: {
            int64_t cond = eval_expr(arena, e->a);
            if (cond == 0) {
                return eval_expr(arena, e->b);
            } else {
                return eval_expr(arena, e->c);
            }
        }
    }
    return 0;
}

static inline Expr mk_lit(int64_t v) { Expr e = {EXPR_LIT, v, 0, 0, 0}; return e; }
static inline Expr mk_neg(int32_t a) { Expr e = {EXPR_NEG, 0, a, 0, 0}; return e; }
static inline Expr mk_add(int32_t a, int32_t b) { Expr e = {EXPR_ADD, 0, a, b, 0}; return e; }
static inline Expr mk_sub(int32_t a, int32_t b) { Expr e = {EXPR_SUB, 0, a, b, 0}; return e; }
static inline Expr mk_mul(int32_t a, int32_t b) { Expr e = {EXPR_MUL, 0, a, b, 0}; return e; }
static inline Expr mk_div(int32_t a, int32_t b) { Expr e = {EXPR_DIV, 0, a, b, 0}; return e; }
static inline Expr mk_ifz(int32_t a, int32_t b, int32_t c) { Expr e = {EXPR_IFZERO, 0, a, b, c}; return e; }

int main(void) {
    Expr arena[20];
    /* Leaves (mutated per iteration): 0, 1, 2 */
    arena[0] = mk_lit(1);
    arena[1] = mk_lit(2);
    arena[2] = mk_lit(3);
    /* Constants */
    arena[3] = mk_lit(7);
    arena[4] = mk_lit(5);
    arena[5] = mk_lit(3);
    /* Expression DAG/tree exercising all 7 variants */
    arena[6]  = mk_add(0, 3);         /* x + 7 */
    arena[7]  = mk_sub(1, 4);         /* y - 5 */
    arena[8]  = mk_mul(6, 7);         /* (x + 7) * (y - 5) */
    arena[9]  = mk_neg(8);            /* -((x + 7) * (y - 5)) */
    arena[10] = mk_add(2, 5);         /* z + 3 */
    arena[11] = mk_div(9, 10);        /* neg / (z + 3) */
    arena[12] = mk_sub(0, 1);         /* x - y */
    arena[13] = mk_mul(11, 6);        /* div * (x + 7) */
    arena[14] = mk_add(13, 2);        /* mul + z */
    arena[15] = mk_sub(10, 7);        /* (z + 3) - (y - 5) */
    arena[16] = mk_ifz(12, 14, 15);   /* if (x - y == 0) then 14 else 15 */
    arena[17] = mk_add(16, 11);       /* ifz + div */
    arena[18] = mk_mul(17, 5);        /* (ifz + div) * 3 */
    arena[19] = mk_sub(18, 9);        /* root */

    int64_t checksum = 0;
    for (int64_t i = 0; i < 5000000; i++) {
        int64_t x = (i & 63) - 32;
        int64_t y = ((i >> 2) & 63) - 32;
        int64_t z = ((i >> 4) & 31) + 1;
        arena[0] = mk_lit(x);
        arena[1] = mk_lit(y);
        arena[2] = mk_lit(z);
        int64_t res = eval_expr(arena, 19);
        checksum += res;
    }

    printf("%lld\n", (long long)checksum);
    return 0;
}
