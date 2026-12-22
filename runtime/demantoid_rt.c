#if defined(__linux__) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE
#endif
#ifndef _POSIX_C_SOURCE
#define _POSIX_C_SOURCE 200809L
#endif

#include <math.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#if !defined(DM_NO_THREADS) && (defined(__unix__) || defined(__APPLE__) || defined(_POSIX_THREADS))
#define DM_HAS_PTHREADS 1
#include <pthread.h>
#include <unistd.h>
#else
#define DM_HAS_PTHREADS 0
#endif

/* ============================================================================
 * Demantoid Runtime (C11) — x86, x86-64, ARM32, ARM64
 * Implements:
 *   - 24B (64-bit) / 12B (32-bit) DmString ABI (SSO + free '\0' + Static + Arc + Region)
 *   - DmStr (16B / 8B borrowed 2nd-class view)
 *   - DmStringBuf (mutable builder with O(1) freeze)
 *   - DmArray (generic growable dynamic array)
 *   - DmPool + DmHandle (8B generational pool for graphs & trees)
 *   - DmRegion (scoped bump-allocator arena)
 *   - IO, File, and Design-by-Contract failure handler
 * ========================================================================== */

#define DM_STR_SIZE (sizeof(void *) * 3)
#define DM_SSO_MAX  (DM_STR_SIZE - 1)
#define DM_TAG_STATIC 0x80u
#define DM_TAG_HEAP   0x81u
#define DM_TAG_REGION 0x82u

#if defined(__GNUC__) || defined(__clang__)
#define DM_LIKELY(x)   __builtin_expect(!!(x), 1)
#define DM_UNLIKELY(x) __builtin_expect(!!(x), 0)
#define DM_NOINLINE    __attribute__((noinline))
#define DM_COLD        __attribute__((cold))
#else
#define DM_LIKELY(x)   (x)
#define DM_UNLIKELY(x) (x)
#define DM_NOINLINE
#define DM_COLD
#endif

static inline bool dm_is_ascii_space(unsigned char c) {
    return c == ' ' || (unsigned int)(c - '\t') <= 4u;
}

static DM_NOINLINE DM_COLD void dm_str_oob_abort(size_t idx, size_t len) {
    fprintf(stderr, "demantoid: byte index %zu out of bounds (len=%zu)\n", idx, len);
    abort();
}

static DM_NOINLINE DM_COLD void dm_array_oob_abort(size_t idx, size_t len) {
    fprintf(stderr, "demantoid: Array index %zu out of bounds (size=%zu)\n", idx, len);
    abort();
}

typedef struct {
    uint8_t raw[DM_STR_SIZE];
} DmString;

typedef struct {
    const char *ptr;
    size_t len;
} DmStr;

_Static_assert(sizeof(DmString) == sizeof(void *) * 3, "DmString must be 3 pointer words");

typedef struct {
    _Atomic size_t rc;
    size_t cap;
} DmHeapStrHeader;

static inline void dm_str_write_ptr_len(DmString *s, const char *ptr, size_t len, uint8_t tag) {
    memset(s->raw, 0, DM_STR_SIZE);
    memcpy(s->raw, &ptr, sizeof(void *));
    memcpy(s->raw + sizeof(void *), &len, sizeof(size_t));
    s->raw[DM_SSO_MAX] = tag;
}

static inline void dm_str_read_ptr_len(const DmString *s, const char **ptr, size_t *len) {
    memcpy(ptr, s->raw, sizeof(void *));
    memcpy(len, s->raw + sizeof(void *), sizeof(size_t));
}

DmString dm_string_from_static(const char *ptr, size_t len) {
    DmString s;
    dm_str_write_ptr_len(&s, ptr, len, DM_TAG_STATIC);
    return s;
}

DmString dm_string_from_bytes(const char *ptr, size_t len) {
    DmString s;
    if (len <= DM_SSO_MAX) {
        memset(s.raw, 0, DM_STR_SIZE);
        if (len > 0 && ptr) {
            memcpy(s.raw, ptr, len);
        }
        s.raw[len] = '\0';
        s.raw[DM_SSO_MAX] = (uint8_t)(DM_SSO_MAX - len);
        return s;
    }
    size_t total = sizeof(DmHeapStrHeader) + len + 1;
    DmHeapStrHeader *hdr = (DmHeapStrHeader *)malloc(total);
    if (DM_UNLIKELY(!hdr)) {
        fprintf(stderr, "demantoid: out of memory allocating String (%zu bytes)\n", len);
        abort();
    }
    atomic_init(&hdr->rc, 1);
    hdr->cap = len;
    char *data = (char *)(hdr + 1);
    if (ptr) {
        memcpy(data, ptr, len);
    }
    data[len] = '\0';
    dm_str_write_ptr_len(&s, data, len, DM_TAG_HEAP);
    return s;
}

DmStr dm_string_as_str(const DmString *s) {
    DmStr out;
    uint8_t tag = s->raw[DM_SSO_MAX];
    if (tag <= DM_SSO_MAX) {
        out.ptr = (const char *)s->raw;
        out.len = (size_t)(DM_SSO_MAX - tag);
    } else {
        dm_str_read_ptr_len(s, &out.ptr, &out.len);
    }
    return out;
}

const char *dm_string_as_cstr(const DmString *s) {
    /* Guaranteed NUL-terminated for all variants (SSO, Static, Heap, Region)! */
    return dm_string_as_str(s).ptr;
}

DmString dm_string_clone(const DmString *s) {
    if (s->raw[DM_SSO_MAX] == DM_TAG_HEAP) {
        const char *ptr = NULL;
        size_t len = 0;
        dm_str_read_ptr_len(s, &ptr, &len);
        DmHeapStrHeader *hdr = ((DmHeapStrHeader *)ptr) - 1;
        atomic_fetch_add_explicit(&hdr->rc, 1, memory_order_relaxed);
    }
    return *s;
}

void dm_string_drop(DmString *s) {
    if (s->raw[DM_SSO_MAX] == DM_TAG_HEAP) {
        const char *ptr = NULL;
        size_t len = 0;
        dm_str_read_ptr_len(s, &ptr, &len);
        DmHeapStrHeader *hdr = ((DmHeapStrHeader *)ptr) - 1;
        if (atomic_load_explicit(&hdr->rc, memory_order_acquire) == 1) {
            /* Zero atomic RMW on uncloned Strings! */
            free(hdr);
        } else if (atomic_fetch_sub_explicit(&hdr->rc, 1, memory_order_release) == 1) {
            atomic_thread_fence(memory_order_acquire);
            free(hdr);
        }
        memset(s->raw, 0, DM_STR_SIZE);
        s->raw[DM_SSO_MAX] = (uint8_t)DM_SSO_MAX;
    }
}

/* ==================== DmStr Operations (Ruby-like) ==================== */

size_t dm_str_len(DmStr s) { return s.len; }

bool dm_str_is_empty(DmStr s) { return s.len == 0; }

bool dm_str_eq(DmStr a, DmStr b) {
    if (a.len != b.len) return false;
    if (a.len == 0) return true;
    return memcmp(a.ptr, b.ptr, a.len) == 0;
}

bool dm_str_is_blank(DmStr s) {
    for (size_t i = 0; i < s.len; i++) {
        if (!dm_is_ascii_space((unsigned char)s.ptr[i])) return false;
    }
    return true;
}

DmStr dm_str_trim(DmStr s) {
    size_t start = 0;
    while (start < s.len && dm_is_ascii_space((unsigned char)s.ptr[start])) start++;
    size_t end = s.len;
    while (end > start && dm_is_ascii_space((unsigned char)s.ptr[end - 1])) end--;
    DmStr out = { s.ptr + start, end - start };
    return out;
}

bool dm_str_starts_with(DmStr s, DmStr prefix) {
    if (prefix.len > s.len) return false;
    if (prefix.len == 0) return true;
    return memcmp(s.ptr, prefix.ptr, prefix.len) == 0;
}

bool dm_str_ends_with(DmStr s, DmStr suffix) {
    if (suffix.len > s.len) return false;
    if (suffix.len == 0) return true;
    return memcmp(s.ptr + (s.len - suffix.len), suffix.ptr, suffix.len) == 0;
}

bool dm_str_contains(DmStr haystack, DmStr needle) {
    if (needle.len == 0) return true;
    if (needle.len > haystack.len) return false;
    unsigned char first = (unsigned char)needle.ptr[0];
    if (needle.len == 1) {
        return memchr(haystack.ptr, first, haystack.len) != NULL;
    }
    const char *p = haystack.ptr;
    const char *end = haystack.ptr + (haystack.len - needle.len) + 1;
    while (p < end) {
        const char *hit = (const char *)memchr(p, first, (size_t)(end - p));
        if (!hit) return false;
        if (memcmp(hit + 1, needle.ptr + 1, needle.len - 1) == 0) return true;
        p = hit + 1;
    }
    return false;
}

int64_t dm_str_index_of_char(DmStr s, int32_t ch) {
    if (s.len == 0) return -1;
    const char *hit = (const char *)memchr(s.ptr, (unsigned char)ch, s.len);
    return hit ? (int64_t)(hit - s.ptr) : -1;
}

DmStr dm_str_slice(DmStr s, size_t start, size_t end) {
    if (start > s.len) start = s.len;
    if (end > s.len) end = s.len;
    if (end < start) end = start;
    DmStr out = { s.ptr + start, end - start };
    return out;
}

DmStr dm_str_take_chars(DmStr s, size_t max_chars) {
    size_t count = 0;
    size_t i = 0;
    while (i < s.len && count < max_chars) {
        unsigned char c = (unsigned char)s.ptr[i];
        size_t step = 1;
        if ((c & 0x80u) == 0x00u) step = 1;
        else if ((c & 0xE0u) == 0xC0u) step = 2;
        else if ((c & 0xF0u) == 0xE0u) step = 3;
        else if ((c & 0xF8u) == 0xF0u) step = 4;
        if (i + step > s.len) break;
        i += step;
        count++;
    }
    DmStr out = { s.ptr, i };
    return out;
}

uint8_t dm_str_byte_at(DmStr s, size_t idx) {
    if (DM_UNLIKELY(idx >= s.len)) {
        dm_str_oob_abort(idx, s.len);
    }
    return (uint8_t)s.ptr[idx];
}

DmString dm_str_to_string(DmStr s) {
    return dm_string_from_bytes(s.ptr, s.len);
}

DmString dm_str_upcase(DmStr s) {
    DmString out = dm_string_from_bytes(s.ptr, s.len);
    DmStr v = dm_string_as_str(&out);
    char *mut_ptr = (char *)v.ptr;
    for (size_t i = 0; i < v.len; i++) {
        unsigned char c = (unsigned char)mut_ptr[i];
        mut_ptr[i] = (char)(c - (((unsigned)c - (unsigned)'a') < 26u ? 32u : 0u));
    }
    return out;
}

DmString dm_str_downcase(DmStr s) {
    DmString out = dm_string_from_bytes(s.ptr, s.len);
    DmStr v = dm_string_as_str(&out);
    char *mut_ptr = (char *)v.ptr;
    for (size_t i = 0; i < v.len; i++) {
        unsigned char c = (unsigned char)mut_ptr[i];
        mut_ptr[i] = (char)(c + (((unsigned)c - (unsigned)'A') < 26u ? 32u : 0u));
    }
    return out;
}

int64_t dm_str_parse_i64(DmStr s) {
    DmStr t = dm_str_trim(s);
    if (t.len == 0) return 0;
    bool neg = false;
    size_t i = 0;
    if (t.ptr[0] == '-') { neg = true; i = 1; }
    else if (t.ptr[0] == '+') { i = 1; }
    uint64_t acc = 0;
    for (; i < t.len; i++) {
        unsigned char c = (unsigned char)t.ptr[i];
        if (c == '_') continue;
        if (c < '0' || c > '9') break;
        acc = acc * 10u + (uint64_t)(c - '0');
    }
    return neg ? (int64_t)(0u - acc) : (int64_t)acc;
}

DmString dm_str_concat(DmStr a, DmStr b) {
    size_t total = a.len + b.len;
    if (total <= DM_SSO_MAX) {
        DmString s;
        memset(s.raw, 0, DM_STR_SIZE);
        if (a.len) memcpy(s.raw, a.ptr, a.len);
        if (b.len) memcpy(s.raw + a.len, b.ptr, b.len);
        s.raw[total] = '\0';
        s.raw[DM_SSO_MAX] = (uint8_t)(DM_SSO_MAX - total);
        return s;
    }
    DmString s = dm_string_from_bytes(NULL, total);
    DmStr v = dm_string_as_str(&s);
    char *dst = (char *)v.ptr;
    if (a.len) memcpy(dst, a.ptr, a.len);
    if (b.len) memcpy(dst + a.len, b.ptr, b.len);
    dst[total] = '\0';
    return s;
}

/* ==================== DmStringBuf ==================== */

typedef struct {
    char *ptr;
    size_t len;
    size_t cap;
} DmStringBuf;

DmStringBuf dm_strbuf_with_capacity(size_t cap) {
    DmStringBuf b;
    b.len = 0;
    b.cap = cap < 32 ? 32 : cap;
    DmHeapStrHeader *hdr = (DmHeapStrHeader *)malloc(sizeof(DmHeapStrHeader) + b.cap + 1);
    if (DM_UNLIKELY(!hdr)) abort();
    atomic_init(&hdr->rc, 1);
    hdr->cap = b.cap;
    b.ptr = (char *)(hdr + 1);
    b.ptr[0] = '\0';
    return b;
}

DmStringBuf dm_strbuf_new(void) {
    return dm_strbuf_with_capacity(32);
}

static DM_NOINLINE DM_COLD void dm_strbuf_grow(DmStringBuf *b, size_t extra) {
    size_t needed = b->len + extra;
    size_t new_cap = b->cap ? b->cap * 2 : 32;
    while (new_cap < needed) new_cap *= 2;
    DmHeapStrHeader *old_hdr = b->ptr ? (((DmHeapStrHeader *)b->ptr) - 1) : NULL;
    DmHeapStrHeader *hdr = (DmHeapStrHeader *)realloc(old_hdr, sizeof(DmHeapStrHeader) + new_cap + 1);
    if (DM_UNLIKELY(!hdr)) abort();
    if (!old_hdr) {
        atomic_init(&hdr->rc, 1);
    }
    hdr->cap = new_cap;
    b->ptr = (char *)(hdr + 1);
    b->cap = new_cap;
}

static inline void dm_strbuf_reserve(DmStringBuf *b, size_t extra) {
    if (DM_UNLIKELY(b->len + extra > b->cap)) {
        dm_strbuf_grow(b, extra);
    }
}

void dm_strbuf_push_str(DmStringBuf *b, DmStr s) {
    if (s.len == 0) return;
    dm_strbuf_reserve(b, s.len);
    memcpy(b->ptr + b->len, s.ptr, s.len);
    b->len += s.len;
    b->ptr[b->len] = '\0';
}

static const char DM_DIGITS_100[201] =
    "00010203040506070809"
    "10111213141516171819"
    "20212223242526272829"
    "30313233343536373839"
    "40414243444546474849"
    "50515253545556575859"
    "60616263646566676869"
    "70717273747576777879"
    "80818283848586878889"
    "90919293949596979899";

static inline char *dm_fmt_u64_backwards(char *end, uint64_t u) {
    char *p = end;
    while (u >= 100u) {
        uint64_t rem = (u % 100u) * 2u;
        u /= 100u;
        p -= 2;
        p[0] = DM_DIGITS_100[rem];
        p[1] = DM_DIGITS_100[rem + 1u];
    }
    if (u >= 10u) {
        uint64_t rem = u * 2u;
        p -= 2;
        p[0] = DM_DIGITS_100[rem];
        p[1] = DM_DIGITS_100[rem + 1u];
    } else {
        *--p = (char)('0' + u);
    }
    return p;
}

void dm_strbuf_push_i64(DmStringBuf *b, int64_t val) {
    char tmp[32];
    uint64_t u;
    bool neg = val < 0;
    if (neg) {
        u = (uint64_t)(-(val + 1)) + 1u;
    } else {
        u = (uint64_t)val;
    }
    char *p = dm_fmt_u64_backwards(tmp + sizeof(tmp), u);
    if (neg) {
        *--p = '-';
    }
    size_t n = (size_t)((tmp + sizeof(tmp)) - p);
    dm_strbuf_reserve(b, n);
    memcpy(b->ptr + b->len, p, n);
    b->len += n;
    b->ptr[b->len] = '\0';
}

void dm_strbuf_push_u64(DmStringBuf *b, uint64_t val) {
    char tmp[32];
    char *p = dm_fmt_u64_backwards(tmp + sizeof(tmp), val);
    size_t n = (size_t)((tmp + sizeof(tmp)) - p);
    dm_strbuf_reserve(b, n);
    memcpy(b->ptr + b->len, p, n);
    b->len += n;
    b->ptr[b->len] = '\0';
}

void dm_strbuf_push_f64(DmStringBuf *b, double val) {
    char tmp[64];
    int n = snprintf(tmp, sizeof(tmp), "%.6g", val);
    if (n > 0) {
        DmStr s = { tmp, (size_t)n };
        dm_strbuf_push_str(b, s);
    }
}

void dm_strbuf_push_bool(DmStringBuf *b, int val) {
    DmStr s = val ? (DmStr){ "true", 4 } : (DmStr){ "false", 5 };
    dm_strbuf_push_str(b, s);
}

void dm_strbuf_push_char(DmStringBuf *b, int32_t ch) {
    size_t len = b->len;
    if (DM_UNLIKELY(len >= b->cap)) {
        dm_strbuf_grow(b, 1);
    }
    b->ptr[len] = (char)ch;
    b->len = len + 1;
    b->ptr[len + 1] = '\0';
}

DmStr dm_strbuf_as_str(const DmStringBuf *b) {
    DmStr s = { b->ptr ? b->ptr : "", b->len };
    return s;
}

DmString dm_strbuf_freeze(DmStringBuf *b) {
    DmString out;
    if (DM_UNLIKELY(!b->ptr)) {
        out = dm_string_from_static("", 0);
        b->len = 0;
        b->cap = 0;
        return out;
    }
    size_t len = b->len;
    DmHeapStrHeader *hdr = ((DmHeapStrHeader *)b->ptr) - 1;
    if (len <= DM_SSO_MAX) {
        memset(out.raw, 0, DM_STR_SIZE);
        if (len > 0) {
            memcpy(out.raw, b->ptr, len);
        }
        out.raw[len] = '\0';
        out.raw[DM_SSO_MAX] = (uint8_t)(DM_SSO_MAX - len);
        free(hdr);
    } else {
        /* True O(1) zero-copy freeze: hand backing buffer directly to DmString! */
        atomic_init(&hdr->rc, 1);
        hdr->cap = b->cap;
        b->ptr[len] = '\0';
        dm_str_write_ptr_len(&out, b->ptr, len, DM_TAG_HEAP);
    }
    b->ptr = NULL;
    b->len = 0;
    b->cap = 0;
    return out;
}

void dm_strbuf_clear(DmStringBuf *b) {
    b->len = 0;
    if (b->ptr) b->ptr[0] = '\0';
}

void dm_strbuf_drop(DmStringBuf *b) {
    if (b->ptr) {
        DmHeapStrHeader *hdr = ((DmHeapStrHeader *)b->ptr) - 1;
        free(hdr);
        b->ptr = NULL;
        b->len = 0;
        b->cap = 0;
    }
}

/* ==================== DmArray (Generic Dynamic Array) ==================== */

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
    size_t elem_size;
} DmArray;

DmArray dm_array_new(size_t elem_size) {
    DmArray a = { NULL, 0, 0, elem_size ? elem_size : 1 };
    return a;
}

DmArray dm_array_with_capacity(size_t elem_size, size_t cap) {
    DmArray a;
    a.elem_size = elem_size ? elem_size : 1;
    a.len = 0;
    a.cap = cap;
    a.data = cap ? (uint8_t *)malloc(cap * a.elem_size) : NULL;
    if (DM_UNLIKELY(cap && !a.data)) abort();
    return a;
}

static DM_NOINLINE DM_COLD void dm_array_grow(DmArray *a) {
    size_t new_cap = a->cap ? a->cap * 2 : 8;
    a->data = (uint8_t *)realloc(a->data, new_cap * a->elem_size);
    if (DM_UNLIKELY(!a->data)) abort();
    a->cap = new_cap;
}

void dm_array_push(DmArray * restrict a, const void * restrict elem) {
    size_t len = a->len;
    if (DM_UNLIKELY(len == a->cap)) {
        dm_array_grow(a);
    }
    size_t es = a->elem_size;
    uint8_t *dst = a->data + len * es;
    if (es == 8) {
        memcpy(dst, elem, 8);
    } else if (es == 1) {
        *dst = *(const uint8_t *)elem;
    } else if (es == DM_STR_SIZE) {
        memcpy(dst, elem, DM_STR_SIZE);
    } else {
        memcpy(dst, elem, es);
    }
    a->len = len + 1;
}

bool dm_array_pop(DmArray * restrict a, void * restrict out_elem) {
    if (DM_UNLIKELY(a->len == 0)) return false;
    size_t len = a->len - 1;
    a->len = len;
    if (out_elem) {
        size_t es = a->elem_size;
        const uint8_t *src = a->data + len * es;
        if (es == 8) {
            memcpy(out_elem, src, 8);
        } else if (es == 1) {
            *(uint8_t *)out_elem = *src;
        } else {
            memcpy(out_elem, src, es);
        }
    }
    return true;
}

void *dm_array_get_ptr(const DmArray *a, size_t idx) {
    if (DM_UNLIKELY(idx >= a->len)) {
        dm_array_oob_abort(idx, a->len);
    }
    return a->data + idx * a->elem_size;
}

size_t dm_array_len(const DmArray *a) { return a->len; }

void dm_array_reverse(DmArray *a) {
    size_t len = a->len;
    if (len <= 1) return;
    size_t es = a->elem_size;
    size_t half = len / 2;
    uint8_t *data = a->data;
    if (es == 8) {
        for (size_t i = 0; i < half; i++) {
            uint8_t *pi = data + i * 8;
            uint8_t *pj = data + (len - 1 - i) * 8;
            uint64_t vi, vj;
            memcpy(&vi, pi, 8);
            memcpy(&vj, pj, 8);
            memcpy(pi, &vj, 8);
            memcpy(pj, &vi, 8);
        }
        return;
    }
    if (es == 1) {
        for (size_t i = 0; i < half; i++) {
            size_t j = len - 1 - i;
            uint8_t tmp = data[i];
            data[i] = data[j];
            data[j] = tmp;
        }
        return;
    }
    if (es <= 64) {
        uint8_t tmp[64];
        for (size_t i = 0; i < half; i++) {
            uint8_t *pi = data + i * es;
            uint8_t *pj = data + (len - 1 - i) * es;
            memcpy(tmp, pi, es);
            memcpy(pi, pj, es);
            memcpy(pj, tmp, es);
        }
        return;
    }
    uint8_t *tmp = (uint8_t *)malloc(es);
    if (DM_UNLIKELY(!tmp)) abort();
    for (size_t i = 0; i < half; i++) {
        uint8_t *pi = data + i * es;
        uint8_t *pj = data + (len - 1 - i) * es;
        memcpy(tmp, pi, es);
        memcpy(pi, pj, es);
        memcpy(pj, tmp, es);
    }
    free(tmp);
}

void dm_array_free(DmArray *a) {
    free(a->data);
    a->data = NULL;
    a->len = 0;
    a->cap = 0;
}

/* ==================== DmPool & DmHandle (Generational Arena) ==================== */

typedef struct {
    uint32_t idx;
    uint32_t gen;
} DmHandle;

typedef struct {
    uint8_t *slots;   /* each slot: [uint32_t gen][uint8_t alive][pad to 8B][elem_size bytes] */
    size_t slot_stride;
    size_t elem_size;
    size_t len;       /* active elements */
    size_t cap;       /* allocated slots */
} DmPool;

static inline size_t dm_pool_header_size(void) { return 8; }

DmPool dm_pool_new(size_t elem_size) {
    DmPool p;
    p.elem_size = elem_size ? elem_size : 1;
    size_t raw = dm_pool_header_size() + p.elem_size;
    p.slot_stride = (raw + 7u) & ~7u;
    p.slots = NULL;
    p.len = 0;
    p.cap = 0;
    return p;
}

DmHandle dm_pool_insert(DmPool *p, const void *elem) {
    /* Find first free slot */
    for (size_t i = 0; i < p->cap; i++) {
        uint8_t *slot = p->slots + i * p->slot_stride;
        if (slot[4] == 0) {
            uint32_t gen;
            memcpy(&gen, slot, 4);
            if (gen == 0) gen = 1;
            memcpy(slot, &gen, 4);
            slot[4] = 1;
            memcpy(slot + dm_pool_header_size(), elem, p->elem_size);
            p->len++;
            DmHandle h = { (uint32_t)i, gen };
            return h;
        }
    }
    size_t old_cap = p->cap;
    size_t new_cap = old_cap ? old_cap * 2 : 16;
    p->slots = (uint8_t *)realloc(p->slots, new_cap * p->slot_stride);
    if (DM_UNLIKELY(!p->slots)) abort();
    memset(p->slots + old_cap * p->slot_stride, 0, (new_cap - old_cap) * p->slot_stride);
    p->cap = new_cap;

    uint8_t *slot = p->slots + old_cap * p->slot_stride;
    uint32_t gen = 1;
    memcpy(slot, &gen, 4);
    slot[4] = 1;
    memcpy(slot + dm_pool_header_size(), elem, p->elem_size);
    p->len++;
    DmHandle h = { (uint32_t)old_cap, gen };
    return h;
}

bool dm_pool_contains(const DmPool *p, DmHandle h) {
    if (h.idx >= p->cap) return false;
    const uint8_t *slot = p->slots + (size_t)h.idx * p->slot_stride;
    if (slot[4] == 0) return false;
    uint32_t gen;
    memcpy(&gen, slot, 4);
    return gen == h.gen;
}

static DM_NOINLINE DM_COLD void dm_pool_invalid_abort(DmHandle h) {
    fprintf(stderr, "demantoid: stale or invalid Handle(idx=%u, gen=%u)\n", h.idx, h.gen);
    abort();
}

void *dm_pool_get_ptr(const DmPool *p, DmHandle h) {
    if (DM_UNLIKELY(!dm_pool_contains(p, h))) {
        dm_pool_invalid_abort(h);
    }
    return p->slots + (size_t)h.idx * p->slot_stride + dm_pool_header_size();
}

bool dm_pool_remove(DmPool *p, DmHandle h) {
    if (!dm_pool_contains(p, h)) return false;
    uint8_t *slot = p->slots + (size_t)h.idx * p->slot_stride;
    uint32_t gen;
    memcpy(&gen, slot, 4);
    gen++;
    if (gen == 0) gen = 1;
    memcpy(slot, &gen, 4);
    slot[4] = 0;
    p->len--;
    return true;
}

size_t dm_pool_len(const DmPool *p) { return p->len; }

void dm_pool_free(DmPool *p) {
    free(p->slots);
    p->slots = NULL;
    p->len = 0;
    p->cap = 0;
}

/* ==================== DmRegion (Scoped Bump Arena) ==================== */

typedef struct DmRegionChunk {
    struct DmRegionChunk *next;
    size_t cap;
    size_t used;
    size_t _pad;
    uint8_t data[];
} DmRegionChunk;

typedef struct {
    DmRegionChunk *head;
    size_t total_used;
} DmRegion;

static DM_NOINLINE DM_COLD DmRegionChunk *dm_region_chunk_new(size_t cap) {
    DmRegionChunk *c = (DmRegionChunk *)malloc(sizeof(DmRegionChunk) + cap);
    if (DM_UNLIKELY(!c)) abort();
    c->next = NULL;
    c->cap = cap;
    c->used = 0;
    c->_pad = 0;
    return c;
}

DmRegion *dm_region_new(size_t initial_cap) {
    DmRegion *r = (DmRegion *)malloc(sizeof(DmRegion));
    if (DM_UNLIKELY(!r)) abort();
    r->head = dm_region_chunk_new(initial_cap < 4096 ? 4096 : initial_cap);
    r->total_used = 0;
    return r;
}

void *dm_region_alloc(DmRegion *r, size_t size, size_t align) {
    if (align < 8) align = 8;
    DmRegionChunk *c = r->head;
    size_t aligned;
    if (DM_LIKELY(align == 8)) {
        aligned = (c->used + 7u) & ~(size_t)7u;
    } else {
        uintptr_t cur = (uintptr_t)(c->data + c->used);
        uintptr_t aligned_addr = (cur + (align - 1u)) & ~(uintptr_t)(align - 1u);
        aligned = (size_t)(aligned_addr - (uintptr_t)c->data);
    }
    if (DM_UNLIKELY(aligned > c->cap || size > c->cap - aligned)) {
        size_t next_cap = c->cap * 2;
        if (next_cap < size + align) next_cap = size + align;
        DmRegionChunk *nc = dm_region_chunk_new(next_cap);
        nc->next = c;
        r->head = nc;
        c = nc;
        if (DM_LIKELY(align == 8)) {
            aligned = 0;
        } else {
            uintptr_t cur = (uintptr_t)c->data;
            uintptr_t aligned_addr = (cur + (align - 1u)) & ~(uintptr_t)(align - 1u);
            aligned = (size_t)(aligned_addr - (uintptr_t)c->data);
        }
    }
    void *ptr = c->data + aligned;
    c->used = aligned + size;
    r->total_used += size;
    return ptr;
}

DmString dm_region_alloc_string(DmRegion *r, DmStr src) {
    char *mem = (char *)dm_region_alloc(r, src.len + 1, 1);
    if (src.len > 0) memcpy(mem, src.ptr, src.len);
    mem[src.len] = '\0';
    DmString s;
    dm_str_write_ptr_len(&s, mem, src.len, DM_TAG_REGION);
    return s;
}

size_t dm_region_used(const DmRegion *r) { return r->total_used; }

void dm_region_free(DmRegion *r) {
    if (!r) return;
    DmRegionChunk *c = r->head;
    while (c) {
        DmRegionChunk *next = c->next;
        free(c);
        c = next;
    }
    free(r);
}

/* ==================== IO, File & Contracts ==================== */

void dm_puts_str(DmStr s) {
    if (s.len > 0) fwrite(s.ptr, 1, s.len, stdout);
    fputc('\n', stdout);
}

void dm_print_str(DmStr s) {
    if (s.len > 0) fwrite(s.ptr, 1, s.len, stdout);
}

void dm_eputs_str(DmStr s) {
    if (s.len > 0) fwrite(s.ptr, 1, s.len, stderr);
    fputc('\n', stderr);
}

void dm_puts_i64(int64_t v) { printf("%lld\n", (long long)v); }
void dm_puts_u64(uint64_t v) { printf("%llu\n", (unsigned long long)v); }
void dm_puts_f64(double v) { printf("%.6g\n", v); }
void dm_puts_bool(int v) { puts(v ? "true" : "false"); }

DmString dm_file_read(DmStr path) {
    DmString owned_path = dm_string_from_bytes(path.ptr, path.len);
    FILE *f = fopen(dm_string_as_cstr(&owned_path), "rb");
    dm_string_drop(&owned_path);
    if (!f) {
        return dm_string_from_static("", 0);
    }
    fseek(f, 0, SEEK_END);
    long sz = ftell(f);
    if (sz < 0) sz = 0;
    fseek(f, 0, SEEK_SET);
    DmString res = dm_string_from_bytes(NULL, (size_t)sz);
    DmStr view = dm_string_as_str(&res);
    if (sz > 0) {
        size_t nread = fread((char *)view.ptr, 1, (size_t)sz, f);
        ((char *)view.ptr)[nread] = '\0';
    }
    fclose(f);
    return res;
}

int dm_file_write(DmStr path, DmStr content) {
    DmString owned_path = dm_string_from_bytes(path.ptr, path.len);
    FILE *f = fopen(dm_string_as_cstr(&owned_path), "wb");
    dm_string_drop(&owned_path);
    if (!f) return 0;
    if (content.len > 0) {
        fwrite(content.ptr, 1, content.len, f);
    }
    fclose(f);
    return 1;
}

int dm_file_exists(DmStr path) {
    DmString owned_path = dm_string_from_bytes(path.ptr, path.len);
    FILE *f = fopen(dm_string_as_cstr(&owned_path), "rb");
    dm_string_drop(&owned_path);
    if (!f) return 0;
    fclose(f);
    return 1;
}

void dm_contract_fail(const char *kind, const char *fn_name, const char *expr) {
    fprintf(stderr, "CONTRACT VIOLATION [%s] in `%s`: %s\n", kind, fn_name, expr);
    exit(101);
}

/* ==================== Portable Pointer-ABI Shims (x86 / x86-64 / ARM32 / ARM64) ==================== */

void dm_rt_string_from_static(DmString * restrict out, const char * restrict ptr, size_t len) {
    *out = dm_string_from_static(ptr, len);
}
void dm_rt_string_from_bytes(DmString * restrict out, const char * restrict ptr, size_t len) {
    *out = dm_string_from_bytes(ptr, len);
}
void dm_rt_string_as_str(DmStr * restrict out, const DmString * restrict s) {
    uint8_t tag = s->raw[DM_SSO_MAX];
    if (tag <= DM_SSO_MAX) {
        out->ptr = (const char *)s->raw;
        out->len = (size_t)(DM_SSO_MAX - tag);
    } else {
        dm_str_read_ptr_len(s, &out->ptr, &out->len);
    }
}
void dm_rt_string_clone(DmString *out, const DmString *s) { *out = dm_string_clone(s); }
void dm_rt_string_drop(DmString *s) { dm_string_drop(s); }

size_t dm_rt_str_len(const DmStr *s) { return s->len; }
bool dm_rt_str_is_empty(const DmStr *s) { return s->len == 0; }
bool dm_rt_str_is_blank(const DmStr *s) {
    const char *p = s->ptr;
    size_t len = s->len;
    for (size_t i = 0; i < len; i++) {
        if (!dm_is_ascii_space((unsigned char)p[i])) return false;
    }
    return true;
}
bool dm_rt_str_eq(const DmStr *a, const DmStr *b) {
    size_t len = a->len;
    if (len != b->len) return false;
    if (len == 0 || a->ptr == b->ptr) return true;
    return memcmp(a->ptr, b->ptr, len) == 0;
}
void dm_rt_str_trim(DmStr *out, const DmStr *s) {
    const char *p = s->ptr;
    size_t start = 0;
    size_t end = s->len;
    while (start < end && dm_is_ascii_space((unsigned char)p[start])) start++;
    while (end > start && dm_is_ascii_space((unsigned char)p[end - 1])) end--;
    out->ptr = p + start;
    out->len = end - start;
}
bool dm_rt_str_starts_with(const DmStr *s, const DmStr *p) {
    if (p->len > s->len) return false;
    if (p->len == 0) return true;
    return memcmp(s->ptr, p->ptr, p->len) == 0;
}
bool dm_rt_str_ends_with(const DmStr *s, const DmStr *suf) {
    if (suf->len > s->len) return false;
    if (suf->len == 0) return true;
    return memcmp(s->ptr + (s->len - suf->len), suf->ptr, suf->len) == 0;
}
bool dm_rt_str_contains(const DmStr *s, const DmStr *n) { return dm_str_contains(*s, *n); }
int64_t dm_rt_str_index_of_char(const DmStr *s, int32_t ch) {
    if (s->len == 0) return -1;
    const char *hit = (const char *)memchr(s->ptr, (unsigned char)ch, s->len);
    return hit ? (int64_t)(hit - s->ptr) : -1;
}
void dm_rt_str_slice(DmStr *out, const DmStr *s, size_t start, size_t end) {
    size_t len = s->len;
    if (DM_UNLIKELY(start > len)) start = len;
    if (DM_UNLIKELY(end > len)) end = len;
    if (DM_UNLIKELY(end < start)) end = start;
    out->ptr = s->ptr + start;
    out->len = end - start;
}
void dm_rt_str_take_chars(DmStr *out, const DmStr *s, size_t n) {
    *out = dm_str_take_chars(*s, n);
}
uint8_t dm_rt_str_byte_at(const DmStr *s, size_t idx) {
    if (DM_UNLIKELY(idx >= s->len)) {
        dm_str_oob_abort(idx, s->len);
    }
    return (uint8_t)s->ptr[idx];
}
void dm_rt_str_to_string(DmString * restrict out, const DmStr * restrict s) { *out = dm_string_from_bytes(s->ptr, s->len); }
void dm_rt_str_upcase(DmString *out, const DmStr *s) { *out = dm_str_upcase(*s); }
void dm_rt_str_downcase(DmString *out, const DmStr *s) { *out = dm_str_downcase(*s); }
int64_t dm_rt_str_parse_i64(const DmStr *s) { return dm_str_parse_i64(*s); }
void dm_rt_str_concat(DmString * restrict out, const DmStr * restrict a, const DmStr * restrict b) {
    *out = dm_str_concat(*a, *b);
}

void dm_rt_strbuf_new(DmStringBuf *out) { *out = dm_strbuf_new(); }
void dm_rt_strbuf_with_capacity(DmStringBuf *out, size_t cap) {
    *out = dm_strbuf_with_capacity(cap);
}
void dm_rt_strbuf_push_str(DmStringBuf * restrict b, const DmStr * restrict s) {
    size_t slen = s->len;
    if (DM_UNLIKELY(slen == 0)) return;
    size_t len = b->len;
    if (DM_UNLIKELY(len + slen > b->cap)) {
        dm_strbuf_grow(b, slen);
    }
    if (slen == 1) {
        b->ptr[len] = s->ptr[0];
    } else {
        memcpy(b->ptr + len, s->ptr, slen);
    }
    b->len = len + slen;
    b->ptr[len + slen] = '\0';
}
void dm_rt_strbuf_as_str(DmStr * restrict out, const DmStringBuf * restrict b) { *out = dm_strbuf_as_str(b); }
void dm_rt_strbuf_freeze(DmString * restrict out, DmStringBuf * restrict b) { *out = dm_strbuf_freeze(b); }

void dm_rt_array_new(DmArray *out, size_t elem_size) { *out = dm_array_new(elem_size); }
void dm_rt_array_with_capacity(DmArray *out, size_t elem_size, size_t cap) {
    *out = dm_array_with_capacity(elem_size, cap);
}

void dm_rt_pool_new(DmPool *out, size_t elem_size) { *out = dm_pool_new(elem_size); }
void dm_rt_pool_insert(DmHandle * restrict out, DmPool * restrict p, const void * restrict elem) {
    *out = dm_pool_insert(p, elem);
}
bool dm_rt_pool_contains(const DmPool *p, const DmHandle *h) { return dm_pool_contains(p, *h); }
void *dm_rt_pool_get_ptr(const DmPool *p, const DmHandle *h) { return dm_pool_get_ptr(p, *h); }
bool dm_rt_pool_remove(DmPool *p, const DmHandle *h) { return dm_pool_remove(p, *h); }

void dm_rt_region_alloc_string(DmString * restrict out, DmRegion * restrict r, const DmStr * restrict src) {
    *out = dm_region_alloc_string(r, *src);
}

void dm_rt_puts_str(const DmStr *s) { dm_puts_str(*s); }
void dm_rt_print_str(const DmStr *s) { dm_print_str(*s); }
void dm_rt_eputs_str(const DmStr *s) { dm_eputs_str(*s); }
void dm_rt_file_read(DmString *out, const DmStr *path) { *out = dm_file_read(*path); }
int dm_rt_file_write(const DmStr *path, const DmStr *content) {
    return dm_file_write(*path, *content);
}
int dm_rt_file_exists(const DmStr *path) { return dm_file_exists(*path); }

/* ==================== Extra Str / StringBuf Primitives for Format Parsers ==================== */

int64_t dm_rt_str_index_of_str(const DmStr *haystack, const DmStr *needle) {
    if (needle->len == 0) return 0;
    if (needle->len > haystack->len) return -1;
    unsigned char first = (unsigned char)needle->ptr[0];
    if (needle->len == 1) {
        const char *hit = (const char *)memchr(haystack->ptr, first, haystack->len);
        return hit ? (int64_t)(hit - haystack->ptr) : -1;
    }
    const char *p = haystack->ptr;
    const char *end = haystack->ptr + (haystack->len - needle->len) + 1;
    while (p < end) {
        const char *hit = (const char *)memchr(p, first, (size_t)(end - p));
        if (!hit) return -1;
        if (memcmp(hit + 1, needle->ptr + 1, needle->len - 1) == 0) {
            return (int64_t)(hit - haystack->ptr);
        }
        p = hit + 1;
    }
    return -1;
}

void dm_rt_str_strip_prefix(DmStr *out, const DmStr *s, const DmStr *prefix) {
    if (dm_rt_str_starts_with(s, prefix)) {
        out->ptr = s->ptr + prefix->len;
        out->len = s->len - prefix->len;
    } else {
        *out = *s;
    }
}

void dm_rt_str_strip_suffix(DmStr *out, const DmStr *s, const DmStr *suffix) {
    if (dm_rt_str_ends_with(s, suffix)) {
        out->ptr = s->ptr;
        out->len = s->len - suffix->len;
    } else {
        *out = *s;
    }
}

void dm_rt_strbuf_push_byte(DmStringBuf *b, uint8_t byte) {
    size_t len = b->len;
    if (DM_UNLIKELY(len >= b->cap)) {
        dm_strbuf_grow(b, 1);
    }
    b->ptr[len] = (char)byte;
    b->len = len + 1;
    b->ptr[len + 1] = '\0';
}

size_t dm_strbuf_len(const DmStringBuf *b) {
    return b->len;
}

void dm_array_clear(DmArray *a) {
    a->len = 0;
}

bool dm_rt_str_eq_ci(const DmStr *a, const DmStr *b) {
    if (a->len != b->len) return false;
    for (size_t i = 0; i < a->len; i++) {
        unsigned char ca = (unsigned char)a->ptr[i];
        unsigned char cb = (unsigned char)b->ptr[i];
        if (ca >= 'A' && ca <= 'Z') ca = (unsigned char)(ca + ('a' - 'A'));
        if (cb >= 'A' && cb <= 'Z') cb = (unsigned char)(cb + ('a' - 'A'));
        if (ca != cb) return false;
    }
    return true;
}

int64_t dm_rt_str_rindex_of_char(const DmStr *s, int32_t ch) {
    if (s->len == 0) return -1;
#if defined(__GLIBC__) || defined(_GNU_SOURCE)
    const char *hit = (const char *)memrchr(s->ptr, (unsigned char)ch, s->len);
    return hit ? (int64_t)(hit - s->ptr) : -1;
#else
    for (size_t i = s->len; i > 0; i--) {
        if ((unsigned char)s->ptr[i - 1] == (unsigned char)ch) {
            return (int64_t)(i - 1);
        }
    }
    return -1;
#endif
}

int64_t dm_rt_str_rindex_of_str(const DmStr *haystack, const DmStr *needle) {
    if (needle->len == 0) return (int64_t)haystack->len;
    if (needle->len > haystack->len) return -1;
#if defined(__GLIBC__) || defined(_GNU_SOURCE)
    unsigned char first = (unsigned char)needle->ptr[0];
    if (needle->len == 1) {
        const char *hit = (const char *)memrchr(haystack->ptr, first, haystack->len);
        return hit ? (int64_t)(hit - haystack->ptr) : -1;
    }
    size_t search_len = haystack->len - needle->len + 1;
    while (search_len > 0) {
        const char *hit = (const char *)memrchr(haystack->ptr, first, search_len);
        if (!hit) return -1;
        if (memcmp(hit + 1, needle->ptr + 1, needle->len - 1) == 0) {
            return (int64_t)(hit - haystack->ptr);
        }
        search_len = (size_t)(hit - haystack->ptr);
    }
    return -1;
#else
    for (size_t i = haystack->len - needle->len + 1; i > 0; i--) {
        if (memcmp(haystack->ptr + (i - 1), needle->ptr, needle->len) == 0) {
            return (int64_t)(i - 1);
        }
    }
    return -1;
#endif
}

/* ==================== Float64 Math (<math.h>) ==================== */

double dm_f64_sqrt(double x) { return sqrt(x); }
double dm_f64_cbrt(double x) { return cbrt(x); }
double dm_f64_sin(double x) { return sin(x); }
double dm_f64_cos(double x) { return cos(x); }
double dm_f64_tan(double x) { return tan(x); }
double dm_f64_atan2(double y, double x) { return atan2(y, x); }
double dm_f64_exp(double x) { return exp(x); }
double dm_f64_ln(double x) { return log(x); }
double dm_f64_log2(double x) { return log2(x); }
double dm_f64_log10(double x) { return log10(x); }
double dm_f64_pow(double a, double b) { return pow(a, b); }
double dm_f64_floor(double x) { return floor(x); }
double dm_f64_ceil(double x) { return ceil(x); }
double dm_f64_round(double x) { return round(x); }
double dm_f64_abs(double x) { return fabs(x); }
double dm_f64_fmod(double a, double b) { return fmod(a, b); }
bool dm_f64_is_nan(double x) { return isnan(x) != 0; }
bool dm_f64_is_finite(double x) { return isfinite(x) != 0; }

/* ==================== Float64 Parse & Format ==================== */

double dm_rt_str_parse_f64(const DmStr *s) {
    DmStr t = dm_str_trim(*s);
    if (t.len == 0) return 0.0;
    char buf[128];
    size_t out_len = 0;
    for (size_t i = 0; i < t.len && out_len + 1 < sizeof(buf); i++) {
        char c = t.ptr[i];
        if (c == '_') continue;
        buf[out_len++] = c;
    }
    buf[out_len] = '\0';
    if (out_len == 0) return 0.0;
    char *endp = NULL;
    double val = strtod(buf, &endp);
    if (endp == buf) return 0.0;
    return val;
}

void dm_rt_f64_format(DmString *out, double v, int32_t prec) {
    if (prec < 0) prec = 0;
    if (prec > 18) prec = 18;
    char tmp[512];
    int n = snprintf(tmp, sizeof(tmp), "%.*f", (int)prec, v);
    if (n <= 0) {
        *out = dm_string_from_static("", 0);
        return;
    }
    size_t len = (size_t)n;
    if (len >= sizeof(tmp)) {
        len = sizeof(tmp) - 1;
    }
    *out = dm_string_from_bytes(tmp, len);
}

/* ==================== Bitwise Hardware Ops ==================== */

uint64_t dm_u64_popcount(uint64_t x) {
#if defined(__GNUC__) || defined(__clang__)
    return (uint64_t)__builtin_popcountll((unsigned long long)x);
#else
    uint64_t c = 0;
    while (x) {
        x &= (x - 1);
        c++;
    }
    return c;
#endif
}

uint64_t dm_u64_clz(uint64_t x) {
    if (x == 0) return 64;
#if defined(__GNUC__) || defined(__clang__)
    return (uint64_t)__builtin_clzll((unsigned long long)x);
#else
    uint64_t n = 0;
    uint64_t bit = (uint64_t)1u << 63;
    while ((x & bit) == 0) {
        n++;
        bit >>= 1;
    }
    return n;
#endif
}

uint64_t dm_u64_ctz(uint64_t x) {
    if (x == 0) return 64;
#if defined(__GNUC__) || defined(__clang__)
    return (uint64_t)__builtin_ctzll((unsigned long long)x);
#else
    uint64_t n = 0;
    while ((x & 1u) == 0) {
        n++;
        x >>= 1;
    }
    return n;
#endif
}

uint64_t dm_u64_bswap(uint64_t x) {
#if defined(__GNUC__) || defined(__clang__)
    return __builtin_bswap64(x);
#else
    return ((x & 0x00000000000000FFULL) << 56) |
           ((x & 0x000000000000FF00ULL) << 40) |
           ((x & 0x0000000000FF0000ULL) << 24) |
           ((x & 0x00000000FF000000ULL) << 8)  |
           ((x & 0x000000FF00000000ULL) >> 8)  |
           ((x & 0x0000FF0000000000ULL) >> 24) |
           ((x & 0x00FF000000000000ULL) >> 40) |
           ((x & 0xFF00000000000000ULL) >> 56);
#endif
}

uint32_t dm_u32_bswap(uint32_t x) {
#if defined(__GNUC__) || defined(__clang__)
    return __builtin_bswap32(x);
#else
    return ((x & 0x000000FFu) << 24) |
           ((x & 0x0000FF00u) << 8)  |
           ((x & 0x00FF0000u) >> 8)  |
           ((x & 0xFF000000u) >> 24);
#endif
}

/* ==================== Clock (<time.h>) ==================== */

int64_t dm_rt_time_now_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) != 0) return 0;
    return (int64_t)ts.tv_sec * 1000LL + (int64_t)(ts.tv_nsec / 1000000L);
}

int64_t dm_rt_time_monotonic_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0;
    return (int64_t)ts.tv_sec * 1000000000LL + (int64_t)ts.tv_nsec;
}

/* ==================== CLI Args & Env ==================== */

static int dm_g_argc = 0;
static char **dm_g_argv = NULL;

void dm_rt_init_args(int argc, char **argv) {
    dm_g_argc = argc;
    dm_g_argv = argv;
}

int64_t dm_rt_args_count(void) {
    return (int64_t)dm_g_argc;
}

void dm_rt_args_get(DmString *out, int64_t idx) {
    if (idx < 0 || idx >= (int64_t)dm_g_argc || !dm_g_argv || !dm_g_argv[idx]) {
        *out = dm_string_from_static("", 0);
        return;
    }
    const char *a = dm_g_argv[idx];
    *out = dm_string_from_bytes(a, strlen(a));
}

void dm_rt_env_get(DmString *out, const DmStr *name) {
    if (name->len == 0) {
        *out = dm_string_from_static("", 0);
        return;
    }
    DmString owned_name = dm_string_from_bytes(name->ptr, name->len);
    const char *val = getenv(dm_string_as_cstr(&owned_name));
    dm_string_drop(&owned_name);
    if (!val) {
        *out = dm_string_from_static("", 0);
        return;
    }
    *out = dm_string_from_bytes(val, strlen(val));
}

bool dm_rt_env_has(const DmStr *name) {
    if (name->len == 0) return false;
    char buf[256];
    if (name->len < sizeof(buf)) {
        memcpy(buf, name->ptr, name->len);
        buf[name->len] = '\0';
        return getenv(buf) != NULL;
    }
    DmString owned_name = dm_string_from_bytes(name->ptr, name->len);
    bool found = getenv(dm_string_as_cstr(&owned_name)) != NULL;
    dm_string_drop(&owned_name);
    return found;
}

/* ==================== Extended File IO ==================== */

int dm_rt_file_append(const DmStr *path, const DmStr *content) {
    DmString owned_path = dm_string_from_bytes(path->ptr, path->len);
    FILE *f = fopen(dm_string_as_cstr(&owned_path), "ab");
    dm_string_drop(&owned_path);
    if (!f) return 0;
    if (content->len > 0) {
        if (fwrite(content->ptr, 1, content->len, f) != content->len) {
            fclose(f);
            return 0;
        }
    }
    fclose(f);
    return 1;
}

int dm_rt_file_remove(const DmStr *path) {
    DmString owned_path = dm_string_from_bytes(path->ptr, path->len);
    int rc = remove(dm_string_as_cstr(&owned_path));
    dm_string_drop(&owned_path);
    return rc == 0 ? 1 : 0;
}

int64_t dm_rt_file_size(const DmStr *path) {
    DmString owned_path = dm_string_from_bytes(path->ptr, path->len);
    FILE *f = fopen(dm_string_as_cstr(&owned_path), "rb");
    dm_string_drop(&owned_path);
    if (!f) return -1;
    if (fseek(f, 0, SEEK_END) != 0) {
        fclose(f);
        return -1;
    }
    long sz = ftell(f);
    fclose(f);
    return sz < 0 ? -1 : (int64_t)sz;
}

/* ==================== C FFI Primitives ==================== */

const char *dm_rt_str_to_cstr(DmString * restrict backing, const DmStr * restrict s) {
    *backing = dm_string_from_bytes(s->ptr, s->len);
    return dm_string_as_cstr(backing);
}

const void *dm_rt_str_as_ptr(const DmStr *s) {
    return (const void *)s->ptr;
}

void dm_rt_ffi_from_cstr(DmString *out, const char *p) {
    if (!p) {
        *out = dm_string_from_static("", 0);
        return;
    }
    *out = dm_string_from_bytes(p, strlen(p));
}

size_t dm_rt_ffi_cstr_len(const char *p) {
    return p ? strlen(p) : 0;
}

void *dm_rt_ffi_alloc(size_t bytes) {
    if (bytes == 0) bytes = 1;
    return calloc(1, bytes);
}

void dm_rt_ffi_free(void *p) {
    free(p);
}

/* ==================== Structured Concurrency (POSIX pthreads / Portable Fallback) ==================== */

#if DM_HAS_PTHREADS

typedef struct {
    pthread_t thread;
    bool joined;
} DmTask;

DmTask *dm_task_spawn(void *(*fn)(void *), void *ctx) {
    DmTask *t = (DmTask *)malloc(sizeof(DmTask));
    if (DM_UNLIKELY(!t)) abort();
    t->joined = false;
    if (DM_UNLIKELY(pthread_create(&t->thread, NULL, fn, ctx) != 0)) {
        free(t);
        fprintf(stderr, "demantoid: pthread_create failed\n");
        abort();
    }
    return t;
}

void dm_task_join(DmTask *t) {
    if (!t) return;
    if (!t->joined) {
        t->joined = true;
        pthread_join(t->thread, NULL);
    }
    free(t);
}

#else

typedef struct {
    bool joined;
} DmTask;

DmTask *dm_task_spawn(void *(*fn)(void *), void *ctx) {
    DmTask *t = (DmTask *)malloc(sizeof(DmTask));
    if (DM_UNLIKELY(!t)) abort();
    t->joined = true;
    if (fn) {
        (void)fn(ctx);
    }
    return t;
}

void dm_task_join(DmTask *t) {
    if (!t) return;
    free(t);
}

#endif

/* ==================== Parallel Runtime (Persistent Thread Pool) ==================== */

int64_t dm_combine_add_i64(int64_t a, int64_t b) { return a + b; }
int64_t dm_combine_mul_i64(int64_t a, int64_t b) { return a * b; }
int64_t dm_combine_min_i64(int64_t a, int64_t b) { return a < b ? a : b; }
int64_t dm_combine_max_i64(int64_t a, int64_t b) { return a > b ? a : b; }
double dm_combine_add_f64(double a, double b) { return a + b; }
double dm_combine_mul_f64(double a, double b) { return a * b; }

#if DM_HAS_PTHREADS

#define DM_MAX_WORKERS 64u

typedef enum {
    DM_PAR_JOB_FOR = 0,
    DM_PAR_JOB_REDUCE_I64 = 1,
    DM_PAR_JOB_REDUCE_F64 = 2
} DmParJobKind;

typedef void (*DmParForFn)(int64_t lo, int64_t hi, void *ctx);
typedef int64_t (*DmParReduceI64Fn)(int64_t lo, int64_t hi, void *ctx);
typedef double (*DmParReduceF64Fn)(int64_t lo, int64_t hi, void *ctx);

typedef struct {
    _Alignas(64) union {
        int64_t i;
        double f;
    } val;
    uint8_t pad[56];
} DmParResultSlot;

_Static_assert(sizeof(DmParResultSlot) == 64, "DmParResultSlot must be 64 bytes");

typedef struct {
    pthread_mutex_t dispatch_mu;
    pthread_mutex_t wake_mu;
    pthread_cond_t wake_cv;
    pthread_mutex_t done_mu;
    pthread_cond_t done_cv;

    uint64_t generation;
    uint32_t configured_threads;
    uint32_t num_workers;
    uint32_t active_bg;

    _Atomic uint32_t remaining_workers;
    _Atomic uint32_t next_chunk;

    DmParJobKind kind;
    int64_t start;
    uint64_t total_u;
    uint64_t chunk_size;
    uint32_t num_chunks;
    void *ctx;
    union {
        DmParForFn for_fn;
        DmParReduceI64Fn red_i64_fn;
        DmParReduceF64Fn red_f64_fn;
    } fn;

    uint32_t worker_ids[DM_MAX_WORKERS];
    DmParResultSlot results[DM_MAX_WORKERS];
} DmParPool;

static DmParPool dm_par_pool = {
    .dispatch_mu = PTHREAD_MUTEX_INITIALIZER,
    .wake_mu = PTHREAD_MUTEX_INITIALIZER,
    .wake_cv = PTHREAD_COND_INITIALIZER,
    .done_mu = PTHREAD_MUTEX_INITIALIZER,
    .done_cv = PTHREAD_COND_INITIALIZER,
    .generation = 0,
    .configured_threads = 1,
    .num_workers = 1,
    .active_bg = 0
};

static pthread_once_t dm_par_config_once = PTHREAD_ONCE_INIT;
static pthread_once_t dm_par_spawn_once = PTHREAD_ONCE_INIT;
static _Thread_local bool dm_in_par_job = false;

static void dm_par_config_init(void) {
    long n = 0;
    const char *env = getenv("DM_NUM_THREADS");
    if (env && env[0] != '\0') {
        char *endp = NULL;
        long parsed = strtol(env, &endp, 10);
        if (endp != env && parsed >= 1) {
            n = parsed;
        }
    }
    if (n <= 0) {
        n = sysconf(_SC_NPROCESSORS_ONLN);
    }
    if (n < 1) n = 1;
    if (n > (long)DM_MAX_WORKERS) n = (long)DM_MAX_WORKERS;
    dm_par_pool.configured_threads = (uint32_t)n;
}

static void dm_par_execute_worker(uint32_t worker_id) {
    DmParJobKind kind = dm_par_pool.kind;
    int64_t start = dm_par_pool.start;
    uint64_t total_u = dm_par_pool.total_u;
    uint32_t num_chunks = dm_par_pool.num_chunks;
    void *ctx = dm_par_pool.ctx;

    if (kind == DM_PAR_JOB_FOR) {
        uint64_t chunk_size = dm_par_pool.chunk_size;
        DmParForFn fn = dm_par_pool.fn.for_fn;
        for (;;) {
            uint32_t c = atomic_fetch_add_explicit(&dm_par_pool.next_chunk, 1u, memory_order_relaxed);
            if (c >= num_chunks) break;
            uint64_t lo_off = (uint64_t)c * chunk_size;
            uint64_t hi_off = lo_off + chunk_size;
            if (hi_off > total_u) hi_off = total_u;
            int64_t lo = (int64_t)((uint64_t)start + lo_off);
            int64_t hi = (int64_t)((uint64_t)start + hi_off);
            fn(lo, hi, ctx);
        }
    } else {
        uint64_t base = total_u / (uint64_t)num_chunks;
        uint64_t rem = total_u % (uint64_t)num_chunks;
        uint64_t wid = (uint64_t)worker_id;
        uint64_t lo_off = wid * base + (wid < rem ? wid : rem);
        uint64_t len_i = base + (wid < rem ? 1u : 0u);
        int64_t lo = (int64_t)((uint64_t)start + lo_off);
        int64_t hi = (int64_t)((uint64_t)start + lo_off + len_i);
        if (kind == DM_PAR_JOB_REDUCE_I64) {
            dm_par_pool.results[worker_id].val.i = dm_par_pool.fn.red_i64_fn(lo, hi, ctx);
        } else {
            dm_par_pool.results[worker_id].val.f = dm_par_pool.fn.red_f64_fn(lo, hi, ctx);
        }
    }
}

static void *dm_par_worker_main(void *arg) {
    uint32_t id = *(const uint32_t *)arg;
    uint64_t my_gen = 0;
    for (;;) {
        pthread_mutex_lock(&dm_par_pool.wake_mu);
        while (dm_par_pool.generation == my_gen) {
            pthread_cond_wait(&dm_par_pool.wake_cv, &dm_par_pool.wake_mu);
        }
        my_gen = dm_par_pool.generation;
        uint32_t active_bg = dm_par_pool.active_bg;
        pthread_mutex_unlock(&dm_par_pool.wake_mu);

        if (id <= active_bg) {
            dm_in_par_job = true;
            dm_par_execute_worker(id);
            dm_in_par_job = false;

            if (atomic_fetch_sub_explicit(&dm_par_pool.remaining_workers, 1u, memory_order_acq_rel) == 1u) {
                pthread_mutex_lock(&dm_par_pool.done_mu);
                pthread_cond_signal(&dm_par_pool.done_cv);
                pthread_mutex_unlock(&dm_par_pool.done_mu);
            }
        }
    }
}

static void dm_par_spawn_workers_init(void) {
    pthread_once(&dm_par_config_once, dm_par_config_init);
    uint32_t target = dm_par_pool.configured_threads;
    atomic_init(&dm_par_pool.remaining_workers, 0u);
    atomic_init(&dm_par_pool.next_chunk, 0u);
    dm_par_pool.worker_ids[0] = 0u;
    uint32_t created = 1u;

    if (target > 1u) {
        pthread_attr_t attr;
        if (pthread_attr_init(&attr) == 0) {
            (void)pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
            for (uint32_t i = 1u; i < target; i++) {
                dm_par_pool.worker_ids[created] = created;
                pthread_t tid;
                if (pthread_create(&tid, &attr, dm_par_worker_main, &dm_par_pool.worker_ids[created]) == 0) {
                    created++;
                } else {
                    break;
                }
            }
            pthread_attr_destroy(&attr);
        }
    }
    dm_par_pool.num_workers = created;
}

static void dm_par_dispatch_and_wait(uint32_t active_bg) {
    atomic_store_explicit(&dm_par_pool.remaining_workers, active_bg, memory_order_relaxed);
    atomic_store_explicit(&dm_par_pool.next_chunk, 0u, memory_order_relaxed);

    pthread_mutex_lock(&dm_par_pool.wake_mu);
    dm_par_pool.active_bg = active_bg;
    dm_par_pool.generation++;
    pthread_cond_broadcast(&dm_par_pool.wake_cv);
    pthread_mutex_unlock(&dm_par_pool.wake_mu);

    dm_in_par_job = true;
    dm_par_execute_worker(0u);
    dm_in_par_job = false;

    if (atomic_load_explicit(&dm_par_pool.remaining_workers, memory_order_acquire) != 0u) {
        pthread_mutex_lock(&dm_par_pool.done_mu);
        while (atomic_load_explicit(&dm_par_pool.remaining_workers, memory_order_acquire) != 0u) {
            pthread_cond_wait(&dm_par_pool.done_cv, &dm_par_pool.done_mu);
        }
        pthread_mutex_unlock(&dm_par_pool.done_mu);
    }
}

int64_t dm_par_num_threads(void) {
    pthread_once(&dm_par_config_once, dm_par_config_init);
    return (int64_t)dm_par_pool.configured_threads;
}

void dm_par_for(
    int64_t start,
    int64_t end,
    int64_t grain,
    void (*chunk_fn)(int64_t lo, int64_t hi, void *ctx),
    void *ctx
) {
    if (DM_UNLIKELY(end <= start || !chunk_fn)) return;
    uint64_t total_u = (uint64_t)end - (uint64_t)start;
    uint64_t grain_u = grain > 1 ? (uint64_t)grain : 1u;

    if (total_u <= grain_u || dm_in_par_job) {
        chunk_fn(start, end, ctx);
        return;
    }

    pthread_once(&dm_par_config_once, dm_par_config_init);
    if (dm_par_pool.configured_threads <= 1u) {
        chunk_fn(start, end, ctx);
        return;
    }

    pthread_once(&dm_par_spawn_once, dm_par_spawn_workers_init);
    uint32_t w = dm_par_pool.num_workers;
    if (w <= 1u || pthread_mutex_trylock(&dm_par_pool.dispatch_mu) != 0) {
        chunk_fn(start, end, ctx);
        return;
    }

    uint64_t max_chunks_by_grain = (total_u - 1u) / grain_u + 1u;
    uint64_t cap_chunks = (uint64_t)w * 16u;
    uint64_t chunk_size;
    uint32_t num_chunks;
    if (max_chunks_by_grain <= cap_chunks) {
        chunk_size = grain_u;
        num_chunks = (uint32_t)max_chunks_by_grain;
    } else {
        chunk_size = (total_u - 1u) / cap_chunks + 1u;
        num_chunks = (uint32_t)((total_u - 1u) / chunk_size + 1u);
    }
    uint32_t active_bg = (num_chunks < w ? num_chunks : w) - 1u;

    dm_par_pool.kind = DM_PAR_JOB_FOR;
    dm_par_pool.start = start;
    dm_par_pool.total_u = total_u;
    dm_par_pool.chunk_size = chunk_size;
    dm_par_pool.num_chunks = num_chunks;
    dm_par_pool.ctx = ctx;
    dm_par_pool.fn.for_fn = chunk_fn;

    dm_par_dispatch_and_wait(active_bg);
    pthread_mutex_unlock(&dm_par_pool.dispatch_mu);
}

int64_t dm_par_reduce_i64(
    int64_t start,
    int64_t end,
    int64_t grain,
    int64_t identity,
    int64_t (*chunk_fn)(int64_t lo, int64_t hi, void *ctx),
    int64_t (*combine)(int64_t a, int64_t b),
    void *ctx
) {
    if (DM_UNLIKELY(end <= start || !chunk_fn)) return identity;
    uint64_t total_u = (uint64_t)end - (uint64_t)start;
    uint64_t grain_u = grain > 1 ? (uint64_t)grain : 1u;

    if (total_u <= grain_u || dm_in_par_job || !combine) {
        return chunk_fn(start, end, ctx);
    }

    pthread_once(&dm_par_config_once, dm_par_config_init);
    if (dm_par_pool.configured_threads <= 1u) {
        return chunk_fn(start, end, ctx);
    }

    pthread_once(&dm_par_spawn_once, dm_par_spawn_workers_init);
    uint32_t w = dm_par_pool.num_workers;
    if (w <= 1u || pthread_mutex_trylock(&dm_par_pool.dispatch_mu) != 0) {
        return chunk_fn(start, end, ctx);
    }

    uint64_t max_chunks = (total_u - 1u) / grain_u + 1u;
    uint32_t num_chunks = max_chunks < (uint64_t)w ? (uint32_t)max_chunks : w;
    uint32_t active_bg = num_chunks - 1u;

    dm_par_pool.kind = DM_PAR_JOB_REDUCE_I64;
    dm_par_pool.start = start;
    dm_par_pool.total_u = total_u;
    dm_par_pool.chunk_size = 0;
    dm_par_pool.num_chunks = num_chunks;
    dm_par_pool.ctx = ctx;
    dm_par_pool.fn.red_i64_fn = chunk_fn;

    dm_par_dispatch_and_wait(active_bg);

    int64_t local_res[DM_MAX_WORKERS];
    for (uint32_t i = 0; i < num_chunks; i++) {
        local_res[i] = dm_par_pool.results[i].val.i;
    }
    pthread_mutex_unlock(&dm_par_pool.dispatch_mu);

    int64_t acc = local_res[0];
    for (uint32_t i = 1u; i < num_chunks; i++) {
        acc = combine(acc, local_res[i]);
    }
    return acc;
}

double dm_par_reduce_f64(
    int64_t start,
    int64_t end,
    int64_t grain,
    double identity,
    double (*chunk_fn)(int64_t lo, int64_t hi, void *ctx),
    double (*combine)(double a, double b),
    void *ctx
) {
    if (DM_UNLIKELY(end <= start || !chunk_fn)) return identity;
    uint64_t total_u = (uint64_t)end - (uint64_t)start;
    uint64_t grain_u = grain > 1 ? (uint64_t)grain : 1u;

    if (total_u <= grain_u || dm_in_par_job || !combine) {
        return chunk_fn(start, end, ctx);
    }

    pthread_once(&dm_par_config_once, dm_par_config_init);
    if (dm_par_pool.configured_threads <= 1u) {
        return chunk_fn(start, end, ctx);
    }

    pthread_once(&dm_par_spawn_once, dm_par_spawn_workers_init);
    uint32_t w = dm_par_pool.num_workers;
    if (w <= 1u || pthread_mutex_trylock(&dm_par_pool.dispatch_mu) != 0) {
        return chunk_fn(start, end, ctx);
    }

    uint64_t max_chunks = (total_u - 1u) / grain_u + 1u;
    uint32_t num_chunks = max_chunks < (uint64_t)w ? (uint32_t)max_chunks : w;
    uint32_t active_bg = num_chunks - 1u;

    dm_par_pool.kind = DM_PAR_JOB_REDUCE_F64;
    dm_par_pool.start = start;
    dm_par_pool.total_u = total_u;
    dm_par_pool.chunk_size = 0;
    dm_par_pool.num_chunks = num_chunks;
    dm_par_pool.ctx = ctx;
    dm_par_pool.fn.red_f64_fn = chunk_fn;

    dm_par_dispatch_and_wait(active_bg);

    double local_res[DM_MAX_WORKERS];
    for (uint32_t i = 0; i < num_chunks; i++) {
        local_res[i] = dm_par_pool.results[i].val.f;
    }
    pthread_mutex_unlock(&dm_par_pool.dispatch_mu);

    double acc = local_res[0];
    for (uint32_t i = 1u; i < num_chunks; i++) {
        acc = combine(acc, local_res[i]);
    }
    return acc;
}

#else

int64_t dm_par_num_threads(void) {
    return 1;
}

void dm_par_for(
    int64_t start,
    int64_t end,
    int64_t grain,
    void (*chunk_fn)(int64_t lo, int64_t hi, void *ctx),
    void *ctx
) {
    (void)grain;
    if (DM_UNLIKELY(end <= start || !chunk_fn)) return;
    chunk_fn(start, end, ctx);
}

int64_t dm_par_reduce_i64(
    int64_t start,
    int64_t end,
    int64_t grain,
    int64_t identity,
    int64_t (*chunk_fn)(int64_t lo, int64_t hi, void *ctx),
    int64_t (*combine)(int64_t a, int64_t b),
    void *ctx
) {
    (void)grain;
    (void)combine;
    if (DM_UNLIKELY(end <= start || !chunk_fn)) return identity;
    return chunk_fn(start, end, ctx);
}

double dm_par_reduce_f64(
    int64_t start,
    int64_t end,
    int64_t grain,
    double identity,
    double (*chunk_fn)(int64_t lo, int64_t hi, void *ctx),
    double (*combine)(double a, double b),
    void *ctx
) {
    (void)grain;
    (void)combine;
    if (DM_UNLIKELY(end <= start || !chunk_fn)) return identity;
    return chunk_fn(start, end, ctx);
}

#endif
