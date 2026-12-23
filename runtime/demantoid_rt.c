#if defined(__linux__) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE
#endif
#ifndef _POSIX_C_SOURCE
#define _POSIX_C_SOURCE 200809L
#endif

#include <errno.h>
#include <limits.h>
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
#include <sched.h>
#include <unistd.h>
#else
#define DM_HAS_PTHREADS 0
#endif

#if !defined(DM_NO_POSIX) && (defined(__unix__) || defined(__APPLE__))
#define DM_HAS_POSIX 1
#include <arpa/inet.h>
#include <dirent.h>
#include <fcntl.h>
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <signal.h>
#include <sys/file.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/types.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>
#if defined(__linux__)
#include <sys/random.h>
#endif
#ifndef MAP_ANONYMOUS
#ifdef MAP_ANON
#define MAP_ANONYMOUS MAP_ANON
#endif
#endif
#else
#define DM_HAS_POSIX 0
#endif

#ifndef PATH_MAX
#define PATH_MAX 4096
#endif

#define DM_ENOSYS_VAL (-38)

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

static DM_NOINLINE DM_COLD void dm_oom_abort(const char *what) {
    fprintf(stderr, "demantoid: allocation overflow or out of memory in %s\n", what);
    abort();
}

static inline size_t dm_checked_add_size(size_t a, size_t b, const char *what) {
    if (DM_UNLIKELY(a > SIZE_MAX - b)) {
        dm_oom_abort(what);
    }
    return a + b;
}

static inline size_t dm_checked_mul_size(size_t a, size_t b, const char *what) {
    if (DM_UNLIKELY(b != 0 && a > SIZE_MAX / b)) {
        dm_oom_abort(what);
    }
    return a * b;
}

static inline size_t dm_grow_cap(size_t cur, size_t min_cap, size_t floor_cap, const char *what) {
    size_t cap = cur < floor_cap ? floor_cap : cur;
    while (cap < min_cap) {
        if (cap > SIZE_MAX / 2u) {
            cap = min_cap;
            break;
        }
        cap *= 2u;
    }
    if (DM_UNLIKELY(cap < min_cap)) {
        dm_oom_abort(what);
    }
    return cap;
}

/* Encode Unicode scalar value `ch` as UTF-8 into `out[4]`. Returns 0 if invalid. */
static inline size_t dm_encode_utf8_char(int32_t ch, char out[4]) {
    uint32_t cp = (uint32_t)ch;
    if (ch < 0 || cp > 0x10FFFFu || (cp >= 0xD800u && cp <= 0xDFFFu)) {
        return 0;
    }
    if (cp <= 0x7Fu) {
        out[0] = (char)cp;
        return 1;
    }
    if (cp <= 0x7FFu) {
        out[0] = (char)(0xC0u | (cp >> 6));
        out[1] = (char)(0x80u | (cp & 0x3Fu));
        return 2;
    }
    if (cp <= 0xFFFFu) {
        out[0] = (char)(0xE0u | (cp >> 12));
        out[1] = (char)(0x80u | ((cp >> 6) & 0x3Fu));
        out[2] = (char)(0x80u | (cp & 0x3Fu));
        return 3;
    }
    out[0] = (char)(0xF0u | (cp >> 18));
    out[1] = (char)(0x80u | ((cp >> 12) & 0x3Fu));
    out[2] = (char)(0x80u | ((cp >> 6) & 0x3Fu));
    out[3] = (char)(0x80u | (cp & 0x3Fu));
    return 4;
}

static int64_t dm_mem_find_sub(const char *hay, size_t hlen, const char *needle, size_t nlen) {
    if (nlen == 0) return 0;
    if (nlen > hlen || !hay || !needle) return -1;
    unsigned char first = (unsigned char)needle[0];
    if (nlen == 1) {
        const char *hit = (const char *)memchr(hay, first, hlen);
        return hit ? (int64_t)(hit - hay) : -1;
    }
    const char *p = hay;
    const char *end = hay + (hlen - nlen) + 1;
    while (p < end) {
        const char *hit = (const char *)memchr(p, first, (size_t)(end - p));
        if (!hit) return -1;
        if (memcmp(hit + 1, needle + 1, nlen - 1) == 0) {
            return (int64_t)(hit - hay);
        }
        p = hit + 1;
    }
    return -1;
}

static int64_t dm_mem_rfind_sub(const char *hay, size_t hlen, const char *needle, size_t nlen) {
    if (nlen == 0) return (int64_t)hlen;
    if (nlen > hlen || !hay || !needle) return -1;
#if defined(__GLIBC__) || defined(_GNU_SOURCE)
    unsigned char first = (unsigned char)needle[0];
    if (nlen == 1) {
        const char *hit = (const char *)memrchr(hay, first, hlen);
        return hit ? (int64_t)(hit - hay) : -1;
    }
    size_t search_len = hlen - nlen + 1;
    while (search_len > 0) {
        const char *hit = (const char *)memrchr(hay, first, search_len);
        if (!hit) return -1;
        if (memcmp(hit + 1, needle + 1, nlen - 1) == 0) {
            return (int64_t)(hit - hay);
        }
        search_len = (size_t)(hit - hay);
    }
    return -1;
#else
    for (size_t i = hlen - nlen + 1; i > 0; i--) {
        if (memcmp(hay + (i - 1), needle, nlen) == 0) {
            return (int64_t)(i - 1);
        }
    }
    return -1;
#endif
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
    size_t total = dm_checked_add_size(
        sizeof(DmHeapStrHeader),
        dm_checked_add_size(len, 1u, "dm_string_from_bytes"),
        "dm_string_from_bytes"
    );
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
    } else {
        memset(data, 0, len);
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
    if ((uint32_t)ch <= 0x7Fu) {
        const char *hit = (const char *)memchr(s.ptr, (unsigned char)ch, s.len);
        return hit ? (int64_t)(hit - s.ptr) : -1;
    }
    char utf8[4];
    size_t n = dm_encode_utf8_char(ch, utf8);
    if (n == 0) return -1;
    return dm_mem_find_sub(s.ptr, s.len, utf8, n);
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
    size_t total = dm_checked_add_size(a.len, b.len, "dm_str_concat");
    if (total <= DM_SSO_MAX) {
        DmString s;
        memset(s.raw, 0, DM_STR_SIZE);
        if (a.len) memcpy(s.raw, a.ptr, a.len);
        if (b.len) memcpy(s.raw + a.len, b.ptr, b.len);
        s.raw[total] = '\0';
        s.raw[DM_SSO_MAX] = (uint8_t)(DM_SSO_MAX - total);
        return s;
    }
    size_t alloc_bytes = dm_checked_add_size(
        sizeof(DmHeapStrHeader),
        dm_checked_add_size(total, 1u, "dm_str_concat"),
        "dm_str_concat"
    );
    DmHeapStrHeader *hdr = (DmHeapStrHeader *)malloc(alloc_bytes);
    if (DM_UNLIKELY(!hdr)) dm_oom_abort("dm_str_concat");
    atomic_init(&hdr->rc, 1);
    hdr->cap = total;
    char *dst = (char *)(hdr + 1);
    if (a.len) memcpy(dst, a.ptr, a.len);
    if (b.len) memcpy(dst + a.len, b.ptr, b.len);
    dst[total] = '\0';
    DmString s;
    dm_str_write_ptr_len(&s, dst, total, DM_TAG_HEAP);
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
    size_t total = dm_checked_add_size(
        sizeof(DmHeapStrHeader),
        dm_checked_add_size(b.cap, 1u, "dm_strbuf_with_capacity"),
        "dm_strbuf_with_capacity"
    );
    DmHeapStrHeader *hdr = (DmHeapStrHeader *)malloc(total);
    if (DM_UNLIKELY(!hdr)) dm_oom_abort("dm_strbuf_with_capacity");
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
    size_t needed = dm_checked_add_size(b->len, extra, "dm_strbuf_grow");
    size_t new_cap = dm_grow_cap(b->cap, needed, 32u, "dm_strbuf_grow");
    size_t total = dm_checked_add_size(
        sizeof(DmHeapStrHeader),
        dm_checked_add_size(new_cap, 1u, "dm_strbuf_grow"),
        "dm_strbuf_grow"
    );
    DmHeapStrHeader *old_hdr = b->ptr ? (((DmHeapStrHeader *)b->ptr) - 1) : NULL;
    DmHeapStrHeader *hdr = (DmHeapStrHeader *)realloc(old_hdr, total);
    if (DM_UNLIKELY(!hdr)) dm_oom_abort("dm_strbuf_grow");
    if (!old_hdr) {
        atomic_init(&hdr->rc, 1);
    }
    hdr->cap = new_cap;
    b->ptr = (char *)(hdr + 1);
    b->cap = new_cap;
}

static inline void dm_strbuf_reserve(DmStringBuf *b, size_t extra) {
    if (DM_UNLIKELY(extra > b->cap - b->len)) {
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
        size_t len = (size_t)n >= sizeof(tmp) ? (sizeof(tmp) - 1u) : (size_t)n;
        DmStr s = { tmp, len };
        dm_strbuf_push_str(b, s);
    }
}

void dm_strbuf_push_bool(DmStringBuf *b, int val) {
    DmStr s = val ? (DmStr){ "true", 4 } : (DmStr){ "false", 5 };
    dm_strbuf_push_str(b, s);
}

void dm_strbuf_push_char(DmStringBuf *b, int32_t ch) {
    if (DM_LIKELY((uint32_t)ch <= 0x7Fu)) {
        size_t len = b->len;
        if (DM_UNLIKELY(len >= b->cap)) {
            dm_strbuf_grow(b, 1);
        }
        b->ptr[len] = (char)ch;
        b->len = len + 1;
        b->ptr[len + 1] = '\0';
        return;
    }
    char utf8[4];
    size_t n = dm_encode_utf8_char(ch, utf8);
    if (n == 0) {
        /* U+FFFD replacement character for invalid scalar values */
        utf8[0] = (char)0xEF;
        utf8[1] = (char)0xBF;
        utf8[2] = (char)0xBD;
        n = 3;
    }
    DmStr s = { utf8, n };
    dm_strbuf_push_str(b, s);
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
    size_t bytes = dm_checked_mul_size(cap, a.elem_size, "dm_array_with_capacity");
    a.data = cap ? (uint8_t *)malloc(bytes) : NULL;
    if (DM_UNLIKELY(cap && !a.data)) dm_oom_abort("dm_array_with_capacity");
    return a;
}

static DM_NOINLINE DM_COLD void dm_array_grow(DmArray *a) {
    size_t min_cap = dm_checked_add_size(a->cap, 1u, "dm_array_grow");
    size_t new_cap = dm_grow_cap(a->cap, min_cap, 8u, "dm_array_grow");
    size_t bytes = dm_checked_mul_size(new_cap, a->elem_size, "dm_array_grow");
    uint8_t *nd = (uint8_t *)realloc(a->data, bytes);
    if (DM_UNLIKELY(!nd)) dm_oom_abort("dm_array_grow");
    a->data = nd;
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
    size_t raw = dm_checked_add_size(dm_pool_header_size(), p.elem_size, "dm_pool_new");
    p.slot_stride = dm_checked_add_size(raw, 7u, "dm_pool_new") & ~(size_t)7u;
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
    if (DM_UNLIKELY(old_cap >= (size_t)UINT32_MAX)) {
        dm_oom_abort("dm_pool_insert");
    }
    size_t new_cap = dm_grow_cap(old_cap, old_cap + 1u, 16u, "dm_pool_insert");
    if (new_cap > (size_t)UINT32_MAX) new_cap = (size_t)UINT32_MAX;
    size_t bytes = dm_checked_mul_size(new_cap, p->slot_stride, "dm_pool_insert");
    uint8_t *nslots = (uint8_t *)realloc(p->slots, bytes);
    if (DM_UNLIKELY(!nslots)) dm_oom_abort("dm_pool_insert");
    p->slots = nslots;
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
    size_t total = dm_checked_add_size(sizeof(DmRegionChunk), cap, "dm_region_chunk_new");
    DmRegionChunk *c = (DmRegionChunk *)malloc(total);
    if (DM_UNLIKELY(!c)) dm_oom_abort("dm_region_chunk_new");
    c->next = NULL;
    c->cap = cap;
    c->used = 0;
    c->_pad = 0;
    return c;
}

DmRegion *dm_region_new(size_t initial_cap) {
    DmRegion *r = (DmRegion *)malloc(sizeof(DmRegion));
    if (DM_UNLIKELY(!r)) dm_oom_abort("dm_region_new");
    r->head = dm_region_chunk_new(initial_cap < 4096 ? 4096 : initial_cap);
    r->total_used = 0;
    return r;
}

static inline size_t dm_sanitize_align(size_t align) {
    if (align <= 8u) return 8u;
    if ((align & (align - 1u)) == 0u) return align;
    /* Round non-power-of-two alignments up to the next power of two */
    size_t p = 8u;
    while (p < align) {
        if (p > SIZE_MAX / 2u) dm_oom_abort("dm_region_alloc");
        p <<= 1;
    }
    return p;
}

void *dm_region_alloc(DmRegion *r, size_t size, size_t align) {
    align = dm_sanitize_align(align);
    DmRegionChunk *c = r->head;
    size_t aligned;
    bool fits = true;
    if (DM_LIKELY(align == 8u)) {
        if (DM_UNLIKELY(c->used > SIZE_MAX - 7u)) {
            fits = false;
            aligned = c->cap;
        } else {
            aligned = (c->used + 7u) & ~(size_t)7u;
        }
    } else {
        uintptr_t cur = (uintptr_t)(c->data + c->used);
        if (DM_UNLIKELY(cur > UINTPTR_MAX - (align - 1u))) {
            fits = false;
            aligned = c->cap;
        } else {
            uintptr_t aligned_addr = (cur + (align - 1u)) & ~(uintptr_t)(align - 1u);
            aligned = (size_t)(aligned_addr - (uintptr_t)c->data);
        }
    }
    if (DM_UNLIKELY(!fits || aligned > c->cap || size > c->cap - aligned)) {
        size_t min_cap = dm_checked_add_size(size, align, "dm_region_alloc");
        size_t next_cap = dm_grow_cap(c->cap, min_cap, 4096u, "dm_region_alloc");
        DmRegionChunk *nc = dm_region_chunk_new(next_cap);
        nc->next = c;
        r->head = nc;
        c = nc;
        if (DM_LIKELY(align == 8u)) {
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
    size_t alloc_len = dm_checked_add_size(src.len, 1u, "dm_region_alloc_string");
    char *mem = (char *)dm_region_alloc(r, alloc_len, 1);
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
    long sz = -1;
    if (fseek(f, 0, SEEK_END) == 0) {
        sz = ftell(f);
        if (fseek(f, 0, SEEK_SET) != 0) {
            sz = -1;
        }
    }
    if (sz > 0) {
        DmStringBuf buf = dm_strbuf_with_capacity((size_t)sz);
        size_t total = 0;
        while (total < (size_t)sz) {
            size_t n = fread(buf.ptr + total, 1, (size_t)sz - total, f);
            if (n == 0) break;
            total += n;
        }
        buf.len = total;
        buf.ptr[total] = '\0';
        fclose(f);
        return dm_strbuf_freeze(&buf);
    }
    clearerr(f);
    DmStringBuf buf = dm_strbuf_with_capacity(4096);
    char chunk[4096];
    for (;;) {
        size_t n = fread(chunk, 1, sizeof(chunk), f);
        if (n > 0) {
            DmStr s = { chunk, n };
            dm_strbuf_push_str(&buf, s);
        }
        if (n < sizeof(chunk)) {
            break;
        }
    }
    fclose(f);
    return dm_strbuf_freeze(&buf);
}

int dm_file_write(DmStr path, DmStr content) {
    DmString owned_path = dm_string_from_bytes(path.ptr, path.len);
    FILE *f = fopen(dm_string_as_cstr(&owned_path), "wb");
    dm_string_drop(&owned_path);
    if (!f) return 0;
    bool ok = true;
    if (content.len > 0) {
        if (fwrite(content.ptr, 1, content.len, f) != content.len) {
            ok = false;
        }
    }
    if (fclose(f) != 0) {
        ok = false;
    }
    return ok ? 1 : 0;
}

int dm_file_exists(DmStr path) {
    DmString owned_path = dm_string_from_bytes(path.ptr, path.len);
#if DM_HAS_POSIX
    struct stat st;
    int exists = (stat(dm_string_as_cstr(&owned_path), &st) == 0) ? 1 : 0;
    dm_string_drop(&owned_path);
    return exists;
#else
    FILE *f = fopen(dm_string_as_cstr(&owned_path), "rb");
    dm_string_drop(&owned_path);
    if (!f) return 0;
    fclose(f);
    return 1;
#endif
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
    return dm_str_index_of_char(*s, ch);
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
    if (DM_UNLIKELY(slen > b->cap - len)) {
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
    if ((uint32_t)ch <= 0x7Fu) {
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
    char utf8[4];
    size_t n = dm_encode_utf8_char(ch, utf8);
    if (n == 0) return -1;
    return dm_mem_rfind_sub(s->ptr, s->len, utf8, n);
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
    char stack_buf[128];
    char *buf = stack_buf;
    size_t cap = sizeof(stack_buf);
    if (t.len >= cap) {
        size_t alloc_sz = dm_checked_add_size(t.len, 1u, "dm_rt_str_parse_f64");
        buf = (char *)malloc(alloc_sz);
        if (DM_UNLIKELY(!buf)) return 0.0;
        cap = alloc_sz;
    }
    size_t out_len = 0;
    for (size_t i = 0; i < t.len && out_len + 1 < cap; i++) {
        char c = t.ptr[i];
        if (c == '_') continue;
        buf[out_len++] = c;
    }
    buf[out_len] = '\0';
    double val = 0.0;
    if (out_len > 0) {
        char *endp = NULL;
        double parsed = strtod(buf, &endp);
        if (endp != buf) val = parsed;
    }
    if (buf != stack_buf) free(buf);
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
    bool ok = true;
    if (content->len > 0) {
        if (fwrite(content->ptr, 1, content->len, f) != content->len) {
            ok = false;
        }
    }
    if (fclose(f) != 0) {
        ok = false;
    }
    return ok ? 1 : 0;
}

int dm_rt_file_remove(const DmStr *path) {
    DmString owned_path = dm_string_from_bytes(path->ptr, path->len);
    int rc = remove(dm_string_as_cstr(&owned_path));
    dm_string_drop(&owned_path);
    return rc == 0 ? 1 : 0;
}

int64_t dm_rt_file_size(const DmStr *path) {
    DmString owned_path = dm_string_from_bytes(path->ptr, path->len);
#if DM_HAS_POSIX
    struct stat st;
    int rc = stat(dm_string_as_cstr(&owned_path), &st);
    dm_string_drop(&owned_path);
    if (rc != 0) return -1;
    return (int64_t)st.st_size;
#else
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
#endif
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
            uint64_t hi_off = (chunk_size > total_u - lo_off) ? total_u : (lo_off + chunk_size);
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


/* ============================================================================
 * Phase 0 Tier B: Buffer/FFI/Stdio, OS/Env/Term, FS/FD, Kernel IPC/Mmap/Poll/
 * Signals, CSPRNG, Subprocess, and Networking/DNS Runtime Shims
 * ========================================================================== */

#if DM_HAS_POSIX
static inline int32_t dm_neg_errno(void) {
    int e = errno;
    return e > 0 ? -(int32_t)e : -1;
}

static inline void dm_set_cloexec(int fd) {
    int flags = fcntl(fd, F_GETFD, 0);
    if (flags >= 0) {
        (void)fcntl(fd, F_SETFD, flags | FD_CLOEXEC);
    }
}
#endif

/* ==================== Buffer / FFI / Sleep / Stdio Helpers ==================== */

void dm_rt_ffi_bytes_from_ptr(DmStr *out, const void *ptr, size_t len) {
    if (!out) return;
    if (!ptr || len == 0) {
        out->ptr = "";
        out->len = 0;
        return;
    }
    out->ptr = (const char *)ptr;
    out->len = len;
}

void dm_rt_ffi_string_from_ptr(DmString *out, const void *ptr, size_t len) {
    if (!out) return;
    if (!ptr || len == 0) {
        *out = dm_string_from_static("", 0);
        return;
    }
    *out = dm_string_from_bytes((const char *)ptr, len);
}

void *dm_rt_array_data_ptr(DmArray *a) {
    return a ? (void *)a->data : NULL;
}

void dm_rt_array_resize_u8(DmArray *a, size_t new_len) {
    if (!a) return;
    if (a->elem_size == 0) a->elem_size = 1;
    if (new_len > a->cap) {
        size_t new_cap = dm_grow_cap(a->cap, new_len, 16u, "dm_rt_array_resize_u8");
        size_t bytes = dm_checked_mul_size(new_cap, a->elem_size, "dm_rt_array_resize_u8");
        uint8_t *nd = (uint8_t *)realloc(a->data, bytes);
        if (DM_UNLIKELY(!nd)) dm_oom_abort("dm_rt_array_resize_u8");
        a->data = nd;
        a->cap = new_cap;
    }
    if (new_len > a->len && a->data) {
        memset(a->data + a->len * a->elem_size, 0, (new_len - a->len) * a->elem_size);
    }
    a->len = new_len;
}

void dm_rt_sleep_ns(int64_t ns) {
    if (ns <= 0) return;
#if DM_HAS_POSIX
    struct timespec req;
    struct timespec rem;
    req.tv_sec = (time_t)(ns / 1000000000LL);
    req.tv_nsec = (long)(ns % 1000000000LL);
    while (nanosleep(&req, &rem) == -1 && errno == EINTR) {
        req = rem;
    }
#else
    (void)ns;
#endif
}

int32_t dm_rt_stdin_read_line(DmString *out) {
    DmStringBuf buf = dm_strbuf_new();
    bool got_any = false;
    for (;;) {
        int ch = fgetc(stdin);
        if (ch == EOF) {
            break;
        }
        got_any = true;
        if (ch == '\n') {
            break;
        }
        dm_rt_strbuf_push_byte(&buf, (uint8_t)ch);
    }
    if (!got_any) {
        dm_strbuf_drop(&buf);
        if (out) *out = dm_string_from_static("", 0);
        return -1;
    }
    if (buf.len > 0 && buf.ptr[buf.len - 1] == '\r') {
        buf.len--;
        buf.ptr[buf.len] = '\0';
    }
    size_t n = buf.len;
    if (out) {
        *out = dm_strbuf_freeze(&buf);
    } else {
        dm_strbuf_drop(&buf);
    }
    return n > (size_t)INT32_MAX ? INT32_MAX : (int32_t)n;
}

void dm_rt_stdin_read_all(DmString *out) {
    DmStringBuf buf = dm_strbuf_with_capacity(4096);
    char chunk[4096];
    for (;;) {
        size_t n = fread(chunk, 1, sizeof(chunk), stdin);
        if (n > 0) {
            DmStr s = { chunk, n };
            dm_strbuf_push_str(&buf, s);
        }
        if (n < sizeof(chunk)) {
            break;
        }
    }
    if (out) {
        *out = dm_strbuf_freeze(&buf);
    } else {
        dm_strbuf_drop(&buf);
    }
}

void dm_rt_eprint_str(const DmStr *s) {
    if (s && s->len > 0) {
        fwrite(s->ptr, 1, s->len, stderr);
    }
}

void dm_rt_stdout_flush(void) {
    fflush(stdout);
}

void dm_rt_stderr_flush(void) {
    fflush(stderr);
}

/* ==================== OS / Env / Term / Sysinfo ==================== */

int32_t dm_sys_errno(void) {
    return (int32_t)errno;
}

void dm_sys_strerror(DmString *out, int32_t err) {
    if (!out) return;
    uint32_t ue = err < 0 ? (uint32_t)0 - (uint32_t)err : (uint32_t)err;
    if (ue > (uint32_t)INT_MAX) {
        *out = dm_string_from_static("unknown error", 13);
        return;
    }
    int e = (int)ue;
#if DM_HAS_POSIX
    char buf[256];
    buf[0] = '\0';
#if defined(__GLIBC__) && defined(_GNU_SOURCE)
    const char *msg = strerror_r(e, buf, sizeof(buf));
    if (msg) {
        *out = dm_string_from_bytes(msg, strlen(msg));
    } else {
        *out = dm_string_from_static("unknown error", 13);
    }
#else
    if (strerror_r(e, buf, sizeof(buf)) == 0) {
        *out = dm_string_from_bytes(buf, strlen(buf));
    } else {
        *out = dm_string_from_static("unknown error", 13);
    }
#endif
#else
    const char *msg = strerror(e);
    if (msg) {
        *out = dm_string_from_bytes(msg, strlen(msg));
    } else {
        *out = dm_string_from_static("unknown error", 13);
    }
#endif
}

int64_t dm_os_pid(void) {
#if DM_HAS_POSIX
    return (int64_t)getpid();
#else
    return 0;
#endif
}

int64_t dm_os_ppid(void) {
#if DM_HAS_POSIX
    return (int64_t)getppid();
#else
    return 0;
#endif
}

int64_t dm_os_uid(void) {
#if DM_HAS_POSIX
    return (int64_t)getuid();
#else
    return 0;
#endif
}

int64_t dm_os_gid(void) {
#if DM_HAS_POSIX
    return (int64_t)getgid();
#else
    return 0;
#endif
}

int64_t dm_os_page_size(void) {
#if DM_HAS_POSIX
    long p = sysconf(_SC_PAGESIZE);
    return p > 0 ? (int64_t)p : 4096;
#else
    return 4096;
#endif
}

int64_t dm_os_cpu_count(void) {
#if DM_HAS_POSIX
    long n = sysconf(_SC_NPROCESSORS_ONLN);
    return n > 0 ? (int64_t)n : 1;
#else
    return 1;
#endif
}

void dm_os_hostname(DmString *out) {
    if (!out) return;
#if DM_HAS_POSIX
    char buf[256];
    if (gethostname(buf, sizeof(buf)) == 0) {
        buf[sizeof(buf) - 1] = '\0';
        *out = dm_string_from_bytes(buf, strlen(buf));
    } else {
        *out = dm_string_from_static("", 0);
    }
#else
    *out = dm_string_from_static("", 0);
#endif
}

void dm_os_cwd(DmString *out) {
    if (!out) return;
#if DM_HAS_POSIX
    char stack_buf[1024];
    if (getcwd(stack_buf, sizeof(stack_buf)) != NULL) {
        *out = dm_string_from_bytes(stack_buf, strlen(stack_buf));
        return;
    }
    size_t cap = 2048;
    while (errno == ERANGE && cap <= 1048576u) {
        char *heap_buf = (char *)malloc(cap);
        if (!heap_buf) break;
        if (getcwd(heap_buf, cap) != NULL) {
            *out = dm_string_from_bytes(heap_buf, strlen(heap_buf));
            free(heap_buf);
            return;
        }
        int saved = errno;
        free(heap_buf);
        errno = saved;
        cap *= 2;
    }
    *out = dm_string_from_static("", 0);
#else
    *out = dm_string_from_static("", 0);
#endif
}

int32_t dm_os_chdir(const DmStr *path) {
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    DmString owned = dm_string_from_bytes(path->ptr, path->len);
    int rc = chdir(dm_string_as_cstr(&owned));
    int saved = errno;
    dm_string_drop(&owned);
    if (rc != 0) {
        errno = saved;
        return dm_neg_errno();
    }
    return 0;
#else
    (void)path;
    return DM_ENOSYS_VAL;
#endif
}

void dm_os_temp_dir(DmString *out) {
    if (!out) return;
    const char *v = getenv("TMPDIR");
    if (!v || v[0] == '\0') v = getenv("TEMP");
    if (!v || v[0] == '\0') v = getenv("TMP");
    if (v && v[0] != '\0') {
        *out = dm_string_from_bytes(v, strlen(v));
        return;
    }
    *out = dm_string_from_static("/tmp", 4);
}

void dm_os_home_dir(DmString *out) {
    if (!out) return;
    const char *v = getenv("HOME");
    if (!v || v[0] == '\0') v = getenv("USERPROFILE");
    if (v && v[0] != '\0') {
        *out = dm_string_from_bytes(v, strlen(v));
        return;
    }
    *out = dm_string_from_static("", 0);
}

int32_t dm_os_env_set(const DmStr *k, const DmStr *v) {
#if DM_HAS_POSIX
    if (!k || k->len == 0) return -EINVAL;
    DmString ok = dm_string_from_bytes(k->ptr, k->len);
    DmString ov = v ? dm_string_from_bytes(v->ptr, v->len) : dm_string_from_static("", 0);
    int rc = setenv(dm_string_as_cstr(&ok), dm_string_as_cstr(&ov), 1);
    int saved = errno;
    dm_string_drop(&ok);
    dm_string_drop(&ov);
    if (rc != 0) {
        errno = saved;
        return dm_neg_errno();
    }
    return 0;
#else
    (void)k;
    (void)v;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_os_env_remove(const DmStr *k) {
#if DM_HAS_POSIX
    if (!k || k->len == 0) return -EINVAL;
    DmString ok = dm_string_from_bytes(k->ptr, k->len);
    int rc = unsetenv(dm_string_as_cstr(&ok));
    int saved = errno;
    dm_string_drop(&ok);
    if (rc != 0) {
        errno = saved;
        return dm_neg_errno();
    }
    return 0;
#else
    (void)k;
    return DM_ENOSYS_VAL;
#endif
}

void dm_os_exit(int32_t code) {
    exit((int)code);
}

bool dm_os_isatty(int32_t fd) {
#if DM_HAS_POSIX
    return isatty((int)fd) != 0;
#else
    (void)fd;
    return false;
#endif
}

int64_t dm_os_term_cols(void) {
#if DM_HAS_POSIX
    struct winsize ws;
    if (ioctl(STDOUT_FILENO, TIOCGWINSZ, &ws) == 0 && ws.ws_col > 0) {
        return (int64_t)ws.ws_col;
    }
    return 80;
#else
    return 80;
#endif
}

int64_t dm_os_term_rows(void) {
#if DM_HAS_POSIX
    struct winsize ws;
    if (ioctl(STDOUT_FILENO, TIOCGWINSZ, &ws) == 0 && ws.ws_row > 0) {
        return (int64_t)ws.ws_row;
    }
    return 24;
#else
    return 24;
#endif
}

/* ==================== Filesystem & FD (std.fs & std.sys) ==================== */

int32_t dm_fs_open(const DmStr *path, int32_t flags, int32_t mode) {
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    bool rd = (flags & 1) != 0;
    bool wr = (flags & 2) != 0;
    bool ap = (flags & 4) != 0;
    int oflags = 0;
    if (rd && (wr || ap)) {
        oflags = O_RDWR;
    } else if (wr || ap) {
        oflags = O_WRONLY;
    } else {
        oflags = O_RDONLY;
    }
    if (ap) oflags |= O_APPEND;
    if (flags & 8) oflags |= O_CREAT;
    if (flags & 16) oflags |= O_TRUNC;
    if (flags & 32) oflags |= O_EXCL;
#ifdef O_CLOEXEC
    oflags |= O_CLOEXEC;
#endif
    mode_t m = mode > 0 ? (mode_t)mode : (mode_t)0644;
    DmString owned = dm_string_from_bytes(path->ptr, path->len);
    const char *cpath = dm_string_as_cstr(&owned);
    int fd;
    do {
        fd = open(cpath, oflags, m);
    } while (fd < 0 && errno == EINTR);
    int saved = errno;
    dm_string_drop(&owned);
    if (fd < 0) {
        errno = saved;
        return dm_neg_errno();
    }
#ifndef O_CLOEXEC
    dm_set_cloexec(fd);
#endif
    return (int32_t)fd;
#else
    (void)path;
    (void)flags;
    (void)mode;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_close(int32_t fd) {
    if (fd < 0) return 0;
#if DM_HAS_POSIX
    return close((int)fd) == 0 ? 0 : dm_neg_errno();
#else
    return DM_ENOSYS_VAL;
#endif
}

int64_t dm_fs_read(int32_t fd, void *buf, int64_t len) {
#if DM_HAS_POSIX
    if (len <= 0) return 0;
    if (!buf) return -EINVAL;
    ssize_t n;
    do {
        n = read((int)fd, buf, (size_t)len);
    } while (n < 0 && errno == EINTR);
    return n < 0 ? (int64_t)dm_neg_errno() : (int64_t)n;
#else
    (void)fd;
    (void)buf;
    (void)len;
    return (int64_t)DM_ENOSYS_VAL;
#endif
}

int64_t dm_fs_write(int32_t fd, const void *buf, int64_t len) {
#if DM_HAS_POSIX
    if (len <= 0) return 0;
    if (!buf) return -EINVAL;
    ssize_t n;
    do {
        n = write((int)fd, buf, (size_t)len);
    } while (n < 0 && errno == EINTR);
    return n < 0 ? (int64_t)dm_neg_errno() : (int64_t)n;
#else
    (void)fd;
    (void)buf;
    (void)len;
    return (int64_t)DM_ENOSYS_VAL;
#endif
}

int64_t dm_fs_seek(int32_t fd, int64_t offset, int32_t whence) {
#if DM_HAS_POSIX
    int w;
    if (whence == 0) w = SEEK_SET;
    else if (whence == 1) w = SEEK_CUR;
    else if (whence == 2) w = SEEK_END;
    else return -EINVAL;
    off_t pos = lseek((int)fd, (off_t)offset, w);
    return pos == (off_t)-1 ? (int64_t)dm_neg_errno() : (int64_t)pos;
#else
    (void)fd;
    (void)offset;
    (void)whence;
    return (int64_t)DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_flush(int32_t fd) {
#if DM_HAS_POSIX
    return fsync((int)fd) == 0 ? 0 : dm_neg_errno();
#else
    (void)fd;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_truncate(int32_t fd, int64_t size) {
#if DM_HAS_POSIX
    int rc;
    do {
        rc = ftruncate((int)fd, (off_t)size);
    } while (rc < 0 && errno == EINTR);
    return rc == 0 ? 0 : dm_neg_errno();
#else
    (void)fd;
    (void)size;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_flock(int32_t fd, int32_t op) {
#if DM_HAS_POSIX
    int lop = 0;
    if (op & 1) lop |= LOCK_SH;
    if (op & 2) lop |= LOCK_EX;
    if (op & 4) lop |= LOCK_NB;
    if (op & 8) lop |= LOCK_UN;
    int rc;
    do {
        rc = flock((int)fd, lop);
    } while (rc < 0 && errno == EINTR);
    return rc == 0 ? 0 : dm_neg_errno();
#else
    (void)fd;
    (void)op;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_stat(const DmStr *path, int32_t follow_links, DmArray *out_i64) {
#if DM_HAS_POSIX
    if (out_i64) {
        if (out_i64->elem_size == 0) out_i64->elem_size = sizeof(int64_t);
        dm_array_clear(out_i64);
    }
    if (!path || path->len == 0) return -EINVAL;
    DmString owned = dm_string_from_bytes(path->ptr, path->len);
    struct stat st;
    int rc = follow_links ? stat(dm_string_as_cstr(&owned), &st)
                          : lstat(dm_string_as_cstr(&owned), &st);
    int saved = errno;
    dm_string_drop(&owned);
    if (rc != 0) {
        errno = saved;
        return dm_neg_errno();
    }
    int64_t ftype = 4;
    if (S_ISREG(st.st_mode)) ftype = 1;
    else if (S_ISDIR(st.st_mode)) ftype = 2;
    else if (S_ISLNK(st.st_mode)) ftype = 3;
#if defined(__APPLE__)
    int64_t mtime_ms = (int64_t)st.st_mtimespec.tv_sec * 1000LL + (int64_t)(st.st_mtimespec.tv_nsec / 1000000L);
    int64_t atime_ms = (int64_t)st.st_atimespec.tv_sec * 1000LL + (int64_t)(st.st_atimespec.tv_nsec / 1000000L);
#else
    int64_t mtime_ms = (int64_t)st.st_mtim.tv_sec * 1000LL + (int64_t)(st.st_mtim.tv_nsec / 1000000L);
    int64_t atime_ms = (int64_t)st.st_atim.tv_sec * 1000LL + (int64_t)(st.st_atim.tv_nsec / 1000000L);
#endif
    if (out_i64) {
        int64_t vals[8] = {
            ftype,
            (int64_t)st.st_size,
            (int64_t)st.st_mode,
            mtime_ms,
            atime_ms,
            (int64_t)st.st_uid,
            (int64_t)st.st_gid,
            (int64_t)st.st_ino
        };
        for (size_t i = 0; i < 8; i++) {
            dm_array_push(out_i64, &vals[i]);
        }
    }
    return 0;
#else
    if (out_i64) dm_array_clear(out_i64);
    (void)path;
    (void)follow_links;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_mkdir(const DmStr *path, int32_t mode) {
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    mode_t m = mode > 0 ? (mode_t)mode : (mode_t)0755;
    DmString owned = dm_string_from_bytes(path->ptr, path->len);
    int rc = mkdir(dm_string_as_cstr(&owned), m);
    int saved = errno;
    dm_string_drop(&owned);
    if (rc != 0) {
        errno = saved;
        return dm_neg_errno();
    }
    return 0;
#else
    (void)path;
    (void)mode;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_rmdir(const DmStr *path) {
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    DmString owned = dm_string_from_bytes(path->ptr, path->len);
    int rc = rmdir(dm_string_as_cstr(&owned));
    int saved = errno;
    dm_string_drop(&owned);
    if (rc != 0) {
        errno = saved;
        return dm_neg_errno();
    }
    return 0;
#else
    (void)path;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_rename(const DmStr *src, const DmStr *dst) {
#if DM_HAS_POSIX
    if (!src || src->len == 0 || !dst || dst->len == 0) return -EINVAL;
    DmString osrc = dm_string_from_bytes(src->ptr, src->len);
    DmString odst = dm_string_from_bytes(dst->ptr, dst->len);
    int rc = rename(dm_string_as_cstr(&osrc), dm_string_as_cstr(&odst));
    int saved = errno;
    dm_string_drop(&osrc);
    dm_string_drop(&odst);
    if (rc != 0) {
        errno = saved;
        return dm_neg_errno();
    }
    return 0;
#else
    (void)src;
    (void)dst;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_symlink(const DmStr *target, const DmStr *linkpath) {
#if DM_HAS_POSIX
    if (!target || target->len == 0 || !linkpath || linkpath->len == 0) return -EINVAL;
    DmString otgt = dm_string_from_bytes(target->ptr, target->len);
    DmString olnk = dm_string_from_bytes(linkpath->ptr, linkpath->len);
    int rc = symlink(dm_string_as_cstr(&otgt), dm_string_as_cstr(&olnk));
    int saved = errno;
    dm_string_drop(&otgt);
    dm_string_drop(&olnk);
    if (rc != 0) {
        errno = saved;
        return dm_neg_errno();
    }
    return 0;
#else
    (void)target;
    (void)linkpath;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_readlink(DmString *out, const DmStr *path) {
    if (out) *out = dm_string_from_static("", 0);
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    DmString owned = dm_string_from_bytes(path->ptr, path->len);
    const char *cpath = dm_string_as_cstr(&owned);
    size_t cap = 256;
    for (;;) {
        char *buf = (char *)malloc(cap);
        if (!buf) {
            dm_string_drop(&owned);
            return -ENOMEM;
        }
        ssize_t n = readlink(cpath, buf, cap);
        if (n < 0) {
            int saved = errno;
            free(buf);
            dm_string_drop(&owned);
            errno = saved;
            return dm_neg_errno();
        }
        if ((size_t)n < cap) {
            if (out) *out = dm_string_from_bytes(buf, (size_t)n);
            free(buf);
            dm_string_drop(&owned);
            return 0;
        }
        free(buf);
        if (cap > 1048576u) {
            dm_string_drop(&owned);
            return -ENAMETOOLONG;
        }
        cap *= 2;
    }
#else
    (void)path;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_chmod(const DmStr *path, int32_t mode) {
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    DmString owned = dm_string_from_bytes(path->ptr, path->len);
    int rc = chmod(dm_string_as_cstr(&owned), (mode_t)mode);
    int saved = errno;
    dm_string_drop(&owned);
    if (rc != 0) {
        errno = saved;
        return dm_neg_errno();
    }
    return 0;
#else
    (void)path;
    (void)mode;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_realpath(DmString *out, const DmStr *path) {
    if (out) *out = dm_string_from_static("", 0);
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    DmString owned = dm_string_from_bytes(path->ptr, path->len);
    char *resolved = realpath(dm_string_as_cstr(&owned), NULL);
    int saved = errno;
    dm_string_drop(&owned);
    if (!resolved) {
        errno = saved;
        return dm_neg_errno();
    }
    if (out) *out = dm_string_from_bytes(resolved, strlen(resolved));
    free(resolved);
    return 0;
#else
    (void)path;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_read_dir(DmArray *out_strings, const DmStr *path) {
#if DM_HAS_POSIX
    if (!path || path->len == 0 || !out_strings) return -EINVAL;
    if (out_strings->elem_size == 0) out_strings->elem_size = sizeof(DmString);
    DmString owned = dm_string_from_bytes(path->ptr, path->len);
    DIR *dir = opendir(dm_string_as_cstr(&owned));
    int saved = errno;
    dm_string_drop(&owned);
    if (!dir) {
        errno = saved;
        return dm_neg_errno();
    }
    for (;;) {
        errno = 0;
        struct dirent *ent = readdir(dir);
        if (!ent) {
            saved = errno;
            closedir(dir);
            if (saved != 0) {
                errno = saved;
                return dm_neg_errno();
            }
            return 0;
        }
        if (strcmp(ent->d_name, ".") == 0 || strcmp(ent->d_name, "..") == 0) {
            continue;
        }
        DmString name = dm_string_from_bytes(ent->d_name, strlen(ent->d_name));
        dm_array_push(out_strings, &name);
    }
#else
    (void)out_strings;
    (void)path;
    return DM_ENOSYS_VAL;
#endif
}

#if DM_HAS_POSIX
static char *dm_fs_make_temp_template(const DmStr *prefix) {
    DmString tdir;
    dm_os_temp_dir(&tdir);
    DmStr td = dm_string_as_str(&tdir);
    bool need_slash = td.len > 0 && td.ptr[td.len - 1] != '/';
    size_t plen = prefix ? prefix->len : 0;
    size_t slash_len = need_slash ? 1u : 0u;
    if (td.len > SIZE_MAX - slash_len ||
        td.len + slash_len > SIZE_MAX - plen ||
        td.len + slash_len + plen > SIZE_MAX - 7u) {
        dm_string_drop(&tdir);
        return NULL;
    }
    size_t total = td.len + slash_len + plen + 6u;
    char *tmpl = (char *)malloc(total + 1u);
    if (!tmpl) {
        dm_string_drop(&tdir);
        return NULL;
    }
    size_t off = 0;
    if (td.len > 0) {
        memcpy(tmpl + off, td.ptr, td.len);
        off += td.len;
    }
    if (need_slash) {
        tmpl[off++] = '/';
    }
    if (plen > 0) {
        memcpy(tmpl + off, prefix->ptr, plen);
        off += plen;
    }
    memcpy(tmpl + off, "XXXXXX", 6u);
    tmpl[off + 6u] = '\0';
    dm_string_drop(&tdir);
    return tmpl;
}
#endif

int32_t dm_fs_mkstemp(DmString *out_path, const DmStr *prefix) {
    if (out_path) *out_path = dm_string_from_static("", 0);
#if DM_HAS_POSIX
    char *tmpl = dm_fs_make_temp_template(prefix);
    if (!tmpl) return -ENOMEM;
    int fd = mkstemp(tmpl);
    if (fd < 0) {
        int saved = errno;
        free(tmpl);
        errno = saved;
        return dm_neg_errno();
    }
    dm_set_cloexec(fd);
    if (out_path) *out_path = dm_string_from_bytes(tmpl, strlen(tmpl));
    free(tmpl);
    return (int32_t)fd;
#else
    (void)prefix;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_mkdtemp(DmString *out_path, const DmStr *prefix) {
    if (out_path) *out_path = dm_string_from_static("", 0);
#if DM_HAS_POSIX
    char *tmpl = dm_fs_make_temp_template(prefix);
    if (!tmpl) return -ENOMEM;
    char *res = mkdtemp(tmpl);
    if (!res) {
        int saved = errno;
        free(tmpl);
        errno = saved;
        return dm_neg_errno();
    }
    if (out_path) *out_path = dm_string_from_bytes(res, strlen(res));
    free(tmpl);
    return 0;
#else
    (void)prefix;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_read_bytes(DmArray *out_u8, const DmStr *path) {
#if DM_HAS_POSIX
    if (!out_u8 || !path || path->len == 0) return -EINVAL;
    out_u8->elem_size = 1;
    out_u8->len = 0;
    int32_t fd = dm_fs_open(path, 1, 0);
    if (fd < 0) return fd;
    struct stat st;
    if (fstat((int)fd, &st) == 0 && S_ISREG(st.st_mode) && st.st_size > 0) {
        size_t need = (size_t)st.st_size;
        if (need > out_u8->cap) {
            uint8_t *nd = (uint8_t *)realloc(out_u8->data, need);
            if (DM_UNLIKELY(!nd)) {
                close((int)fd);
                abort();
            }
            out_u8->data = nd;
            out_u8->cap = need;
        }
    }
    for (;;) {
        if (out_u8->cap - out_u8->len < 4096u) {
            size_t min_cap = dm_checked_add_size(out_u8->len, 4096u, "dm_fs_read_bytes");
            size_t new_cap = dm_grow_cap(out_u8->cap, min_cap, 4096u, "dm_fs_read_bytes");
            uint8_t *nd = (uint8_t *)realloc(out_u8->data, new_cap);
            if (DM_UNLIKELY(!nd)) {
                close((int)fd);
                dm_oom_abort("dm_fs_read_bytes");
            }
            out_u8->data = nd;
            out_u8->cap = new_cap;
        }
        ssize_t n;
        do {
            n = read((int)fd, out_u8->data + out_u8->len, out_u8->cap - out_u8->len);
        } while (n < 0 && errno == EINTR);
        if (n < 0) {
            int32_t err = dm_neg_errno();
            close((int)fd);
            return err;
        }
        if (n == 0) break;
        out_u8->len += (size_t)n;
    }
    close((int)fd);
    return 0;
#else
    (void)out_u8;
    (void)path;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_fs_write_bytes(const DmStr *path, const DmStr *bytes) {
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    int32_t fd = dm_fs_open(path, 2 | 8 | 16, 0644);
    if (fd < 0) return fd;
    size_t off = 0;
    size_t len = bytes ? bytes->len : 0;
    while (off < len) {
        ssize_t n;
        do {
            n = write((int)fd, bytes->ptr + off, len - off);
        } while (n < 0 && errno == EINTR);
        if (n < 0) {
            int32_t err = dm_neg_errno();
            close((int)fd);
            return err;
        }
        off += (size_t)n;
    }
    if (close((int)fd) != 0) {
        return dm_neg_errno();
    }
    return 0;
#else
    (void)path;
    (void)bytes;
    return DM_ENOSYS_VAL;
#endif
}

/* ==================== Kernel IPC, Mmap, Poll & Signals ==================== */

int32_t dm_sys_pipe(int32_t *out_r, int32_t *out_w) {
#if DM_HAS_POSIX
    int fds[2];
    if (pipe(fds) != 0) return dm_neg_errno();
    dm_set_cloexec(fds[0]);
    dm_set_cloexec(fds[1]);
    if (out_r) *out_r = (int32_t)fds[0];
    if (out_w) *out_w = (int32_t)fds[1];
    return 0;
#else
    if (out_r) *out_r = -1;
    if (out_w) *out_w = -1;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_sys_fcntl_nonblock(int32_t fd, int32_t enable) {
#if DM_HAS_POSIX
    int flags = fcntl((int)fd, F_GETFL, 0);
    if (flags < 0) return dm_neg_errno();
    if (enable) flags |= O_NONBLOCK;
    else flags &= ~O_NONBLOCK;
    return fcntl((int)fd, F_SETFL, flags) == 0 ? 0 : dm_neg_errno();
#else
    (void)fd;
    (void)enable;
    return DM_ENOSYS_VAL;
#endif
}

void *dm_sys_mmap(int64_t len, int32_t prot, int32_t flags, int32_t fd, int64_t offset) {
#if DM_HAS_POSIX
    if (len <= 0) return NULL;
    int p = PROT_NONE;
    if (prot & 1) p |= PROT_READ;
    if (prot & 2) p |= PROT_WRITE;
    if (prot & 4) p |= PROT_EXEC;
    int f = 0;
    if (flags & 1) f |= MAP_SHARED;
    if (flags & 2) f |= MAP_PRIVATE;
#ifdef MAP_ANONYMOUS
    if (flags & 4) f |= MAP_ANONYMOUS;
#endif
    int use_fd = (flags & 4) ? -1 : (int)fd;
    void *ptr = mmap(NULL, (size_t)len, p, f, use_fd, (off_t)offset);
    return (ptr == MAP_FAILED) ? NULL : ptr;
#else
    (void)len;
    (void)prot;
    (void)flags;
    (void)fd;
    (void)offset;
    return NULL;
#endif
}

int32_t dm_sys_munmap(void *ptr, int64_t len) {
#if DM_HAS_POSIX
    if (!ptr || len <= 0) return -EINVAL;
    return munmap(ptr, (size_t)len) == 0 ? 0 : dm_neg_errno();
#else
    (void)ptr;
    (void)len;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_sys_mprotect(void *ptr, int64_t len, int32_t prot) {
#if DM_HAS_POSIX
    if (!ptr || len <= 0) return -EINVAL;
    int p = PROT_NONE;
    if (prot & 1) p |= PROT_READ;
    if (prot & 2) p |= PROT_WRITE;
    if (prot & 4) p |= PROT_EXEC;
    return mprotect(ptr, (size_t)len, p) == 0 ? 0 : dm_neg_errno();
#else
    (void)ptr;
    (void)len;
    (void)prot;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_sys_poll_fd(int32_t fd, int32_t events, int32_t timeout_ms) {
#if DM_HAS_POSIX
    struct pollfd pfd;
    pfd.fd = (int)fd;
    pfd.events = 0;
    pfd.revents = 0;
    if (events & 1) pfd.events |= POLLIN;
    if (events & 2) pfd.events |= POLLOUT;
    int64_t deadline_ns = timeout_ms > 0
        ? (dm_rt_time_monotonic_ns() + (int64_t)timeout_ms * 1000000LL)
        : 0;
    int rc;
    for (;;) {
        int cur_to = (int)timeout_ms;
        if (timeout_ms > 0) {
            int64_t rem_ns = deadline_ns - dm_rt_time_monotonic_ns();
            if (rem_ns <= 0) {
                rc = 0;
                break;
            }
            int64_t rem_ms = (rem_ns + 999999LL) / 1000000LL;
            cur_to = rem_ms > (int64_t)INT_MAX ? INT_MAX : (int)rem_ms;
        }
        rc = poll(&pfd, 1, cur_to);
        if (rc < 0 && errno == EINTR) continue;
        break;
    }
    if (rc < 0) return dm_neg_errno();
    if (rc == 0) return 0;
    int32_t rev = 0;
    if (pfd.revents & POLLIN) rev |= 1;
    if (pfd.revents & POLLOUT) rev |= 2;
    if (pfd.revents & (POLLERR | POLLNVAL)) rev |= 4;
    if (pfd.revents & POLLHUP) rev |= 8;
    return rev;
#else
    (void)fd;
    (void)events;
    (void)timeout_ms;
    return DM_ENOSYS_VAL;
#endif
}

static _Atomic uint32_t dm_sig_flags[64];

#if DM_HAS_POSIX
static void dm_sig_flag_handler(int sig) {
    if (sig >= 0 && sig < 64) {
        atomic_store_explicit(&dm_sig_flags[sig], 1u, memory_order_release);
    }
}
#endif

int32_t dm_sig_install_flag(int32_t sig) {
#if DM_HAS_POSIX
    if (sig <= 0 || sig >= 64) return -EINVAL;
    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = dm_sig_flag_handler;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = SA_RESTART;
    return sigaction((int)sig, &sa, NULL) == 0 ? 0 : dm_neg_errno();
#else
    (void)sig;
    return DM_ENOSYS_VAL;
#endif
}

bool dm_sig_check_flag(int32_t sig) {
    if (sig <= 0 || sig >= 64) return false;
    return atomic_load_explicit(&dm_sig_flags[sig], memory_order_acquire) != 0u;
}

void dm_sig_clear_flag(int32_t sig) {
    if (sig <= 0 || sig >= 64) return;
    atomic_store_explicit(&dm_sig_flags[sig], 0u, memory_order_release);
}

int32_t dm_sig_ignore(int32_t sig) {
#if DM_HAS_POSIX
    if (sig <= 0 || sig >= 64) return -EINVAL;
    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = SIG_IGN;
    sigemptyset(&sa.sa_mask);
    return sigaction((int)sig, &sa, NULL) == 0 ? 0 : dm_neg_errno();
#else
    (void)sig;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_sig_send(int64_t pid, int32_t sig) {
#if DM_HAS_POSIX
    return kill((pid_t)pid, (int)sig) == 0 ? 0 : dm_neg_errno();
#else
    (void)pid;
    (void)sig;
    return DM_ENOSYS_VAL;
#endif
}

/* ==================== Kernel CSPRNG ==================== */

int32_t dm_sys_csprng_fill(void *buf, int64_t len) {
#if DM_HAS_POSIX
    if (len <= 0) return 0;
    if (!buf) return -EINVAL;
    uint8_t *p = (uint8_t *)buf;
    size_t rem = (size_t)len;
#if defined(__linux__)
    while (rem > 0) {
        ssize_t n = getrandom(p, rem, 0);
        if (n > 0) {
            p += (size_t)n;
            rem -= (size_t)n;
        } else if (n < 0 && errno == EINTR) {
            continue;
        } else if (n < 0 && errno == ENOSYS) {
            break;
        } else {
            return dm_neg_errno();
        }
    }
    if (rem == 0) return 0;
#endif
    int oflags = O_RDONLY;
#ifdef O_CLOEXEC
    oflags |= O_CLOEXEC;
#endif
    int fd;
    do {
        fd = open("/dev/urandom", oflags);
    } while (fd < 0 && errno == EINTR);
    if (fd < 0) return dm_neg_errno();
#ifndef O_CLOEXEC
    dm_set_cloexec(fd);
#endif
    while (rem > 0) {
        ssize_t n = read(fd, p, rem);
        if (n > 0) {
            p += (size_t)n;
            rem -= (size_t)n;
        } else if (n < 0 && errno == EINTR) {
            continue;
        } else {
            int32_t err = n < 0 ? dm_neg_errno() : -EIO;
            close(fd);
            return err;
        }
    }
    close(fd);
    return 0;
#else
    (void)buf;
    (void)len;
    return DM_ENOSYS_VAL;
#endif
}

uint64_t dm_sys_csprng_u64(void) {
    uint64_t val = 0;
    if (dm_sys_csprng_fill(&val, (int64_t)sizeof(val)) == 0) {
        return val;
    }
    return 0;
}

/* ==================== Subprocess Execution (std.process & std.shell) ==================== */

#if DM_HAS_POSIX
static char **dm_proc_build_argv(const DmString *owned_prog, const DmArray *args_strings) {
    size_t nargs = (args_strings && args_strings->data) ? args_strings->len : 0;
    size_t es = (args_strings && args_strings->elem_size) ? args_strings->elem_size : sizeof(DmString);
    char **argv = (char **)calloc(nargs + 2u, sizeof(char *));
    if (!argv) return NULL;
    argv[0] = (char *)dm_string_as_cstr(owned_prog);
    for (size_t i = 0; i < nargs; i++) {
        const DmString *arg_s = (const DmString *)(const void *)(args_strings->data + i * es);
        argv[i + 1u] = (char *)dm_string_as_cstr(arg_s);
    }
    argv[nargs + 1u] = NULL;
    return argv;
}

static int32_t dm_proc_status_to_code(int status) {
    if (WIFEXITED(status)) return (int32_t)WEXITSTATUS(status);
    if (WIFSIGNALED(status)) return (int32_t)(128 + WTERMSIG(status));
    return -1;
}

static int dm_move_fd_above_stdio(int fd) {
    if (fd < 0 || fd > 2) return fd;
#ifdef F_DUPFD_CLOEXEC
    int nfd = fcntl(fd, F_DUPFD_CLOEXEC, 3);
    if (nfd >= 0) {
        close(fd);
        return nfd;
    }
#endif
    int nfd2 = fcntl(fd, F_DUPFD, 3);
    if (nfd2 >= 0) {
        dm_set_cloexec(nfd2);
        close(fd);
        return nfd2;
    }
    return fd;
}

static ssize_t dm_write_nosigpipe(int fd, const void *buf, size_t len) {
    sigset_t pipe_set, old_set, pending_set;
    sigemptyset(&pipe_set);
    sigaddset(&pipe_set, SIGPIPE);
    bool mask_ok = false;
    bool was_blocked = false;
#if DM_HAS_PTHREADS
    if (pthread_sigmask(SIG_BLOCK, &pipe_set, &old_set) == 0) {
        mask_ok = true;
        was_blocked = sigismember(&old_set, SIGPIPE) == 1;
    }
#else
    if (sigprocmask(SIG_BLOCK, &pipe_set, &old_set) == 0) {
        mask_ok = true;
        was_blocked = sigismember(&old_set, SIGPIPE) == 1;
    }
#endif
    ssize_t w = write(fd, buf, len);
    int saved_errno = errno;
    if (mask_ok) {
        if (w < 0 && saved_errno == EPIPE && !was_blocked) {
            sigemptyset(&pending_set);
            if (sigpending(&pending_set) == 0 && sigismember(&pending_set, SIGPIPE) == 1) {
#if defined(__linux__) || defined(_POSIX_REALTIME_SIGNALS)
                struct timespec zero_ts = { 0, 0 };
                while (sigtimedwait(&pipe_set, NULL, &zero_ts) < 0 && errno == EINTR) {}
#else
                int sig_out = 0;
                (void)sigwait(&pipe_set, &sig_out);
#endif
            }
        }
#if DM_HAS_PTHREADS
        (void)pthread_sigmask(SIG_SETMASK, &old_set, NULL);
#else
        (void)sigprocmask(SIG_SETMASK, &old_set, NULL);
#endif
    }
    errno = saved_errno;
    return w;
}
#endif

int32_t dm_proc_run(
    const DmStr *prog,
    const DmArray *args_strings,
    const DmStr *cwd,
    const DmArray *env_kv,
    const DmStr *stdin_data,
    int32_t timeout_ms,
    DmString *out_stdout,
    DmString *out_stderr,
    int32_t *out_exit_code
) {
    if (out_stdout) *out_stdout = dm_string_from_static("", 0);
    if (out_stderr) *out_stderr = dm_string_from_static("", 0);
    if (out_exit_code) *out_exit_code = -1;
#if DM_HAS_POSIX
    if (!prog || prog->len == 0) return -EINVAL;

    DmString owned_prog = dm_string_from_bytes(prog->ptr, prog->len);
    char **argv = dm_proc_build_argv(&owned_prog, args_strings);
    if (!argv) {
        dm_string_drop(&owned_prog);
        return -ENOMEM;
    }

    bool has_cwd = cwd && cwd->len > 0;
    DmString owned_cwd = has_cwd ? dm_string_from_bytes(cwd->ptr, cwd->len) : dm_string_from_static("", 0);
    const char *cwd_cstr = has_cwd ? dm_string_as_cstr(&owned_cwd) : NULL;

    size_t nenv = (env_kv && env_kv->data) ? env_kv->len : 0;
    size_t env_es = (env_kv && env_kv->elem_size) ? env_kv->elem_size : sizeof(DmString);
    char **env_keys = NULL;
    char **env_vals = NULL;
    size_t env_count = 0;
    if (nenv > 0) {
        env_keys = (char **)calloc(nenv, sizeof(char *));
        env_vals = (char **)calloc(nenv, sizeof(char *));
        if (!env_keys || !env_vals) {
            free(env_keys);
            free(env_vals);
            free(argv);
            dm_string_drop(&owned_cwd);
            dm_string_drop(&owned_prog);
            return -ENOMEM;
        }
        for (size_t i = 0; i < nenv; i++) {
            const DmString *kv_s = (const DmString *)(const void *)(env_kv->data + i * env_es);
            DmStr kv = dm_string_as_str(kv_s);
            const char *eq = kv.len > 0 ? (const char *)memchr(kv.ptr, '=', kv.len) : NULL;
            if (!eq || eq == kv.ptr) continue;
            size_t klen = (size_t)(eq - kv.ptr);
            size_t vlen = kv.len - klen - 1u;
            char *kbuf = (char *)malloc(klen + 1u);
            char *vbuf = (char *)malloc(vlen + 1u);
            if (!kbuf || !vbuf) {
                free(kbuf);
                free(vbuf);
                for (size_t j = 0; j < env_count; j++) {
                    free(env_keys[j]);
                    free(env_vals[j]);
                }
                free(env_keys);
                free(env_vals);
                free(argv);
                dm_string_drop(&owned_cwd);
                dm_string_drop(&owned_prog);
                return -ENOMEM;
            }
            memcpy(kbuf, kv.ptr, klen);
            kbuf[klen] = '\0';
            if (vlen > 0) memcpy(vbuf, eq + 1, vlen);
            vbuf[vlen] = '\0';
            env_keys[env_count] = kbuf;
            env_vals[env_count] = vbuf;
            env_count++;
        }
    }

    int in_p[2] = { -1, -1 };
    int out_p[2] = { -1, -1 };
    int err_p[2] = { -1, -1 };
    int exec_p[2] = { -1, -1 };
    int32_t ret = 0;

    if (pipe(in_p) != 0 || pipe(out_p) != 0 || pipe(err_p) != 0 || pipe(exec_p) != 0) {
        ret = dm_neg_errno();
        if (in_p[0] >= 0) { close(in_p[0]); close(in_p[1]); }
        if (out_p[0] >= 0) { close(out_p[0]); close(out_p[1]); }
        if (err_p[0] >= 0) { close(err_p[0]); close(err_p[1]); }
        if (exec_p[0] >= 0) { close(exec_p[0]); close(exec_p[1]); }
        goto cleanup_mem;
    }
    dm_set_cloexec(in_p[0]); dm_set_cloexec(in_p[1]);
    dm_set_cloexec(out_p[0]); dm_set_cloexec(out_p[1]);
    dm_set_cloexec(err_p[0]); dm_set_cloexec(err_p[1]);
    dm_set_cloexec(exec_p[0]); dm_set_cloexec(exec_p[1]);

    pid_t pid = fork();
    if (pid < 0) {
        ret = dm_neg_errno();
        close(in_p[0]); close(in_p[1]);
        close(out_p[0]); close(out_p[1]);
        close(err_p[0]); close(err_p[1]);
        close(exec_p[0]); close(exec_p[1]);
        goto cleanup_mem;
    }

    if (pid == 0) {
        close(in_p[1]);
        close(out_p[0]);
        close(err_p[0]);
        close(exec_p[0]);

        exec_p[1] = dm_move_fd_above_stdio(exec_p[1]);
        in_p[0] = dm_move_fd_above_stdio(in_p[0]);
        out_p[1] = dm_move_fd_above_stdio(out_p[1]);
        err_p[1] = dm_move_fd_above_stdio(err_p[1]);

        if (dup2(in_p[0], STDIN_FILENO) < 0 ||
            dup2(out_p[1], STDOUT_FILENO) < 0 ||
            dup2(err_p[1], STDERR_FILENO) < 0) {
            int err = errno;
            ssize_t ignored = write(exec_p[1], &err, sizeof(err));
            (void)ignored;
            _exit(127);
        }
        if (in_p[0] > 2) close(in_p[0]);
        if (out_p[1] > 2) close(out_p[1]);
        if (err_p[1] > 2) close(err_p[1]);

        if (cwd_cstr && chdir(cwd_cstr) != 0) {
            int err = errno;
            ssize_t ignored = write(exec_p[1], &err, sizeof(err));
            (void)ignored;
            _exit(127);
        }
        for (size_t i = 0; i < env_count; i++) {
            (void)setenv(env_keys[i], env_vals[i], 1);
        }

        execvp(argv[0], argv);
        int err = errno;
        ssize_t ignored = write(exec_p[1], &err, sizeof(err));
        (void)ignored;
        _exit(127);
    }

    /* Parent */
    close(in_p[0]);
    close(out_p[1]);
    close(err_p[1]);
    close(exec_p[1]);

    int child_err = 0;
    ssize_t er;
    do {
        er = read(exec_p[0], &child_err, sizeof(child_err));
    } while (er < 0 && errno == EINTR);
    close(exec_p[0]);

    if (er == (ssize_t)sizeof(child_err) && child_err != 0) {
        close(in_p[1]);
        close(out_p[0]);
        close(err_p[0]);
        int st = 0;
        while (waitpid(pid, &st, 0) < 0 && errno == EINTR) {}
        ret = -(int32_t)child_err;
        goto cleanup_mem;
    }

    int in_fd = in_p[1];
    int out_fd = out_p[0];
    int err_fd = err_p[0];
    if (!stdin_data || stdin_data->len == 0) {
        close(in_fd);
        in_fd = -1;
    } else {
        (void)dm_sys_fcntl_nonblock((int32_t)in_fd, 1);
    }
    (void)dm_sys_fcntl_nonblock((int32_t)out_fd, 1);
    (void)dm_sys_fcntl_nonblock((int32_t)err_fd, 1);

    DmStringBuf out_buf = dm_strbuf_new();
    DmStringBuf err_buf = dm_strbuf_new();
    size_t stdin_off = 0;
    int64_t deadline_ns = timeout_ms > 0
        ? (dm_rt_time_monotonic_ns() + (int64_t)timeout_ms * 1000000LL)
        : 0;
    bool timed_out = false;
    char tmp[4096];

    while (in_fd >= 0 || out_fd >= 0 || err_fd >= 0) {
        struct pollfd pfds[3];
        int kinds[3];
        nfds_t nfds = 0;
        if (in_fd >= 0) {
            pfds[nfds].fd = in_fd;
            pfds[nfds].events = POLLOUT;
            pfds[nfds].revents = 0;
            kinds[nfds] = 0;
            nfds++;
        }
        if (out_fd >= 0) {
            pfds[nfds].fd = out_fd;
            pfds[nfds].events = POLLIN;
            pfds[nfds].revents = 0;
            kinds[nfds] = 1;
            nfds++;
        }
        if (err_fd >= 0) {
            pfds[nfds].fd = err_fd;
            pfds[nfds].events = POLLIN;
            pfds[nfds].revents = 0;
            kinds[nfds] = 2;
            nfds++;
        }

        int poll_to = -1;
        if (timeout_ms > 0) {
            int64_t rem_ns = deadline_ns - dm_rt_time_monotonic_ns();
            if (rem_ns <= 0) {
                timed_out = true;
                break;
            }
            int64_t rem_ms = (rem_ns + 999999LL) / 1000000LL;
            poll_to = rem_ms > (int64_t)INT_MAX ? INT_MAX : (int)rem_ms;
        }

        int prc = poll(pfds, nfds, poll_to);
        if (prc < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (prc == 0) {
            if (timeout_ms > 0) {
                timed_out = true;
                break;
            }
            continue;
        }

        for (nfds_t i = 0; i < nfds; i++) {
            short rev = pfds[i].revents;
            if (rev == 0) continue;
            if (kinds[i] == 0) {
                if (rev & (POLLERR | POLLHUP | POLLNVAL)) {
                    close(in_fd);
                    in_fd = -1;
                } else if (rev & POLLOUT) {
                    ssize_t w = dm_write_nosigpipe(in_fd, stdin_data->ptr + stdin_off, stdin_data->len - stdin_off);
                    if (w > 0) {
                        stdin_off += (size_t)w;
                        if (stdin_off >= stdin_data->len) {
                            close(in_fd);
                            in_fd = -1;
                        }
                    } else if (w < 0 && errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR) {
                        close(in_fd);
                        in_fd = -1;
                    }
                }
            } else if (kinds[i] == 1) {
                for (;;) {
                    ssize_t r = read(out_fd, tmp, sizeof(tmp));
                    if (r > 0) {
                        DmStr chunk = { tmp, (size_t)r };
                        dm_strbuf_push_str(&out_buf, chunk);
                    } else if (r == 0) {
                        close(out_fd);
                        out_fd = -1;
                        break;
                    } else if (errno == EINTR) {
                        continue;
                    } else if (errno == EAGAIN || errno == EWOULDBLOCK) {
                        break;
                    } else {
                        close(out_fd);
                        out_fd = -1;
                        break;
                    }
                }
            } else if (kinds[i] == 2) {
                for (;;) {
                    ssize_t r = read(err_fd, tmp, sizeof(tmp));
                    if (r > 0) {
                        DmStr chunk = { tmp, (size_t)r };
                        dm_strbuf_push_str(&err_buf, chunk);
                    } else if (r == 0) {
                        close(err_fd);
                        err_fd = -1;
                        break;
                    } else if (errno == EINTR) {
                        continue;
                    } else if (errno == EAGAIN || errno == EWOULDBLOCK) {
                        break;
                    } else {
                        close(err_fd);
                        err_fd = -1;
                        break;
                    }
                }
            }
        }
    }

    if (in_fd >= 0) close(in_fd);
    if (out_fd >= 0) close(out_fd);
    if (err_fd >= 0) close(err_fd);

    int status = 0;
    if (timed_out) {
        (void)kill(pid, SIGKILL);
        while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
        if (out_exit_code) *out_exit_code = dm_proc_status_to_code(status);
        ret = -ETIMEDOUT;
    } else if (timeout_ms > 0) {
        for (;;) {
            pid_t wr = waitpid(pid, &status, WNOHANG);
            if (wr == pid) {
                if (out_exit_code) *out_exit_code = dm_proc_status_to_code(status);
                ret = 0;
                break;
            }
            if (wr < 0) {
                if (errno == EINTR) continue;
                ret = dm_neg_errno();
                break;
            }
            int64_t rem_ns = deadline_ns - dm_rt_time_monotonic_ns();
            if (rem_ns <= 0) {
                (void)kill(pid, SIGKILL);
                while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
                if (out_exit_code) *out_exit_code = dm_proc_status_to_code(status);
                ret = -ETIMEDOUT;
                break;
            }
            dm_rt_sleep_ns(rem_ns < 2000000LL ? rem_ns : 2000000LL);
        }
    } else {
        pid_t wr;
        do {
            wr = waitpid(pid, &status, 0);
        } while (wr < 0 && errno == EINTR);
        if (wr < 0) {
            ret = dm_neg_errno();
        } else {
            if (out_exit_code) *out_exit_code = dm_proc_status_to_code(status);
            ret = 0;
        }
    }

    if (out_stdout) *out_stdout = dm_strbuf_freeze(&out_buf);
    else dm_strbuf_drop(&out_buf);
    if (out_stderr) *out_stderr = dm_strbuf_freeze(&err_buf);
    else dm_strbuf_drop(&err_buf);

cleanup_mem:
    for (size_t i = 0; i < env_count; i++) {
        free(env_keys[i]);
        free(env_vals[i]);
    }
    free(env_keys);
    free(env_vals);
    free(argv);
    dm_string_drop(&owned_cwd);
    dm_string_drop(&owned_prog);
    return ret;
#else
    (void)prog;
    (void)args_strings;
    (void)cwd;
    (void)env_kv;
    (void)stdin_data;
    (void)timeout_ms;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_proc_spawn(
    const DmStr *prog,
    const DmArray *args_strings,
    const DmStr *cwd,
    int32_t pipe_stdin,
    int32_t pipe_stdout,
    int32_t pipe_stderr,
    int64_t *out_pid,
    int32_t *out_stdin_fd,
    int32_t *out_stdout_fd,
    int32_t *out_stderr_fd
) {
    if (out_pid) *out_pid = -1;
    if (out_stdin_fd) *out_stdin_fd = -1;
    if (out_stdout_fd) *out_stdout_fd = -1;
    if (out_stderr_fd) *out_stderr_fd = -1;
#if DM_HAS_POSIX
    if (!prog || prog->len == 0) return -EINVAL;
    DmString owned_prog = dm_string_from_bytes(prog->ptr, prog->len);
    char **argv = dm_proc_build_argv(&owned_prog, args_strings);
    if (!argv) {
        dm_string_drop(&owned_prog);
        return -ENOMEM;
    }
    bool has_cwd = cwd && cwd->len > 0;
    DmString owned_cwd = has_cwd ? dm_string_from_bytes(cwd->ptr, cwd->len) : dm_string_from_static("", 0);
    const char *cwd_cstr = has_cwd ? dm_string_as_cstr(&owned_cwd) : NULL;

    int in_p[2] = { -1, -1 };
    int out_p[2] = { -1, -1 };
    int err_p[2] = { -1, -1 };
    int exec_p[2] = { -1, -1 };
    int32_t ret = 0;

    if ((pipe_stdin && pipe(in_p) != 0) ||
        (pipe_stdout && pipe(out_p) != 0) ||
        (pipe_stderr && pipe(err_p) != 0) ||
        pipe(exec_p) != 0) {
        ret = dm_neg_errno();
        if (in_p[0] >= 0) { close(in_p[0]); close(in_p[1]); }
        if (out_p[0] >= 0) { close(out_p[0]); close(out_p[1]); }
        if (err_p[0] >= 0) { close(err_p[0]); close(err_p[1]); }
        if (exec_p[0] >= 0) { close(exec_p[0]); close(exec_p[1]); }
        goto spawn_cleanup;
    }
    if (pipe_stdin) { dm_set_cloexec(in_p[0]); dm_set_cloexec(in_p[1]); }
    if (pipe_stdout) { dm_set_cloexec(out_p[0]); dm_set_cloexec(out_p[1]); }
    if (pipe_stderr) { dm_set_cloexec(err_p[0]); dm_set_cloexec(err_p[1]); }
    dm_set_cloexec(exec_p[0]); dm_set_cloexec(exec_p[1]);

    pid_t pid = fork();
    if (pid < 0) {
        ret = dm_neg_errno();
        if (pipe_stdin) { close(in_p[0]); close(in_p[1]); }
        if (pipe_stdout) { close(out_p[0]); close(out_p[1]); }
        if (pipe_stderr) { close(err_p[0]); close(err_p[1]); }
        close(exec_p[0]); close(exec_p[1]);
        goto spawn_cleanup;
    }

    if (pid == 0) {
        close(exec_p[0]);
        exec_p[1] = dm_move_fd_above_stdio(exec_p[1]);
        if (pipe_stdin) {
            close(in_p[1]);
            in_p[0] = dm_move_fd_above_stdio(in_p[0]);
        }
        if (pipe_stdout) {
            close(out_p[0]);
            out_p[1] = dm_move_fd_above_stdio(out_p[1]);
        }
        if (pipe_stderr) {
            close(err_p[0]);
            err_p[1] = dm_move_fd_above_stdio(err_p[1]);
        }
        if (pipe_stdin) {
            if (dup2(in_p[0], STDIN_FILENO) < 0) {
                int err = errno;
                ssize_t ignored = write(exec_p[1], &err, sizeof(err));
                (void)ignored;
                _exit(127);
            }
            if (in_p[0] > 2) close(in_p[0]);
        }
        if (pipe_stdout) {
            if (dup2(out_p[1], STDOUT_FILENO) < 0) {
                int err = errno;
                ssize_t ignored = write(exec_p[1], &err, sizeof(err));
                (void)ignored;
                _exit(127);
            }
            if (out_p[1] > 2) close(out_p[1]);
        }
        if (pipe_stderr) {
            if (dup2(err_p[1], STDERR_FILENO) < 0) {
                int err = errno;
                ssize_t ignored = write(exec_p[1], &err, sizeof(err));
                (void)ignored;
                _exit(127);
            }
            if (err_p[1] > 2) close(err_p[1]);
        }
        if (cwd_cstr && chdir(cwd_cstr) != 0) {
            int err = errno;
            ssize_t ignored = write(exec_p[1], &err, sizeof(err));
            (void)ignored;
            _exit(127);
        }
        execvp(argv[0], argv);
        int err = errno;
        ssize_t ignored = write(exec_p[1], &err, sizeof(err));
        (void)ignored;
        _exit(127);
    }

    if (pipe_stdin) close(in_p[0]);
    if (pipe_stdout) close(out_p[1]);
    if (pipe_stderr) close(err_p[1]);
    close(exec_p[1]);

    int child_err = 0;
    ssize_t er;
    do {
        er = read(exec_p[0], &child_err, sizeof(child_err));
    } while (er < 0 && errno == EINTR);
    close(exec_p[0]);

    if (er == (ssize_t)sizeof(child_err) && child_err != 0) {
        if (pipe_stdin) close(in_p[1]);
        if (pipe_stdout) close(out_p[0]);
        if (pipe_stderr) close(err_p[0]);
        int st = 0;
        while (waitpid(pid, &st, 0) < 0 && errno == EINTR) {}
        ret = -(int32_t)child_err;
        goto spawn_cleanup;
    }

    if (out_pid) *out_pid = (int64_t)pid;
    if (pipe_stdin) {
        if (out_stdin_fd) *out_stdin_fd = (int32_t)in_p[1];
        else close(in_p[1]);
    }
    if (pipe_stdout) {
        if (out_stdout_fd) *out_stdout_fd = (int32_t)out_p[0];
        else close(out_p[0]);
    }
    if (pipe_stderr) {
        if (out_stderr_fd) *out_stderr_fd = (int32_t)err_p[0];
        else close(err_p[0]);
    }
    ret = 0;

spawn_cleanup:
    free(argv);
    dm_string_drop(&owned_cwd);
    dm_string_drop(&owned_prog);
    return ret;
#else
    (void)prog;
    (void)args_strings;
    (void)cwd;
    (void)pipe_stdin;
    (void)pipe_stdout;
    (void)pipe_stderr;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_proc_wait(int64_t pid, int32_t nonblock, int32_t *out_exit_code) {
#if DM_HAS_POSIX
    int status = 0;
    int opts = nonblock ? WNOHANG : 0;
    pid_t r;
    do {
        r = waitpid((pid_t)pid, &status, opts);
    } while (r < 0 && errno == EINTR);
    if (r < 0) return dm_neg_errno();
    if (r == 0) return 0;
    if (out_exit_code) *out_exit_code = dm_proc_status_to_code(status);
    return 1;
#else
    (void)pid;
    (void)nonblock;
    (void)out_exit_code;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_proc_kill(int64_t pid, int32_t sig) {
#if DM_HAS_POSIX
    return kill((pid_t)pid, (int)sig) == 0 ? 0 : dm_neg_errno();
#else
    (void)pid;
    (void)sig;
    return DM_ENOSYS_VAL;
#endif
}

/* ==================== Real Networking & DNS (std.net & std.dns) ==================== */

#if DM_HAS_POSIX
static void dm_net_format_sockaddr(const struct sockaddr_storage *ss, DmString *out_ip, int32_t *out_port) {
    char ipbuf[INET6_ADDRSTRLEN];
    ipbuf[0] = '\0';
    int32_t port = 0;
    if (ss->ss_family == AF_INET) {
        const struct sockaddr_in *sin = (const struct sockaddr_in *)(const void *)ss;
        (void)inet_ntop(AF_INET, &sin->sin_addr, ipbuf, sizeof(ipbuf));
        port = (int32_t)ntohs(sin->sin_port);
    } else if (ss->ss_family == AF_INET6) {
        const struct sockaddr_in6 *sin6 = (const struct sockaddr_in6 *)(const void *)ss;
        (void)inet_ntop(AF_INET6, &sin6->sin6_addr, ipbuf, sizeof(ipbuf));
        port = (int32_t)ntohs(sin6->sin6_port);
    }
    if (out_ip) *out_ip = dm_string_from_bytes(ipbuf, strlen(ipbuf));
    if (out_port) *out_port = port;
}
#endif

int32_t dm_net_tcp_listen(const DmStr *host, int32_t port, int32_t backlog) {
#if DM_HAS_POSIX
    if (port < 0 || port > 65535) return -EINVAL;
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%d", (int)port);

    bool has_host = host && host->len > 0;
    DmString owned_host = has_host ? dm_string_from_bytes(host->ptr, host->len) : dm_string_from_static("", 0);
    const char *node = has_host ? dm_string_as_cstr(&owned_host) : NULL;

    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    hints.ai_flags = has_host ? 0 : AI_PASSIVE;

    struct addrinfo *res = NULL;
    int gai = getaddrinfo(node, port_str, &hints, &res);
    dm_string_drop(&owned_host);
    if (gai != 0) {
        if (gai == EAI_SYSTEM) return dm_neg_errno();
        return -EINVAL;
    }

    int saved_err = EADDRNOTAVAIL;
    int listen_fd = -1;
    int bl = backlog > 0 ? (int)backlog : 128;
    for (struct addrinfo *rp = res; rp != NULL; rp = rp->ai_next) {
        int fd = socket(rp->ai_family, rp->ai_socktype, rp->ai_protocol);
        if (fd < 0) {
            saved_err = errno;
            continue;
        }
        dm_set_cloexec(fd);
        int yes = 1;
        (void)setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof(yes));
        if (bind(fd, rp->ai_addr, rp->ai_addrlen) == 0 && listen(fd, bl) == 0) {
            listen_fd = fd;
            break;
        }
        saved_err = errno;
        close(fd);
    }
    freeaddrinfo(res);
    if (listen_fd < 0) {
        return saved_err > 0 ? -(int32_t)saved_err : -1;
    }
    return (int32_t)listen_fd;
#else
    (void)host;
    (void)port;
    (void)backlog;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_tcp_accept(int32_t listen_fd, DmString *out_peer_ip, int32_t *out_peer_port) {
    if (out_peer_ip) *out_peer_ip = dm_string_from_static("", 0);
    if (out_peer_port) *out_peer_port = 0;
#if DM_HAS_POSIX
    struct sockaddr_storage ss;
    socklen_t slen = sizeof(ss);
    int cfd;
    do {
        cfd = accept((int)listen_fd, (struct sockaddr *)&ss, &slen);
    } while (cfd < 0 && errno == EINTR);
    if (cfd < 0) return dm_neg_errno();
    dm_set_cloexec(cfd);
    dm_net_format_sockaddr(&ss, out_peer_ip, out_peer_port);
    return (int32_t)cfd;
#else
    (void)listen_fd;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_tcp_connect(const DmStr *host, int32_t port, int32_t timeout_ms) {
#if DM_HAS_POSIX
    if (!host || host->len == 0 || port <= 0 || port > 65535) return -EINVAL;
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%d", (int)port);

    DmString owned_host = dm_string_from_bytes(host->ptr, host->len);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;

    struct addrinfo *res = NULL;
    int gai = getaddrinfo(dm_string_as_cstr(&owned_host), port_str, &hints, &res);
    dm_string_drop(&owned_host);
    if (gai != 0) {
        if (gai == EAI_SYSTEM) return dm_neg_errno();
        return -EHOSTUNREACH;
    }

    int64_t deadline_ns = timeout_ms > 0
        ? (dm_rt_time_monotonic_ns() + (int64_t)timeout_ms * 1000000LL)
        : 0;
    int saved_err = ECONNREFUSED;
    int conn_fd = -1;

    for (struct addrinfo *rp = res; rp != NULL; rp = rp->ai_next) {
        int fd = socket(rp->ai_family, rp->ai_socktype, rp->ai_protocol);
        if (fd < 0) {
            saved_err = errno;
            continue;
        }
        dm_set_cloexec(fd);

        if (timeout_ms > 0) {
            (void)dm_sys_fcntl_nonblock((int32_t)fd, 1);
            int rc = connect(fd, rp->ai_addr, rp->ai_addrlen);
            if (rc == 0) {
                (void)dm_sys_fcntl_nonblock((int32_t)fd, 0);
                conn_fd = fd;
                break;
            }
            if (errno == EINPROGRESS) {
                bool connected = false;
                for (;;) {
                    int64_t rem_ns = deadline_ns - dm_rt_time_monotonic_ns();
                    if (rem_ns <= 0) {
                        saved_err = ETIMEDOUT;
                        break;
                    }
                    int64_t rem_ms = (rem_ns + 999999LL) / 1000000LL;
                    int pto = rem_ms > (int64_t)INT_MAX ? INT_MAX : (int)rem_ms;
                    struct pollfd pfd;
                    pfd.fd = fd;
                    pfd.events = POLLOUT;
                    pfd.revents = 0;
                    int prc = poll(&pfd, 1, pto);
                    if (prc < 0 && errno == EINTR) continue;
                    if (prc == 0) {
                        saved_err = ETIMEDOUT;
                        break;
                    }
                    if (prc < 0) {
                        saved_err = errno;
                        break;
                    }
                    int so_err = 0;
                    socklen_t optlen = sizeof(so_err);
                    if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &so_err, &optlen) == 0 && so_err == 0) {
                        connected = true;
                    } else {
                        saved_err = so_err ? so_err : errno;
                    }
                    break;
                }
                if (connected) {
                    (void)dm_sys_fcntl_nonblock((int32_t)fd, 0);
                    conn_fd = fd;
                    break;
                }
            } else {
                saved_err = errno;
            }
            close(fd);
        } else {
            int rc = connect(fd, rp->ai_addr, rp->ai_addrlen);
            if (rc == 0) {
                conn_fd = fd;
                break;
            }
            if (errno == EINTR) {
                struct pollfd pfd;
                pfd.fd = fd;
                pfd.events = POLLOUT;
                pfd.revents = 0;
                int prc;
                do {
                    prc = poll(&pfd, 1, -1);
                } while (prc < 0 && errno == EINTR);
                int so_err = 0;
                socklen_t optlen = sizeof(so_err);
                if (prc > 0 && getsockopt(fd, SOL_SOCKET, SO_ERROR, &so_err, &optlen) == 0 && so_err == 0) {
                    conn_fd = fd;
                    break;
                }
                saved_err = so_err ? so_err : errno;
            } else {
                saved_err = errno;
            }
            close(fd);
        }
    }
    freeaddrinfo(res);
    if (conn_fd < 0) {
        return saved_err > 0 ? -(int32_t)saved_err : -1;
    }
    return (int32_t)conn_fd;
#else
    (void)host;
    (void)port;
    (void)timeout_ms;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_tcp_local_port(int32_t fd) {
#if DM_HAS_POSIX
    struct sockaddr_storage ss;
    socklen_t slen = sizeof(ss);
    if (getsockname((int)fd, (struct sockaddr *)&ss, &slen) != 0) {
        return dm_neg_errno();
    }
    if (ss.ss_family == AF_INET) {
        const struct sockaddr_in *sin = (const struct sockaddr_in *)(const void *)&ss;
        return (int32_t)ntohs(sin->sin_port);
    }
    if (ss.ss_family == AF_INET6) {
        const struct sockaddr_in6 *sin6 = (const struct sockaddr_in6 *)(const void *)&ss;
        return (int32_t)ntohs(sin6->sin6_port);
    }
    return -EAFNOSUPPORT;
#else
    (void)fd;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_set_nodelay(int32_t fd, int32_t on) {
#if DM_HAS_POSIX
    int val = on ? 1 : 0;
    return setsockopt((int)fd, IPPROTO_TCP, TCP_NODELAY, &val, sizeof(val)) == 0
        ? 0 : dm_neg_errno();
#else
    (void)fd;
    (void)on;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_set_timeouts(int32_t fd, int32_t read_ms, int32_t write_ms) {
#if DM_HAS_POSIX
    if (read_ms >= 0) {
        struct timeval tv;
        tv.tv_sec = (time_t)(read_ms / 1000);
        tv.tv_usec = (suseconds_t)((read_ms % 1000) * 1000);
        if (setsockopt((int)fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv)) != 0) {
            return dm_neg_errno();
        }
    }
    if (write_ms >= 0) {
        struct timeval tv;
        tv.tv_sec = (time_t)(write_ms / 1000);
        tv.tv_usec = (suseconds_t)((write_ms % 1000) * 1000);
        if (setsockopt((int)fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv)) != 0) {
            return dm_neg_errno();
        }
    }
    return 0;
#else
    (void)fd;
    (void)read_ms;
    (void)write_ms;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_shutdown(int32_t fd, int32_t how) {
#if DM_HAS_POSIX
    int h;
    if (how == 0) h = SHUT_RD;
    else if (how == 1) h = SHUT_WR;
    else if (how == 2) h = SHUT_RDWR;
    else return -EINVAL;
    return shutdown((int)fd, h) == 0 ? 0 : dm_neg_errno();
#else
    (void)fd;
    (void)how;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_udp_bind(const DmStr *host, int32_t port) {
#if DM_HAS_POSIX
    if (port < 0 || port > 65535) return -EINVAL;
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%d", (int)port);

    bool has_host = host && host->len > 0;
    DmString owned_host = has_host ? dm_string_from_bytes(host->ptr, host->len) : dm_string_from_static("", 0);
    const char *node = has_host ? dm_string_as_cstr(&owned_host) : NULL;

    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_DGRAM;
    hints.ai_flags = has_host ? 0 : AI_PASSIVE;

    struct addrinfo *res = NULL;
    int gai = getaddrinfo(node, port_str, &hints, &res);
    dm_string_drop(&owned_host);
    if (gai != 0) {
        if (gai == EAI_SYSTEM) return dm_neg_errno();
        return -EINVAL;
    }

    int saved_err = EADDRNOTAVAIL;
    int ufd = -1;
    for (struct addrinfo *rp = res; rp != NULL; rp = rp->ai_next) {
        int fd = socket(rp->ai_family, rp->ai_socktype, rp->ai_protocol);
        if (fd < 0) {
            saved_err = errno;
            continue;
        }
        dm_set_cloexec(fd);
        int yes = 1;
        (void)setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof(yes));
        if (bind(fd, rp->ai_addr, rp->ai_addrlen) == 0) {
            ufd = fd;
            break;
        }
        saved_err = errno;
        close(fd);
    }
    freeaddrinfo(res);
    if (ufd < 0) {
        return saved_err > 0 ? -(int32_t)saved_err : -1;
    }
    return (int32_t)ufd;
#else
    (void)host;
    (void)port;
    return DM_ENOSYS_VAL;
#endif
}

int64_t dm_net_udp_send_to(int32_t fd, const void *buf, int64_t len, const DmStr *host, int32_t port) {
#if DM_HAS_POSIX
    if (len < 0 || (len > 0 && !buf) || !host || host->len == 0 || port <= 0 || port > 65535) {
        return -EINVAL;
    }
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%d", (int)port);

    DmString owned_host = dm_string_from_bytes(host->ptr, host->len);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_DGRAM;

    struct addrinfo *res = NULL;
    int gai = getaddrinfo(dm_string_as_cstr(&owned_host), port_str, &hints, &res);
    dm_string_drop(&owned_host);
    if (gai != 0) {
        if (gai == EAI_SYSTEM) return (int64_t)dm_neg_errno();
        return -EHOSTUNREACH;
    }

    int saved_err = EHOSTUNREACH;
    ssize_t sent = -1;
    const void *payload = buf ? buf : (const void *)"";
    for (struct addrinfo *rp = res; rp != NULL; rp = rp->ai_next) {
        do {
            sent = sendto((int)fd, payload, (size_t)len, 0, rp->ai_addr, rp->ai_addrlen);
        } while (sent < 0 && errno == EINTR);
        if (sent >= 0) break;
        saved_err = errno;
    }
    freeaddrinfo(res);
    if (sent < 0) {
        return saved_err > 0 ? -(int64_t)saved_err : -1;
    }
    return (int64_t)sent;
#else
    (void)fd;
    (void)buf;
    (void)len;
    (void)host;
    (void)port;
    return (int64_t)DM_ENOSYS_VAL;
#endif
}

int64_t dm_net_udp_recv_from(int32_t fd, void *buf, int64_t cap, DmString *out_ip, int32_t *out_port) {
    if (out_ip) *out_ip = dm_string_from_static("", 0);
    if (out_port) *out_port = 0;
#if DM_HAS_POSIX
    if (cap < 0 || (cap > 0 && !buf)) return -EINVAL;
    struct sockaddr_storage ss;
    socklen_t slen = sizeof(ss);
    ssize_t n;
    do {
        n = recvfrom((int)fd, buf, (size_t)cap, 0, (struct sockaddr *)&ss, &slen);
    } while (n < 0 && errno == EINTR);
    if (n < 0) return (int64_t)dm_neg_errno();
    dm_net_format_sockaddr(&ss, out_ip, out_port);
    return (int64_t)n;
#else
    (void)fd;
    (void)buf;
    (void)cap;
    return (int64_t)DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_unix_listen(const DmStr *path, int32_t backlog) {
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    if (path->len >= sizeof(addr.sun_path)) return -ENAMETOOLONG;
    memcpy(addr.sun_path, path->ptr, path->len);
    addr.sun_path[path->len] = '\0';

    struct stat st;
    if (lstat(addr.sun_path, &st) == 0 && S_ISSOCK(st.st_mode)) {
        (void)unlink(addr.sun_path);
    }

    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return dm_neg_errno();
    dm_set_cloexec(fd);
    int bl = backlog > 0 ? (int)backlog : 128;
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0 || listen(fd, bl) != 0) {
        int32_t err = dm_neg_errno();
        close(fd);
        return err;
    }
    return (int32_t)fd;
#else
    (void)path;
    (void)backlog;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_unix_connect(const DmStr *path) {
#if DM_HAS_POSIX
    if (!path || path->len == 0) return -EINVAL;
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    if (path->len >= sizeof(addr.sun_path)) return -ENAMETOOLONG;
    memcpy(addr.sun_path, path->ptr, path->len);
    addr.sun_path[path->len] = '\0';

    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) return dm_neg_errno();
    dm_set_cloexec(fd);
    int rc;
    do {
        rc = connect(fd, (struct sockaddr *)&addr, sizeof(addr));
    } while (rc < 0 && errno == EINTR);
    if (rc != 0) {
        int32_t err = dm_neg_errno();
        close(fd);
        return err;
    }
    return (int32_t)fd;
#else
    (void)path;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_unix_accept(int32_t listen_fd) {
#if DM_HAS_POSIX
    int cfd;
    do {
        cfd = accept((int)listen_fd, NULL, NULL);
    } while (cfd < 0 && errno == EINTR);
    if (cfd < 0) return dm_neg_errno();
    dm_set_cloexec(cfd);
    return (int32_t)cfd;
#else
    (void)listen_fd;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_net_dns_lookup(DmArray *out_ips, const DmStr *host) {
#if DM_HAS_POSIX
    if (!out_ips || !host || host->len == 0) return -EINVAL;
    if (out_ips->elem_size == 0) out_ips->elem_size = sizeof(DmString);

    DmString owned_host = dm_string_from_bytes(host->ptr, host->len);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;

    struct addrinfo *res = NULL;
    int gai = getaddrinfo(dm_string_as_cstr(&owned_host), NULL, &hints, &res);
    dm_string_drop(&owned_host);
    if (gai != 0) {
        return gai < 0 ? (int32_t)gai : -(int32_t)gai;
    }

    char ipbuf[INET6_ADDRSTRLEN];
    for (struct addrinfo *rp = res; rp != NULL; rp = rp->ai_next) {
        ipbuf[0] = '\0';
        if (rp->ai_family == AF_INET) {
            const struct sockaddr_in *sin = (const struct sockaddr_in *)(const void *)rp->ai_addr;
            if (!inet_ntop(AF_INET, &sin->sin_addr, ipbuf, sizeof(ipbuf))) continue;
        } else if (rp->ai_family == AF_INET6) {
            const struct sockaddr_in6 *sin6 = (const struct sockaddr_in6 *)(const void *)rp->ai_addr;
            if (!inet_ntop(AF_INET6, &sin6->sin6_addr, ipbuf, sizeof(ipbuf))) continue;
        } else {
            continue;
        }
        size_t iplen = strlen(ipbuf);
        DmStr cand = { ipbuf, iplen };
        bool dup = false;
        for (size_t i = 0; i < out_ips->len; i++) {
            const DmString *existing = (const DmString *)(const void *)(out_ips->data + i * out_ips->elem_size);
            if (dm_str_eq(dm_string_as_str(existing), cand)) {
                dup = true;
                break;
            }
        }
        if (!dup) {
            DmString s = dm_string_from_bytes(ipbuf, iplen);
            dm_array_push(out_ips, &s);
        }
    }
    freeaddrinfo(res);
    return 0;
#else
    (void)out_ips;
    (void)host;
    return DM_ENOSYS_VAL;
#endif
}


/* ============================================================================
 * Atomics, Sync Primitives (Mutex/RwLock/Cond), MPMC Channels & Thread Helpers
 * ========================================================================== */

/* ==================== Atomics (_Atomic int64_t Heap Box) ==================== */

typedef struct {
    _Atomic int64_t val;
} DmAtomicI64;

static inline memory_order dm_order_load(int32_t order) {
    switch (order) {
        case 0: return memory_order_relaxed;
        case 1: return memory_order_acquire;
        case 2: return memory_order_acquire;
        case 3: return memory_order_acquire;
        default: return memory_order_seq_cst;
    }
}

static inline memory_order dm_order_store(int32_t order) {
    switch (order) {
        case 0: return memory_order_relaxed;
        case 1: return memory_order_release;
        case 2: return memory_order_release;
        case 3: return memory_order_release;
        default: return memory_order_seq_cst;
    }
}

static inline memory_order dm_order_rmw(int32_t order) {
    switch (order) {
        case 0: return memory_order_relaxed;
        case 1: return memory_order_acquire;
        case 2: return memory_order_release;
        case 3: return memory_order_acq_rel;
        default: return memory_order_seq_cst;
    }
}

static inline memory_order dm_order_cas_fail(memory_order succ) {
    if (succ == memory_order_release) return memory_order_relaxed;
    if (succ == memory_order_acq_rel) return memory_order_acquire;
    return succ;
}

void *dm_atomic_i64_new(int64_t init) {
    DmAtomicI64 *a = (DmAtomicI64 *)malloc(sizeof(DmAtomicI64));
    if (DM_UNLIKELY(!a)) abort();
    atomic_init(&a->val, init);
    return (void *)a;
}

void dm_atomic_i64_free(void *p) {
    free(p);
}

int64_t dm_atomic_i64_load(void *p, int32_t order) {
    if (!p) return 0;
    DmAtomicI64 *a = (DmAtomicI64 *)p;
    return atomic_load_explicit(&a->val, dm_order_load(order));
}

void dm_atomic_i64_store(void *p, int64_t val, int32_t order) {
    if (!p) return;
    DmAtomicI64 *a = (DmAtomicI64 *)p;
    atomic_store_explicit(&a->val, val, dm_order_store(order));
}

int64_t dm_atomic_i64_swap(void *p, int64_t val, int32_t order) {
    if (!p) return 0;
    DmAtomicI64 *a = (DmAtomicI64 *)p;
    return atomic_exchange_explicit(&a->val, val, dm_order_rmw(order));
}

bool dm_atomic_i64_cas(void *p, int64_t expected, int64_t desired, int32_t order) {
    if (!p) return false;
    DmAtomicI64 *a = (DmAtomicI64 *)p;
    memory_order succ = dm_order_rmw(order);
    memory_order fail = dm_order_cas_fail(succ);
    int64_t exp = expected;
    return atomic_compare_exchange_strong_explicit(&a->val, &exp, desired, succ, fail);
}

int64_t dm_atomic_i64_fetch_add(void *p, int64_t v, int32_t order) {
    if (!p) return 0;
    DmAtomicI64 *a = (DmAtomicI64 *)p;
    return atomic_fetch_add_explicit(&a->val, v, dm_order_rmw(order));
}

int64_t dm_atomic_i64_fetch_sub(void *p, int64_t v, int32_t order) {
    if (!p) return 0;
    DmAtomicI64 *a = (DmAtomicI64 *)p;
    return atomic_fetch_sub_explicit(&a->val, v, dm_order_rmw(order));
}

int64_t dm_atomic_i64_fetch_and(void *p, int64_t v, int32_t order) {
    if (!p) return 0;
    DmAtomicI64 *a = (DmAtomicI64 *)p;
    return atomic_fetch_and_explicit(&a->val, v, dm_order_rmw(order));
}

int64_t dm_atomic_i64_fetch_or(void *p, int64_t v, int32_t order) {
    if (!p) return 0;
    DmAtomicI64 *a = (DmAtomicI64 *)p;
    return atomic_fetch_or_explicit(&a->val, v, dm_order_rmw(order));
}

int64_t dm_atomic_i64_fetch_xor(void *p, int64_t v, int32_t order) {
    if (!p) return 0;
    DmAtomicI64 *a = (DmAtomicI64 *)p;
    return atomic_fetch_xor_explicit(&a->val, v, dm_order_rmw(order));
}

void dm_atomic_fence(int32_t order) {
    atomic_thread_fence(dm_order_rmw(order));
}

/* ==================== Sync Primitives (Mutex, RwLock, Cond) ==================== */

#if DM_HAS_PTHREADS

void *dm_sync_mutex_new(void) {
    pthread_mutex_t *m = (pthread_mutex_t *)malloc(sizeof(pthread_mutex_t));
    if (DM_UNLIKELY(!m)) abort();
    if (pthread_mutex_init(m, NULL) != 0) {
        free(m);
        abort();
    }
    return (void *)m;
}

void dm_sync_mutex_free(void *p) {
    if (!p) return;
    pthread_mutex_t *m = (pthread_mutex_t *)p;
    (void)pthread_mutex_destroy(m);
    free(m);
}

void dm_sync_mutex_lock(void *p) {
    if (!p) return;
    (void)pthread_mutex_lock((pthread_mutex_t *)p);
}

bool dm_sync_mutex_try_lock(void *p) {
    if (!p) return false;
    return pthread_mutex_trylock((pthread_mutex_t *)p) == 0;
}

void dm_sync_mutex_unlock(void *p) {
    if (!p) return;
    (void)pthread_mutex_unlock((pthread_mutex_t *)p);
}

void *dm_sync_rwlock_new(void) {
    pthread_rwlock_t *rw = (pthread_rwlock_t *)malloc(sizeof(pthread_rwlock_t));
    if (DM_UNLIKELY(!rw)) abort();
    if (pthread_rwlock_init(rw, NULL) != 0) {
        free(rw);
        abort();
    }
    return (void *)rw;
}

void dm_sync_rwlock_free(void *p) {
    if (!p) return;
    pthread_rwlock_t *rw = (pthread_rwlock_t *)p;
    (void)pthread_rwlock_destroy(rw);
    free(rw);
}

void dm_sync_rwlock_read_lock(void *p) {
    if (!p) return;
    (void)pthread_rwlock_rdlock((pthread_rwlock_t *)p);
}

bool dm_sync_rwlock_try_read_lock(void *p) {
    if (!p) return false;
    return pthread_rwlock_tryrdlock((pthread_rwlock_t *)p) == 0;
}

void dm_sync_rwlock_write_lock(void *p) {
    if (!p) return;
    (void)pthread_rwlock_wrlock((pthread_rwlock_t *)p);
}

bool dm_sync_rwlock_try_write_lock(void *p) {
    if (!p) return false;
    return pthread_rwlock_trywrlock((pthread_rwlock_t *)p) == 0;
}

void dm_sync_rwlock_unlock(void *p) {
    if (!p) return;
    (void)pthread_rwlock_unlock((pthread_rwlock_t *)p);
}

void *dm_sync_cond_new(void) {
    pthread_cond_t *cv = (pthread_cond_t *)malloc(sizeof(pthread_cond_t));
    if (DM_UNLIKELY(!cv)) abort();
    if (pthread_cond_init(cv, NULL) != 0) {
        free(cv);
        abort();
    }
    return (void *)cv;
}

void dm_sync_cond_free(void *p) {
    if (!p) return;
    pthread_cond_t *cv = (pthread_cond_t *)p;
    (void)pthread_cond_destroy(cv);
    free(cv);
}

void dm_sync_cond_wait(void *cv, void *mu) {
    if (!cv || !mu) return;
    (void)pthread_cond_wait((pthread_cond_t *)cv, (pthread_mutex_t *)mu);
}

bool dm_sync_cond_wait_timeout_ms(void *cv, void *mu, int64_t timeout_ms) {
    if (!cv || !mu) return false;
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) != 0) return false;
    if (timeout_ms < 0) timeout_ms = 0;
    /* Clamp timeout to 100 years (~3.15e9 s) to prevent time_t signed overflow */
    const int64_t max_add_sec = 3153600000LL;
    int64_t add_sec = timeout_ms / 1000LL;
    int64_t add_nsec = (timeout_ms % 1000LL) * 1000000LL;
    if (add_sec > max_add_sec) {
        add_sec = max_add_sec;
        add_nsec = 0;
    }
    ts.tv_sec += (time_t)add_sec;
    ts.tv_nsec += (long)add_nsec;
    if (ts.tv_nsec >= 1000000000L) {
        ts.tv_sec += 1;
        ts.tv_nsec -= 1000000000L;
    }
    int rc = pthread_cond_timedwait((pthread_cond_t *)cv, (pthread_mutex_t *)mu, &ts);
    return rc == 0;
}

void dm_sync_cond_notify_one(void *cv) {
    if (!cv) return;
    (void)pthread_cond_signal((pthread_cond_t *)cv);
}

void dm_sync_cond_notify_all(void *cv) {
    if (!cv) return;
    (void)pthread_cond_broadcast((pthread_cond_t *)cv);
}

#else

typedef struct {
    bool locked;
} DmStubMutex;

typedef struct {
    int32_t state; /* 0 = unlocked, >0 = readers, -1 = writer */
} DmStubRwLock;

typedef struct {
    uint8_t dummy;
} DmStubCond;

void *dm_sync_mutex_new(void) {
    DmStubMutex *m = (DmStubMutex *)calloc(1, sizeof(DmStubMutex));
    if (DM_UNLIKELY(!m)) abort();
    return (void *)m;
}

void dm_sync_mutex_free(void *p) { free(p); }

void dm_sync_mutex_lock(void *p) {
    if (!p) return;
    ((DmStubMutex *)p)->locked = true;
}

bool dm_sync_mutex_try_lock(void *p) {
    if (!p) return false;
    DmStubMutex *m = (DmStubMutex *)p;
    if (m->locked) return false;
    m->locked = true;
    return true;
}

void dm_sync_mutex_unlock(void *p) {
    if (!p) return;
    ((DmStubMutex *)p)->locked = false;
}

void *dm_sync_rwlock_new(void) {
    DmStubRwLock *rw = (DmStubRwLock *)calloc(1, sizeof(DmStubRwLock));
    if (DM_UNLIKELY(!rw)) abort();
    return (void *)rw;
}

void dm_sync_rwlock_free(void *p) { free(p); }

void dm_sync_rwlock_read_lock(void *p) {
    if (!p) return;
    DmStubRwLock *rw = (DmStubRwLock *)p;
    if (rw->state >= 0) rw->state++;
}

bool dm_sync_rwlock_try_read_lock(void *p) {
    if (!p) return false;
    DmStubRwLock *rw = (DmStubRwLock *)p;
    if (rw->state < 0) return false;
    rw->state++;
    return true;
}

void dm_sync_rwlock_write_lock(void *p) {
    if (!p) return;
    ((DmStubRwLock *)p)->state = -1;
}

bool dm_sync_rwlock_try_write_lock(void *p) {
    if (!p) return false;
    DmStubRwLock *rw = (DmStubRwLock *)p;
    if (rw->state != 0) return false;
    rw->state = -1;
    return true;
}

void dm_sync_rwlock_unlock(void *p) {
    if (!p) return;
    DmStubRwLock *rw = (DmStubRwLock *)p;
    if (rw->state > 0) rw->state--;
    else rw->state = 0;
}

void *dm_sync_cond_new(void) {
    DmStubCond *cv = (DmStubCond *)calloc(1, sizeof(DmStubCond));
    if (DM_UNLIKELY(!cv)) abort();
    return (void *)cv;
}

void dm_sync_cond_free(void *p) { free(p); }

void dm_sync_cond_wait(void *cv, void *mu) {
    (void)cv;
    (void)mu;
}

bool dm_sync_cond_wait_timeout_ms(void *cv, void *mu, int64_t timeout_ms) {
    (void)cv;
    (void)mu;
    (void)timeout_ms;
    return false;
}

void dm_sync_cond_notify_one(void *cv) { (void)cv; }
void dm_sync_cond_notify_all(void *cv) { (void)cv; }

#endif

/* ==================== MPMC Channels (Int64 & String) ==================== */

typedef struct {
#if DM_HAS_PTHREADS
    pthread_mutex_t mu;
    pthread_cond_t not_empty;
    pthread_cond_t not_full;
#endif
    int64_t *buf;
    size_t head;
    size_t len;
    size_t alloc_cap;
    size_t bound; /* 0 = unbounded, >0 = bounded */
    bool closed;
} DmChanI64;

static void dm_chan_i64_grow(DmChanI64 *c) {
    size_t min_cap = dm_checked_add_size(c->alloc_cap, 1u, "dm_chan_i64_grow");
    size_t new_cap = dm_grow_cap(c->alloc_cap, min_cap, 16u, "dm_chan_i64_grow");
    size_t bytes = dm_checked_mul_size(new_cap, sizeof(int64_t), "dm_chan_i64_grow");
    int64_t *nb = (int64_t *)malloc(bytes);
    if (DM_UNLIKELY(!nb)) dm_oom_abort("dm_chan_i64_grow");
    for (size_t i = 0; i < c->len; i++) {
        nb[i] = c->buf[(c->head + i) % c->alloc_cap];
    }
    free(c->buf);
    c->buf = nb;
    c->head = 0;
    c->alloc_cap = new_cap;
}

void *dm_chan_i64_new(int64_t cap) {
    DmChanI64 *c = (DmChanI64 *)calloc(1, sizeof(DmChanI64));
    if (DM_UNLIKELY(!c)) dm_oom_abort("dm_chan_i64_new");
    c->bound = cap > 0 ? (size_t)cap : 0u;
    c->alloc_cap = c->bound > 0 ? c->bound : 16u;
    size_t bytes = dm_checked_mul_size(c->alloc_cap, sizeof(int64_t), "dm_chan_i64_new");
    c->buf = (int64_t *)malloc(bytes);
    if (DM_UNLIKELY(!c->buf)) dm_oom_abort("dm_chan_i64_new");
#if DM_HAS_PTHREADS
    if (pthread_mutex_init(&c->mu, NULL) != 0) {
        free(c->buf);
        free(c);
        abort();
    }
    if (pthread_cond_init(&c->not_empty, NULL) != 0) {
        (void)pthread_mutex_destroy(&c->mu);
        free(c->buf);
        free(c);
        abort();
    }
    if (pthread_cond_init(&c->not_full, NULL) != 0) {
        (void)pthread_cond_destroy(&c->not_empty);
        (void)pthread_mutex_destroy(&c->mu);
        free(c->buf);
        free(c);
        abort();
    }
#endif
    return (void *)c;
}

void dm_chan_i64_free(void *ch) {
    if (!ch) return;
    DmChanI64 *c = (DmChanI64 *)ch;
#if DM_HAS_PTHREADS
    (void)pthread_cond_destroy(&c->not_full);
    (void)pthread_cond_destroy(&c->not_empty);
    (void)pthread_mutex_destroy(&c->mu);
#endif
    free(c->buf);
    free(c);
}

int32_t dm_chan_i64_send(void *ch, int64_t val) {
    if (!ch) return -1;
    DmChanI64 *c = (DmChanI64 *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
    while (!c->closed && c->bound > 0 && c->len >= c->bound) {
        pthread_cond_wait(&c->not_full, &c->mu);
    }
#else
    if (!c->closed && c->bound > 0 && c->len >= c->bound) {
        return 1;
    }
#endif
    if (c->closed) {
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        return -1;
    }
    if (c->bound == 0 && c->len == c->alloc_cap) {
        dm_chan_i64_grow(c);
    }
    c->buf[(c->head + c->len) % c->alloc_cap] = val;
    c->len++;
#if DM_HAS_PTHREADS
    pthread_cond_signal(&c->not_empty);
    pthread_mutex_unlock(&c->mu);
#endif
    return 0;
}

int32_t dm_chan_i64_try_send(void *ch, int64_t val) {
    if (!ch) return -1;
    DmChanI64 *c = (DmChanI64 *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    if (c->closed) {
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        return -1;
    }
    if (c->bound > 0 && c->len >= c->bound) {
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        return 1;
    }
    if (c->bound == 0 && c->len == c->alloc_cap) {
        dm_chan_i64_grow(c);
    }
    c->buf[(c->head + c->len) % c->alloc_cap] = val;
    c->len++;
#if DM_HAS_PTHREADS
    pthread_cond_signal(&c->not_empty);
    pthread_mutex_unlock(&c->mu);
#endif
    return 0;
}

int32_t dm_chan_i64_recv(void *ch, int64_t *out_val) {
    if (!ch) return -1;
    DmChanI64 *c = (DmChanI64 *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
    while (c->len == 0 && !c->closed) {
        pthread_cond_wait(&c->not_empty, &c->mu);
    }
#endif
    if (c->len == 0) {
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        return -1;
    }
    int64_t v = c->buf[c->head];
    c->head = (c->head + 1u) % c->alloc_cap;
    c->len--;
    if (out_val) *out_val = v;
#if DM_HAS_PTHREADS
    if (c->bound > 0) {
        pthread_cond_signal(&c->not_full);
    }
    pthread_mutex_unlock(&c->mu);
#endif
    return 0;
}

int32_t dm_chan_i64_try_recv(void *ch, int64_t *out_val) {
    if (!ch) return -1;
    DmChanI64 *c = (DmChanI64 *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    if (c->len == 0) {
        int32_t rc = c->closed ? -1 : 1;
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        return rc;
    }
    int64_t v = c->buf[c->head];
    c->head = (c->head + 1u) % c->alloc_cap;
    c->len--;
    if (out_val) *out_val = v;
#if DM_HAS_PTHREADS
    if (c->bound > 0) {
        pthread_cond_signal(&c->not_full);
    }
    pthread_mutex_unlock(&c->mu);
#endif
    return 0;
}

void dm_chan_i64_close(void *ch) {
    if (!ch) return;
    DmChanI64 *c = (DmChanI64 *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    c->closed = true;
#if DM_HAS_PTHREADS
    pthread_cond_broadcast(&c->not_empty);
    pthread_cond_broadcast(&c->not_full);
    pthread_mutex_unlock(&c->mu);
#endif
}

int64_t dm_chan_i64_len(void *ch) {
    if (!ch) return 0;
    DmChanI64 *c = (DmChanI64 *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    int64_t n = (int64_t)c->len;
#if DM_HAS_PTHREADS
    pthread_mutex_unlock(&c->mu);
#endif
    return n;
}

bool dm_chan_i64_is_closed(void *ch) {
    if (!ch) return true;
    DmChanI64 *c = (DmChanI64 *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    bool cl = c->closed;
#if DM_HAS_PTHREADS
    pthread_mutex_unlock(&c->mu);
#endif
    return cl;
}

typedef struct {
#if DM_HAS_PTHREADS
    pthread_mutex_t mu;
    pthread_cond_t not_empty;
    pthread_cond_t not_full;
#endif
    DmString *buf;
    size_t head;
    size_t len;
    size_t alloc_cap;
    size_t bound;
    bool closed;
} DmChanStr;

static void dm_chan_str_grow(DmChanStr *c) {
    size_t min_cap = dm_checked_add_size(c->alloc_cap, 1u, "dm_chan_str_grow");
    size_t new_cap = dm_grow_cap(c->alloc_cap, min_cap, 16u, "dm_chan_str_grow");
    size_t bytes = dm_checked_mul_size(new_cap, sizeof(DmString), "dm_chan_str_grow");
    DmString *nb = (DmString *)malloc(bytes);
    if (DM_UNLIKELY(!nb)) dm_oom_abort("dm_chan_str_grow");
    for (size_t i = 0; i < c->len; i++) {
        nb[i] = c->buf[(c->head + i) % c->alloc_cap];
    }
    free(c->buf);
    c->buf = nb;
    c->head = 0;
    c->alloc_cap = new_cap;
}

void *dm_chan_str_new(int64_t cap) {
    DmChanStr *c = (DmChanStr *)calloc(1, sizeof(DmChanStr));
    if (DM_UNLIKELY(!c)) dm_oom_abort("dm_chan_str_new");
    c->bound = cap > 0 ? (size_t)cap : 0u;
    c->alloc_cap = c->bound > 0 ? c->bound : 16u;
    size_t bytes = dm_checked_mul_size(c->alloc_cap, sizeof(DmString), "dm_chan_str_new");
    c->buf = (DmString *)malloc(bytes);
    if (DM_UNLIKELY(!c->buf)) dm_oom_abort("dm_chan_str_new");
#if DM_HAS_PTHREADS
    if (pthread_mutex_init(&c->mu, NULL) != 0) {
        free(c->buf);
        free(c);
        abort();
    }
    if (pthread_cond_init(&c->not_empty, NULL) != 0) {
        (void)pthread_mutex_destroy(&c->mu);
        free(c->buf);
        free(c);
        abort();
    }
    if (pthread_cond_init(&c->not_full, NULL) != 0) {
        (void)pthread_cond_destroy(&c->not_empty);
        (void)pthread_mutex_destroy(&c->mu);
        free(c->buf);
        free(c);
        abort();
    }
#endif
    return (void *)c;
}

void dm_chan_str_free(void *ch) {
    if (!ch) return;
    DmChanStr *c = (DmChanStr *)ch;
    for (size_t i = 0; i < c->len; i++) {
        dm_string_drop(&c->buf[(c->head + i) % c->alloc_cap]);
    }
#if DM_HAS_PTHREADS
    (void)pthread_cond_destroy(&c->not_full);
    (void)pthread_cond_destroy(&c->not_empty);
    (void)pthread_mutex_destroy(&c->mu);
#endif
    free(c->buf);
    free(c);
}

int32_t dm_chan_str_send(void *ch, const DmStr *s) {
    if (!ch) return -1;
    DmChanStr *c = (DmChanStr *)ch;
    DmString owned = (s && s->len > 0)
        ? dm_string_from_bytes(s->ptr, s->len)
        : dm_string_from_static("", 0);
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
    while (!c->closed && c->bound > 0 && c->len >= c->bound) {
        pthread_cond_wait(&c->not_full, &c->mu);
    }
#else
    if (!c->closed && c->bound > 0 && c->len >= c->bound) {
        dm_string_drop(&owned);
        return 1;
    }
#endif
    if (c->closed) {
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        dm_string_drop(&owned);
        return -1;
    }
    if (c->bound == 0 && c->len == c->alloc_cap) {
        dm_chan_str_grow(c);
    }
    c->buf[(c->head + c->len) % c->alloc_cap] = owned;
    c->len++;
#if DM_HAS_PTHREADS
    pthread_cond_signal(&c->not_empty);
    pthread_mutex_unlock(&c->mu);
#endif
    return 0;
}

int32_t dm_chan_str_try_send(void *ch, const DmStr *s) {
    if (!ch) return -1;
    DmChanStr *c = (DmChanStr *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    if (c->closed) {
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        return -1;
    }
    if (c->bound > 0 && c->len >= c->bound) {
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        return 1;
    }
    if (c->bound == 0 && c->len == c->alloc_cap) {
        dm_chan_str_grow(c);
    }
    c->buf[(c->head + c->len) % c->alloc_cap] = (s && s->len > 0)
        ? dm_string_from_bytes(s->ptr, s->len)
        : dm_string_from_static("", 0);
    c->len++;
#if DM_HAS_PTHREADS
    pthread_cond_signal(&c->not_empty);
    pthread_mutex_unlock(&c->mu);
#endif
    return 0;
}

int32_t dm_chan_str_recv(void *ch, DmString *out_s) {
    if (!ch) {
        if (out_s) *out_s = dm_string_from_static("", 0);
        return -1;
    }
    DmChanStr *c = (DmChanStr *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
    while (c->len == 0 && !c->closed) {
        pthread_cond_wait(&c->not_empty, &c->mu);
    }
#endif
    if (c->len == 0) {
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        if (out_s) *out_s = dm_string_from_static("", 0);
        return -1;
    }
    DmString v = c->buf[c->head];
    c->head = (c->head + 1u) % c->alloc_cap;
    c->len--;
    if (out_s) *out_s = v;
    else dm_string_drop(&v);
#if DM_HAS_PTHREADS
    if (c->bound > 0) {
        pthread_cond_signal(&c->not_full);
    }
    pthread_mutex_unlock(&c->mu);
#endif
    return 0;
}

int32_t dm_chan_str_try_recv(void *ch, DmString *out_s) {
    if (!ch) {
        if (out_s) *out_s = dm_string_from_static("", 0);
        return -1;
    }
    DmChanStr *c = (DmChanStr *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    if (c->len == 0) {
        int32_t rc = c->closed ? -1 : 1;
#if DM_HAS_PTHREADS
        pthread_mutex_unlock(&c->mu);
#endif
        if (out_s) *out_s = dm_string_from_static("", 0);
        return rc;
    }
    DmString v = c->buf[c->head];
    c->head = (c->head + 1u) % c->alloc_cap;
    c->len--;
    if (out_s) *out_s = v;
    else dm_string_drop(&v);
#if DM_HAS_PTHREADS
    if (c->bound > 0) {
        pthread_cond_signal(&c->not_full);
    }
    pthread_mutex_unlock(&c->mu);
#endif
    return 0;
}

void dm_chan_str_close(void *ch) {
    if (!ch) return;
    DmChanStr *c = (DmChanStr *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    c->closed = true;
#if DM_HAS_PTHREADS
    pthread_cond_broadcast(&c->not_empty);
    pthread_cond_broadcast(&c->not_full);
    pthread_mutex_unlock(&c->mu);
#endif
}

int64_t dm_chan_str_len(void *ch) {
    if (!ch) return 0;
    DmChanStr *c = (DmChanStr *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    int64_t n = (int64_t)c->len;
#if DM_HAS_PTHREADS
    pthread_mutex_unlock(&c->mu);
#endif
    return n;
}

bool dm_chan_str_is_closed(void *ch) {
    if (!ch) return true;
    DmChanStr *c = (DmChanStr *)ch;
#if DM_HAS_PTHREADS
    pthread_mutex_lock(&c->mu);
#endif
    bool cl = c->closed;
#if DM_HAS_PTHREADS
    pthread_mutex_unlock(&c->mu);
#endif
    return cl;
}

/* ==================== Thread & Crypto Helpers ==================== */

int64_t dm_rt_par_num_threads(void) {
    return dm_par_num_threads();
}

void dm_thread_yield(void) {
#if DM_HAS_PTHREADS
    (void)sched_yield();
#endif
}

uint64_t dm_thread_current_id(void) {
#if DM_HAS_PTHREADS
    pthread_t self = pthread_self();
    uint64_t id = 0;
    size_t n = sizeof(self) < sizeof(id) ? sizeof(self) : sizeof(id);
    memcpy(&id, &self, n);
    return id;
#else
    return 1u;
#endif
}

void dm_crypto_zeroize(void *ptr, int64_t len) {
    if (!ptr || len <= 0) return;
    volatile uint8_t *p = (volatile uint8_t *)ptr;
    for (int64_t i = 0; i < len; i++) {
        p[i] = 0;
    }
    atomic_signal_fence(memory_order_seq_cst);
}

void dm_array_u8_zeroize(DmArray *a) {
    if (!a || !a->data) return;
    size_t n_elems = a->cap > a->len ? a->cap : a->len;
    if (n_elems == 0) return;
    size_t es = a->elem_size ? a->elem_size : 1u;
    size_t total = dm_checked_mul_size(n_elems, es, "dm_array_u8_zeroize");
    if (total > (size_t)INT64_MAX) total = (size_t)INT64_MAX;
    dm_crypto_zeroize(a->data, (int64_t)total);
}

bool dm_crypto_ct_eq(const DmStr *a, const DmStr *b) {
    if (!a || !b) return false;
    if (a->len != b->len) return false;
    if (a->len == 0) return true;
    if (!a->ptr || !b->ptr) return false;
    volatile uint8_t diff = 0;
    const volatile uint8_t *pa = (const volatile uint8_t *)a->ptr;
    const volatile uint8_t *pb = (const volatile uint8_t *)b->ptr;
    for (size_t i = 0; i < a->len; i++) {
        diff = (uint8_t)(diff | (uint8_t)(pa[i] ^ pb[i]));
    }
    atomic_signal_fence(memory_order_seq_cst);
    return diff == 0;
}

void dm_rt_bytes_to_array(DmArray *out, const DmStr *b) {
    if (!out) return;
    size_t len = (b && b->ptr) ? b->len : 0;
    *out = dm_array_with_capacity(1, len);
    if (len > 0 && out->data) {
        memcpy(out->data, b->ptr, len);
        out->len = len;
    }
}

/* Portable errno -> IoErrorKind tag mapping:
 *  0=Other, 1=NotFound, 2=PermissionDenied, 3=AlreadyExists, 4=WouldBlock,
 *  5=Interrupted, 6=BrokenPipe, 7=TimedOut, 8=InvalidInput, 9=IsADirectory,
 * 10=NotADirectory, 11=DirectoryNotEmpty, 12=UnexpectedEof, 13=ConnectionRefused,
 * 14=ConnectionReset, 15=AddrInUse, 16=Unsupported
 */
int32_t dm_os_errno_to_kind(int32_t err) {
    uint32_t ue = err < 0 ? (uint32_t)0 - (uint32_t)err : (uint32_t)err;
    if (ue > (uint32_t)INT_MAX) return 0;
    int e = (int)ue;
    switch (e) {
        case ENOENT: return 1;
        case EACCES:
        case EPERM: return 2;
        case EEXIST: return 3;
#ifdef EAGAIN
        case EAGAIN: return 4;
#endif
#if defined(EWOULDBLOCK) && (!defined(EAGAIN) || EWOULDBLOCK != EAGAIN)
        case EWOULDBLOCK: return 4;
#endif
        case EINTR: return 5;
        case EPIPE: return 6;
#ifdef ETIMEDOUT
        case ETIMEDOUT: return 7;
#endif
        case EINVAL: return 8;
        case EISDIR: return 9;
        case ENOTDIR: return 10;
#ifdef ENOTEMPTY
        case ENOTEMPTY: return 11;
#endif
#ifdef ECONNREFUSED
        case ECONNREFUSED: return 13;
#endif
#ifdef ECONNRESET
        case ECONNRESET: return 14;
#endif
#ifdef EADDRINUSE
        case EADDRINUSE: return 15;
#endif
#ifdef ENOSYS
        case ENOSYS: return 16;
#endif
#if defined(ENOTSUP) && (!defined(ENOSYS) || ENOTSUP != ENOSYS)
        case ENOTSUP: return 16;
#endif
        default: return 0;
    }
}

int32_t dm_sys_poll_many(const int32_t *fds, const int16_t *events, int16_t *revents, int32_t count, int32_t timeout_ms) {
#if DM_HAS_POSIX
    if (count < 0) return -EINVAL;
    if (count == 0) {
        if (timeout_ms > 0) {
            dm_rt_sleep_ns((int64_t)timeout_ms * 1000000LL);
        }
        return 0;
    }
    if (!fds || !events || !revents) return -EINVAL;
    struct pollfd stack_pfds[64];
    struct pollfd *pfds = stack_pfds;
    if (count > 64) {
        if ((size_t)count > SIZE_MAX / sizeof(struct pollfd)) return -ENOMEM;
        pfds = (struct pollfd *)malloc((size_t)count * sizeof(struct pollfd));
        if (!pfds) return -ENOMEM;
    }
    for (int32_t i = 0; i < count; i++) {
        pfds[i].fd = fds[i];
        short ev = 0;
        if (events[i] & 1) ev |= POLLIN;
        if (events[i] & 4) ev |= POLLOUT;
        pfds[i].events = ev;
        pfds[i].revents = 0;
    }
    int64_t deadline_ns = timeout_ms > 0
        ? (dm_rt_time_monotonic_ns() + (int64_t)timeout_ms * 1000000LL)
        : 0;
    int rc;
    for (;;) {
        int cur_to = (int)timeout_ms;
        if (timeout_ms > 0) {
            int64_t rem_ns = deadline_ns - dm_rt_time_monotonic_ns();
            if (rem_ns <= 0) {
                rc = 0;
                break;
            }
            int64_t rem_ms = (rem_ns + 999999LL) / 1000000LL;
            cur_to = rem_ms > (int64_t)INT_MAX ? INT_MAX : (int)rem_ms;
        }
        rc = poll(pfds, (nfds_t)count, cur_to);
        if (rc < 0 && errno == EINTR) continue;
        break;
    }
    int32_t err_ret = rc < 0 ? dm_neg_errno() : (int32_t)rc;
    if (rc >= 0) {
        for (int32_t i = 0; i < count; i++) {
            int16_t re = 0;
            if (pfds[i].revents & POLLIN) re |= 1;
            if (pfds[i].revents & POLLOUT) re |= 4;
            if (pfds[i].revents & POLLERR) re |= 8;
            if (pfds[i].revents & POLLHUP) re |= 16;
            if (pfds[i].revents & POLLNVAL) re |= 32;
            revents[i] = re;
        }
    }
    if (pfds != stack_pfds) free(pfds);
    return err_ret;
#else
    (void)fds; (void)events; (void)revents; (void)count; (void)timeout_ms;
    return DM_ENOSYS_VAL;
#endif
}

int32_t dm_os_tz_offset_secs(int64_t unix_secs) {
    time_t t = (time_t)unix_secs;
    struct tm local_tm;
    struct tm utc_tm;
#if defined(_WIN32)
    if (localtime_s(&local_tm, &t) != 0 || gmtime_s(&utc_tm, &t) != 0) return 0;
#else
    if (!localtime_r(&t, &local_tm) || !gmtime_r(&t, &utc_tm)) return 0;
#endif
    /* Compute (local - utc) in seconds without relying on non-standard tm_gmtoff */
    int64_t l_days = (int64_t)local_tm.tm_yday;
    int64_t u_days = (int64_t)utc_tm.tm_yday;
    int64_t day_diff = l_days - u_days;
    if (local_tm.tm_year > utc_tm.tm_year) day_diff = 1;
    else if (local_tm.tm_year < utc_tm.tm_year) day_diff = -1;
    int64_t l_sec = (int64_t)local_tm.tm_hour * 3600 + (int64_t)local_tm.tm_min * 60 + (int64_t)local_tm.tm_sec;
    int64_t u_sec = (int64_t)utc_tm.tm_hour * 3600 + (int64_t)utc_tm.tm_min * 60 + (int64_t)utc_tm.tm_sec;
    return (int32_t)(day_diff * 86400 + (l_sec - u_sec));
}

int32_t dm_os_tz_name(DmString *out, int64_t unix_secs) {
    if (!out) return -EINVAL;
    time_t t = (time_t)unix_secs;
    struct tm local_tm;
#if defined(_WIN32)
    if (localtime_s(&local_tm, &t) != 0) {
        *out = dm_string_from_static("UTC", 3);
        return 0;
    }
#else
    if (!localtime_r(&t, &local_tm)) {
        *out = dm_string_from_static("UTC", 3);
        return 0;
    }
#endif
    char buf[64];
    size_t n = strftime(buf, sizeof(buf), "%Z", &local_tm);
    if (n == 0) {
        *out = dm_string_from_static("UTC", 3);
    } else {
        *out = dm_string_from_bytes(buf, n);
    }
    return 0;
}
