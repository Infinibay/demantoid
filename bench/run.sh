#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BUILD_DIR="$SCRIPT_DIR/build"
mkdir -p "$BUILD_DIR"

CC="${CC:-clang}"
RUSTC="${RUSTC:-rustc}"
if [[ -n "${DM:-}" ]]; then
  :
elif [[ -x "$ROOT_DIR/target/release/dm" && -x "$ROOT_DIR/target/debug/dm" ]]; then
  if [[ "$ROOT_DIR/target/debug/dm" -nt "$ROOT_DIR/target/release/dm" ]]; then
    DM="$ROOT_DIR/target/debug/dm"
  else
    DM="$ROOT_DIR/target/release/dm"
  fi
elif [[ -x "$ROOT_DIR/target/release/dm" ]]; then
  DM="$ROOT_DIR/target/release/dm"
elif [[ -x "$ROOT_DIR/target/debug/dm" ]]; then
  DM="$ROOT_DIR/target/debug/dm"
elif command -v dm >/dev/null 2>&1; then
  DM="$(command -v dm)"
else
  echo "Error: dm compiler not found (build with cargo build --release first)" >&2
  exit 1
fi

RUNS="${RUNS:-3}"

ALL_BENCHES=(
  nbody
  spectral_norm
  fannkuch
  mandelbrot
  fasta
  binary_trees
  sieve
  matmul
  base64
  brainfuck
  quicksort
  sha256
  raytrace_vec3
  ast_eval
  ackermann_fib
  particle_soa_aos
  state_machine
  str_search
  csv_parse
  hashmap_open
  dijkstra
  mergesort
  crc32_bitops
  int128_math
  rle_lz_compress
  fft_radix2
  conv2d_blur
)

if [[ $# -gt 0 ]]; then
  BENCHES=("$@")
else
  BENCHES=("${ALL_BENCHES[@]}")
fi

echo "=== Demantoid vs Rust vs C Benchmark Suite ==="
echo "C compiler : $($CC --version | head -n1)"
echo "Rust       : $($RUSTC --version)"
echo "Demantoid  : $($DM --version)"
echo "Flags      : C (-O3), Rust (-C opt-level=3), Demantoid (-O3)"
echo "Runs/bench : $RUNS (median, +1 warmup)"
echo ""

# Compile all selected benchmarks
for b in "${BENCHES[@]}"; do
  dir="$SCRIPT_DIR/$b"
  $CC -O3 "$dir/$b.c" -lm -o "$BUILD_DIR/${b}_c"
  $RUSTC -C opt-level=3 "$dir/$b.rs" -o "$BUILD_DIR/${b}_rs"
  $DM build -O3 "$dir/$b.dm" -o "$BUILD_DIR/${b}_dm" >/dev/null
done

python3 - "$BUILD_DIR" "$RUNS" "${BENCHES[@]}" <<'PY'
import statistics
import subprocess
import sys
import time

build_dir = sys.argv[1]
runs = int(sys.argv[2])
benches = sys.argv[3:]

def measure(bin_path):
    # Warmup + capture output
    proc = subprocess.run([bin_path], capture_output=True, text=True, check=True)
    out = proc.stdout.strip()
    times = []
    for _ in range(runs):
        t0 = time.perf_counter()
        subprocess.run([bin_path], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
        t1 = time.perf_counter()
        times.append((t1 - t0) * 1000.0)
    return statistics.median(times), out

print(f"| {'Benchmark':<16} | {'C (ms)':>9} | {'Rust (ms)':>9} | {'Demantoid (ms)':>14} | {'DM / C':>7} | {'DM / Rust':>9} | {'Verify':<6} |")
print(f"|:{'-'*16}-|{'-'*10}:|{'-'*10}:|{'-'*15}:|{'-'*8}:|{'-'*10}:|:{'-'*6}-|")

ratios_c = []
ratios_rs = []
all_ok = True

for b in benches:
    c_ms, c_out = measure(f"{build_dir}/{b}_c")
    rs_ms, rs_out = measure(f"{build_dir}/{b}_rs")
    dm_ms, dm_out = measure(f"{build_dir}/{b}_dm")

    ok = (c_out == rs_out == dm_out)
    status = "PASS" if ok else "FAIL"
    if not ok:
        all_ok = False
        sys.stderr.write(f"\nMISMATCH in {b}:\n  C   : {c_out!r}\n  Rust: {rs_out!r}\n  DM  : {dm_out!r}\n")

    rc = dm_ms / c_ms if c_ms > 0 else 0.0
    rr = dm_ms / rs_ms if rs_ms > 0 else 0.0
    ratios_c.append(rc)
    ratios_rs.append(rr)
    print(f"| {b:<16} | {c_ms:9.2f} | {rs_ms:9.2f} | {dm_ms:14.2f} | {rc:6.2f}x | {rr:8.2f}x | {status:<6} |")

if ratios_c:
    import math
    gm_c = math.exp(sum(math.log(x) for x in ratios_c) / len(ratios_c))
    gm_rs = math.exp(sum(math.log(x) for x in ratios_rs) / len(ratios_rs))
    print(f"\nGeometric mean: Demantoid/C = {gm_c:.2f}x, Demantoid/Rust = {gm_rs:.2f}x")

if not all_ok:
    sys.exit(1)
PY
