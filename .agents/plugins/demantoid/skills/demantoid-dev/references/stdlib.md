# Demantoid Standard Library Complete Reference (`std/` — 38 Modules)

All top-level symbols in `std/` are flat-imported via `import std.<name>`. Builtins available without import include `String`, `Str`, `StringBuf`, `Bytes`, `Array[T]`, `FixedArray[T, N]`, `Pool[T]`, `Handle[T]`, `File.*`, `Env.*`, `Clock.*`, `Math.*`, `Bits.*`, `Ffi.*`, `puts`, and `assert`.

---

## 1. Low-Level (`no_alloc`), Binary, Memory & C FFI

- **`std.prelude`** (`no_alloc`-clean, 12 Lean 4 theorems)
  - Traits: `Printable`, `Describable`, `Resettable`, `Equatable`, `Comparable`, `Hashable`, `Default`
  - Verified: `even?`, `odd?`, `positive?`, `negative?`, `zero?`, `nonzero?`, `between?`, `in_range?`, `divisible_by?`
  - Polymorphic: `print_printable(item: Printable)`
- **`std.bits`** (`no_alloc`, 15 Lean 4 theorems)
  - Ops: `bit_popcount`, `bit_clz`, `bit_ctz`, `bit_rotl32`/`rotr32`, `bit_rotl64`/`rotr64`, `bit_get?`, `bit_set`, `bit_clear`, `bit_toggle`, `bit_is_pow2?`, `bit_next_pow2`
  - Structs: `BitSet64`, `BitSet256` (stack-only `.set!`, `.clear!`, `.has?`, `.count`, `.empty?`, `.union`, `.intersect`)
  - Verified: `bits_align_down`, `bits_align_up`, `bits_align64_down`, `bits_align64_up`, `bits_div_ceil_u64`, `bits_saturating_add_u64`, `bits_saturating_sub_u64`, `bits_clamp_u64`
- **`std.endian`** (`no_alloc`, 8 Lean 4 theorems)
  - Verified: `endian_pack_be_u16`, `endian_pack_le_u16`, `endian_unpack_u16_hi`, `endian_unpack_u16_lo`, `endian_pack_be_u32`, `endian_pack_le_u32`
  - Swap & read: `endian_bswap16`/`32`/`64`, `endian_read_be_u16`/`le_u16`/`be_u32`/`le_u32`/`be_u64`/`le_u64`
  - Zero-copy cursor: `view struct ByteReader` (`.from_bytes`, `.remaining`, `.eof?`, `.skip!`, `.read_u8!`, `.read_be_u16!`, `.read_le_u16!`, `.read_be_u32!`, `.read_le_u32!`, `.read_be_u64!`, `.read_le_u64!`, `.read_bytes!`)
- **`std.checksum`** (`no_alloc`, 4 Lean 4 theorems)
  - Verified: `checksum_adler_step`, `checksum_fletcher_step`
  - Functions: `crc32_ieee`, `crc16_ccitt`, `adler32`, `fletcher16`, `xor_checksum`
- **`std.ringbuf`** (`no_alloc`, 4 Lean 4 theorems)
  - Verified: `ringbuf_next_idx`, `ringbuf_tail_idx`, `ringbuf_free_space`, `ringbuf_can_push?`
  - Structs: `RingBuf256`, `RingBuf64`, `RingBufI64` (`.new`, `.empty?`, `.full?`, `.size`, `.remaining`, `.push!`, `.pop_or_zero!`, `.peek_or_zero`, `.clear!`)
- **`std.bytes`** (zero-copy, 2 Lean 4 theorems)
  - Verified: `bytes_in_bounds?`, `bytes_slice_len`
  - Functions: `bytes_eq?`, `bytes_starts_with?`, `bytes_ends_with?`, `bytes_index_of`, `bytes_count`, `bytes_compare`, `bytes_hexdump`
- **`std.region`** (arenas, 14 Lean 4 theorems)
  - Verified: `region_align_down`, `region_align_up`, `region_pad_bytes`, `region_align8_up`, `region_align_page_up`, `region_kb`, `region_mb`
  - Formatting: `region_format_bytes`, `region_report`
- **`std.pool`** (pools, 3 Lean 4 theorems)
  - Structs: `GraphNode`, `PoolStats`
  - Verified: `pool_slot_valid?`, `pool_next_gen`, `pool_next_cap`
- **`std.ffi`** (C FFI)
  - Pointers & memory: `ffi_null`, `ffi_null?`, `ffi_from_cstr`, `ffi_cstr_len`, `ffi_alloc`, `ffi_free`
  - Safe `libc` wrappers: `ffi_c_strlen`, `ffi_c_atoi`, `ffi_c_abs`, `ffi_c_getpid`, `ffi_c_memcmp`

---

## 2. Systems, CLI, IO, Configs, Encoding, Crypto, PRNG & Time

- **`std.io`**: `read_text`, `write_text`, `append_text`, `remove_file`, `file_exists?`, `file_size`, `read_lines`, `write_lines`, `print_kv`, `warn_msg`, `error_msg`, `print_divider`
- **`std.path`**: `path_absolute?`, `path_relative?`, `path_join`, `path_join3`, `path_dirname`, `path_basename`, `path_extname`, `path_stem`, `path_with_ext`, `path_has_ext?`, `path_normalize`
- **`std.cli`**: `cli_env_get`, `cli_env_get_or`, `cli_env_has?`, `cli_raw_args`, `CliArgs`, `cli_parse` (`.has_flag?`, `.get_opt`, `.get_opt_or`, `.get_opt_i64`, `.positional_count`, `.positional`)
- **`std.conf`**: `conf_get`, `conf_has?`, `conf_get_or`, `conf_get_i64`, `conf_get_bool?`, `conf_sections`, `conf_keys`, `env_get`, `env_get_or`, `env_get_i64`, `env_get_bool?`, `ConfBuilder`
- **`std.toml`**: `toml_get_raw`, `toml_has?`, `toml_get_str`, `toml_get_str_or`, `toml_get_i64`, `toml_get_f64`, `toml_get_bool?`, `toml_tables`, `toml_keys`, `toml_get_array`, `TomlBuilder`
- **`std.yaml`**: `yaml_get_raw`, `yaml_get`, `yaml_get_or`, `yaml_has?`, `yaml_get_i64`, `yaml_get_f64`, `yaml_get_bool?`, `yaml_get_list`, `yaml_get_flow_list`, `YamlBuilder`
- **`std.encoding`** (6 Lean 4 theorems)
  - Verified: `hex_nibble_to_ascii`, `ascii_to_hex_nibble`, `base64_encoded_len`, `base64_decoded_max_len`
  - Functions: `hex_encode`, `hex_encode_lower`, `hex_valid?`, `hex_decode`, `base64_encode`, `base64_decode`, `base64url_encode`, `base64url_decode`
- **`std.crypto`** (2 Lean 4 theorems)
  - Verified: `crypto_sha256_padded_len`
  - Functions: `fnv1a_64`, `fnv1a_32`, `djb2_64`, `ct_eq?`, `sha256_hex`, `hmac_sha256_hex`
- **`std.rand`** (3 Lean 4 theorems)
  - Verified: `rand_range_span`, `rand_map_index`
  - Struct & helpers: `Rng` (`.seeded`, `.from_clock`, `.next_u64!`, `.next_i64_range!`, `.next_f64!`, `.next_bool!`, `.coin_flip!`), `rand_shuffle_i64!`, `uuid_v4!`
- **`std.time`** (9 Lean 4 theorems)
  - Verified: `time_secs_to_ms`, `time_mins_to_secs`, `time_hours_to_secs`, `time_ms_to_ns`, `time_is_leap_year?`, `time_days_in_month`
  - Structs & functions: `Duration`, `Stopwatch`, `DateTime`, `time_now_ms`, `time_now_secs`, `time_monotonic_ns`, `utc_from_unix`, `utc_to_unix`, `utc_format_iso8601`
- **`std.log`** (1 Lean 4 theorem): `LogLevel`, verified `log_should_emit?`, `log_level_code`, `log_level_name`, `Logger`
- **`std.semver`** (3 Lean 4 theorems): verified `semver_compare_triples`, `semver_caret_compatible?`; `SemVer`, `semver_parse`, `semver_format`, `semver_compare`, `semver_satisfies?`
- **`std.glob`**: `glob_match?`, `glob_filter`

---

## 3. Web, Ruby-Core, Collections, HTML/Markdown, JSON/URL/HTTP & TUI

- **`std.string`** (8 Lean 4 theorems)
  - Verified ASCII: `ascii_digit?`, `ascii_upper?`, `ascii_lower?`, `ascii_alpha?`, `ascii_alnum?`, `ascii_space?`, `ascii_to_lower`, `ascii_to_upper`
  - Ruby core: `first_word`, `after_char`, `before_char`, `repeat_str`, `pad_left_str`, `section_banner`, `count_char`, `str_split`, `str_split_char`, `str_lines`, `str_words`, `str_replace`, `str_replace_first`, `str_ljust`, `str_rjust`, `str_center`, `str_chomp`, `str_lstrip`, `str_rstrip`, `str_truncate`, `str_before_last`, `str_after_last`, `str_reverse`, `str_snake_case`, `str_kebab_case`, `str_camel_case`, `str_indent`
- **`std.map`** (3 Lean 4 theorems)
  - Verified: `map_next_cap`, `map_probe_slot`, `map_needs_grow?`
  - Structs: `StrMap`, `IntMap` (`.new`, `.with_capacity`, `.set!`, `.get`, `.get_or`, `.has?`, `.delete!`, `.size`, `.empty?`, `.keys`, `.values`, `.clear!`; `IntMap.inc!`)
- **`std.set`**: `StrSet`, `IntSet`, `strset_union`/`intersection`/`difference`/`subset?`, `intset_union`/`intersection`/`difference`/`subset?`
- **`std.range`** (6 Lean 4 theorems)
  - Verified: `range_len_excl`, `range_len_incl`, `range_contains_excl?`, `range_overlap_excl?`, `range_sum_incl`
  - Struct: `IntRange` (`.inclusive`, `.exclusive`, `.size`, `.empty?`, `.contains?`, `.clamp`, `.overlap?`, `.to_array`, `.sum`)
- **`std.json`**: `json_unescape`, `json_write_escaped!`, `json_escape`, `json_valid?`, `json_type`, `json_get_raw`, `json_has?`, `json_is_null?`, `json_get_str`/`str_or`/`i64`/`i64_or`/`f64`/`bool?`, `json_keys`, `json_path_raw`, `json_array_len`, `json_array_get`, `JsonBuilder`, `JsonArrayBuilder`
- **`std.url`** (1 Lean 4 theorem): verified `url_is_unreserved?`; `view struct UrlParts`, `url_parse`, `url_scheme`/`host`/`hostname`/`port`/`path`/`query`/`fragment`, `url_join`, `query_get`/`has?`/`get_decoded`, `url_encode`/`decode`, `QueryBuilder`
- **`std.http`** (7 Lean 4 theorems)
  - Verified: `http_status_class`, `http_status_info?`, `http_status_ok?`, `http_status_redirect?`, `http_status_client_error?`, `http_status_server_error?`
  - Helpers & types: `http_status_text`, `mime_from_ext`, `view struct HttpReqLine`, `http_parse_req_line`, `http_header_get`, `HttpHeaders`, `http_cookie_get`, `http_set_cookie`
- **`std.html`**: `html_write_escaped!`, `html_escape`, `html_unescape`, `HtmlBuilder`
- **`std.md`**: `md_write_inline_html!`, `md_inline_to_html`, `md_to_html`, `md_extract_title`, `md_count_headings`, `md_headings`, `MdBuilder`
- **`std.ansi`** (4 Lean 4 theorems): verified `progress_percent`, `progress_filled_cols`; `ansi_wrap`/`bold`/`dim`/`red`/`green`/`yellow`/`blue`/`magenta`/`cyan`/`strip`, `progress_bar`, `TableBuilder`

---

## 4. Data Science, Math, Statistics, Linear Algebra, Algorithms & CSV

- **`std.math`** (21 Lean 4 theorems)
  - Refined types: `NonZeroI64`, `NonNegI64`
  - Verified integer kernels: `abs_i64`, `min_i64`, `max_i64`, `clamp_i64`, `safe_div`, `sign_i64`, `div_ceil_i64`, `mod_euclid`, `midpoint_i64`, `saturating_add_i64`, `saturating_sub_i64`, `sum_range_fast`
  - Number theory: `gcd`, `lcm`, `pow_i64`, `isqrt`, `sum_range`, `math_factorial`, `math_binomial`, `math_is_prime?`
  - `Float64`: `math_pi`, `math_e`, `math_tau`, `sqrt_f64`, `cbrt_f64`, `sin_f64`, `cos_f64`, `tan_f64`, `atan2_f64`, `exp_f64`, `ln_f64`, `log2_f64`, `log10_f64`, `pow_f64`, `fmod_f64`, `floor_f64`, `ceil_f64`, `round_f64`, `abs_f64`, `min_f64`, `max_f64`, `clamp_f64`, `lerp_f64`, `approx_eq?`, `deg_to_rad`, `rad_to_deg`, `is_nan?`, `is_finite?`, `fmt_f64`
- **`std.array`**: `array_min_i64`/`max_i64`/`min_i64_or`/`max_i64_or`/`avg_f64`, `array_min_f64`/`max_f64`/`sum_f64`/`product_i64`, `array_index_i64`/`str`, `array_include_i64?`/`str?`, `array_take_i64`/`drop_i64`/`slice_i64`, `array_uniq_i64`/`str`, `array_concat_i64`, `array_reverse_copy_i64`, `array_fill_f64`, `array_linspace`, `range_array`, `join_i64`, `join_strings`, `join_f64`
- **`std.csv`**: `csv_rows`, `csv_row_count`, `csv_parse_row`, `csv_parse_row_with`, `csv_cell`, `csv_get_by_header`, `csv_headers`, `csv_column_str`, `csv_column_f64`, `csv_column_i64`, `csv_write_quoted!`, `csv_quote`, `csv_join_row`, `csv_join_row_with`, `CsvBuilder`
- **`std.algo`** (4 Lean 4 theorems)
  - Verified: `bsearch_midpoint`, `bsearch_window_len`, `algo_swap_sum_preserved`
  - Sorting & searching: `sort_i64!`, `sort_f64!`, `sort_str!`, `sorted_i64?`, `sorted_f64?`, `sorted_str?`, `bsearch_i64`, `lower_bound_i64`, `upper_bound_i64`, `dedup_sorted_i64!`, `prefix_sum_i64`, `prefix_sum_f64`, `kth_smallest_f64`, `kadane_max_subarray`, `levenshtein_dist`
- **`std.stats`** (5 Lean 4 theorems)
  - Verified: `stat_histogram_bucket`, `stat_moving_avg_len`, `stat_percentile_rank`
  - Structs: `WelfordStats`, `Summary5`, `LinearFit`
  - Functions: `stat_mean`, `stat_variance`, `stat_sample_variance`, `stat_stddev`, `stat_sample_stddev`, `stat_quantile`, `stat_median`, `stat_iqr`, `stat_summary`, `stat_covariance`, `stat_pearson_corr`, `stat_linear_regression`, `stat_z_scores`, `stat_min_max_scale`, `stat_moving_avg`, `stat_ema`, `stat_histogram`
- **`std.linalg`** (7 Lean 4 theorems)
  - Verified: `mat_index`, `mat_transpose_index`, `mat_total_elems`, `mat_can_mul?`
  - Vectors & ML: `vec_zeros`, `vec_dot`, `vec_norm_l1`, `vec_norm_l2`, `vec_normalize`, `vec_add`, `vec_sub`, `vec_scale`, `vec_cosine_sim`, `vec_euclidean_dist`, `vec_argmax`, `vec_argmin`, `ml_sigmoid`, `ml_relu`, `vec_softmax`
  - Matrix: `Matrix` (`.zeros`, `.identity`, `.from_data`, `.at`, `.set!`, `.transpose`, `.trace`, `.frobenius_norm`), `mat_add`, `mat_scale`, `mat_vec_mul`, `matmul`, `mat_det_2x2`, `mat_det_3x3`
