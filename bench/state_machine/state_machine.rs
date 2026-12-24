// Deterministic Lexer/Tokenizer FSM Benchmark (20 MiB generated ASCII source)

const TOK_IDENT: u64 = 1;
const TOK_NUM: u64 = 2;
const TOK_STR: u64 = 3;
const TOK_OP: u64 = 4;
const TOK_PUNCT: u64 = 5;
const TOK_COMM: u64 = 6;

#[inline]
fn is_alpha(c: u8) -> bool {
    (c >= b'a' && c <= b'z') || (c >= b'A' && c <= b'Z') || c == b'_'
}

#[inline]
fn is_digit(c: u8) -> bool {
    c >= b'0' && c <= b'9'
}

#[inline]
fn is_alnum(c: u8) -> bool {
    is_alpha(c) || is_digit(c)
}

#[inline]
fn fnv_mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(1099511628211)
}

fn main() {
    let total_len: usize = 20 * 1024 * 1024;
    let snippet: &[u8] = concat!(
        "fn compute_hash(seed: u64, count: i64) -> u64 {\n",
        "  // compute deterministic checksum over items\n",
        "  let mut acc = 14695981039346656037;\n",
        "  let msg = \"hello \\\"world\\\" 12345\";\n",
        "  while count >= 0 && acc != 0 {\n",
        "    acc += (seed * 31) - 7;\n",
        "    count -= 1;\n",
        "  }\n",
        "  return acc;\n",
        "}\n"
    ).as_bytes();
    let snip_len = snippet.len();

    let mut buf = vec![0u8; total_len];
    let mut pos: usize = 0;
    let mut block: usize = 0;
    while pos < total_len {
        let mut copy_len = total_len - pos;
        if copy_len > snip_len {
            copy_len = snip_len;
        }
        buf[pos..pos + copy_len].copy_from_slice(&snippet[..copy_len]);
        if copy_len == snip_len {
            buf[pos + 110] = b'0' + (block % 10) as u8;
        }
        pos += copy_len;
        block += 1;
    }

    let mut tok_count: u64 = 0;
    let mut hash: u64 = 14695981039346656037;

    let mut i: usize = 0;
    while i < total_len {
        let c = buf[i];
        if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r' {
            i += 1;
            continue;
        }
        let start = i;
        let kind: u64;
        if is_alpha(c) {
            i += 1;
            while i < total_len && is_alnum(buf[i]) {
                i += 1;
            }
            kind = TOK_IDENT;
        } else if is_digit(c) {
            i += 1;
            while i < total_len && is_digit(buf[i]) {
                i += 1;
            }
            kind = TOK_NUM;
        } else if c == b'"' {
            i += 1;
            while i < total_len {
                let sc = buf[i];
                if sc == b'\\' && i + 1 < total_len {
                    i += 2;
                } else if sc == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            kind = TOK_STR;
        } else if c == b'/' && i + 1 < total_len && buf[i + 1] == b'/' {
            i += 2;
            while i < total_len && buf[i] != b'\n' {
                i += 1;
            }
            kind = TOK_COMM;
        } else if c == b'=' || c == b'!' || c == b'<' || c == b'>'
            || c == b'+' || c == b'-' || c == b'*' || c == b'/'
            || c == b'&' || c == b'|'
        {
            i += 1;
            if i < total_len {
                let n = buf[i];
                if n == b'='
                    || (c == b'-' && n == b'>')
                    || (c == b'&' && n == b'&')
                    || (c == b'|' && n == b'|')
                {
                    i += 1;
                }
            }
            kind = TOK_OP;
        } else {
            i += 1;
            kind = TOK_PUNCT;
        }

        let tlen = (i - start) as u64;
        tok_count += 1;
        hash = fnv_mix(hash, (kind << 16) | tlen);
    }

    println!("{} {}", tok_count, hash);
}
