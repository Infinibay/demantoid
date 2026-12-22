/* Real C11 Library Demo for Demantoid C FFI (`programs/16_c_ffi_library.dm`)
 *
 * Exposes:
 *  1. An opaque heap-allocated C handle (`DmDemoCounter*`) with lifecycle functions.
 *  2. A C ABI value/pointer struct (`DmDemoVec2`) matching `#[repr(C)] struct Vec2C`.
 */

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct DmDemoCounter {
    int64_t value;
    int64_t step;
    char label[64];
} DmDemoCounter;

typedef struct DmDemoVec2 {
    double x;
    double y;
} DmDemoVec2;

DmDemoCounter *dm_demo_counter_create(const char *label, int64_t initial, int64_t step) {
    DmDemoCounter *c = (DmDemoCounter *)malloc(sizeof(DmDemoCounter));
    if (!c) return NULL;
    c->value = initial;
    c->step = step;
    if (label) {
        size_t n = strlen(label);
        if (n >= sizeof(c->label)) n = sizeof(c->label) - 1;
        memcpy(c->label, label, n);
        c->label[n] = '\0';
    } else {
        c->label[0] = '\0';
    }
    return c;
}

int64_t dm_demo_counter_inc(DmDemoCounter *c) {
    if (!c) return 0;
    c->value += c->step;
    return c->value;
}

int64_t dm_demo_counter_add(DmDemoCounter *c, int64_t delta) {
    if (!c) return 0;
    c->value += delta;
    return c->value;
}

int64_t dm_demo_counter_get(const DmDemoCounter *c) {
    if (!c) return 0;
    return c->value;
}

const char *dm_demo_counter_label(const DmDemoCounter *c) {
    if (!c) return "";
    return c->label;
}

void dm_demo_counter_free(DmDemoCounter *c) {
    free(c);
}

double vec2_dot(const DmDemoVec2 *a, const DmDemoVec2 *b) {
    return a->x * b->x + a->y * b->y;
}

void vec2_scale(DmDemoVec2 *v, double factor) {
    v->x *= factor;
    v->y *= factor;
}

DmDemoVec2 vec2_add(const DmDemoVec2 *a, const DmDemoVec2 *b) {
    DmDemoVec2 out = { a->x + b->x, a->y + b->y };
    return out;
}
