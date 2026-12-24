/* Deterministic Lexer/Tokenizer FSM Benchmark (20 MiB generated ASCII source) */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum {
    TOK_IDENT = 1,
    TOK_NUM   = 2,
    TOK_STR   = 3,
    TOK_OP    = 4,
    TOK_PUNCT = 5,
    TOK_COMM  = 6
};

static inline int is_alpha(uint8_t c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_';
}

static inline int is_digit(uint8_t c) {
    return c >= '0' && c <= '9';
}

static inline int is_alnum(uint8_t c) {
    return is_alpha(c) || is_digit(c);
}

static inline uint64_t fnv_mix(uint64_t h, uint64_t v) {
    h ^= v;
    return h * 1099511628211ULL;
}

int main(void) {
    const size_t total_len = 20 * 1024 * 1024;
    uint8_t *buf = (uint8_t *)malloc(total_len);
    if (!buf) return 1;

    static const char snippet[] =
        "fn compute_hash(seed: u64, count: i64) -> u64 {\n"
        "  // compute deterministic checksum over items\n"
        "  let mut acc = 14695981039346656037;\n"
        "  let msg = \"hello \\\"world\\\" 12345\";\n"
        "  while count >= 0 && acc != 0 {\n"
        "    acc += (seed * 31) - 7;\n"
        "    count -= 1;\n"
        "  }\n"
        "  return acc;\n"
        "}\n";
    const size_t snip_len = sizeof(snippet) - 1;

    size_t pos = 0;
    size_t block = 0;
    while (pos < total_len) {
        size_t copy_len = total_len - pos;
        if (copy_len > snip_len) copy_len = snip_len;
        memcpy(buf + pos, snippet, copy_len);
        /* Vary a digit in each full block so content isn't trivially periodic */
        if (copy_len == snip_len) {
            buf[pos + 110] = (uint8_t)('0' + (block % 10));
        }
        pos += copy_len;
        block++;
    }

    uint64_t tok_count = 0;
    uint64_t hash = 14695981039346656037ULL;

    size_t i = 0;
    while (i < total_len) {
        uint8_t c = buf[i];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r') {
            i++;
            continue;
        }
        size_t start = i;
        uint64_t kind = TOK_PUNCT;
        if (is_alpha(c)) {
            i++;
            while (i < total_len && is_alnum(buf[i])) {
                i++;
            }
            kind = TOK_IDENT;
        } else if (is_digit(c)) {
            i++;
            while (i < total_len && is_digit(buf[i])) {
                i++;
            }
            kind = TOK_NUM;
        } else if (c == '"') {
            i++;
            while (i < total_len) {
                uint8_t sc = buf[i];
                if (sc == '\\' && i + 1 < total_len) {
                    i += 2;
                } else if (sc == '"') {
                    i++;
                    break;
                } else {
                    i++;
                }
            }
            kind = TOK_STR;
        } else if (c == '/' && i + 1 < total_len && buf[i + 1] == '/') {
            i += 2;
            while (i < total_len && buf[i] != '\n') {
                i++;
            }
            kind = TOK_COMM;
        } else if (c == '=' || c == '!' || c == '<' || c == '>' ||
                   c == '+' || c == '-' || c == '*' || c == '/' ||
                   c == '&' || c == '|') {
            i++;
            if (i < total_len) {
                uint8_t n = buf[i];
                if (n == '=' || (c == '-' && n == '>') ||
                    (c == '&' && n == '&') || (c == '|' && n == '|')) {
                    i++;
                }
            }
            kind = TOK_OP;
        } else {
            i++;
            kind = TOK_PUNCT;
        }

        uint64_t tlen = (uint64_t)(i - start);
        tok_count++;
        hash = fnv_mix(hash, (kind << 16) | tlen);
    }

    free(buf);
    printf("%llu %llu\n", (unsigned long long)tok_count, (unsigned long long)hash);
    return 0;
}
