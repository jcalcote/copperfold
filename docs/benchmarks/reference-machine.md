# Native project save benchmark, 2026-11-28

Run with `cargo run -p eda-engine --example bench_save -- 50000` or replace the count with `500000`. The example creates a power and I/O project with an additional net and the specified number of two-vertex PCB tracks, saves it to a temporary directory, reopens it, verifies the track count, saves it again without edits, checks byte stability, and removes the directory.

Environment: Linux 7.2 x86_64, Intel Core i9-12900K, Rust 1.98.0, Samsung 990 PRO NVMe, Btrfs with zstd:1 compression. Each row is one run on the local filesystem; the kernel page cache was not cleared. The save path calls `sync_all` on the save-intent and replacement file, then syncs the containing directory on Unix. Timings are observations, not latency guarantees.

| Cargo profile | Tracks | PCB bytes | First Save All | Load | No-edit Save All | Rewritten PCB bytes |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Development | 50,000 | 5,926,912 | 0.611 s | 0.294 s | 0.317 s | None |
| Development | 500,000 | 59,080,704 | 5.882 s | 2.996 s | 3.209 s | None |
| Release | 50,000 | 5,926,912 | 0.055 s | 0.023 s | 0.042 s | None |
| Release | 500,000 | 59,080,704 | 0.712 s | 0.258 s | 0.452 s | None |

The benchmark covers many track records and intact file hashes, but few components and no routed-board DRC. It does not measure the desktop rendering, project session transfer, mixed-object edits, cold storage, Windows, or macOS. The no-edit Save All path initially took roughly five seconds at 50,000 tracks because optional-record preservation searched generated records linearly for every old record. Indexing those records by persistent ID removed that quadratic work. The 500,000-object save target remains provisional until mixed-object and platform measurements are complete.

## Gate 6 mixed-object Save All, 2026-12-01

The release benchmark timed a changed Save All on the project filesystem on a Samsung 990 PRO NVMe SSD, Btrfs with zstd:1 compression, Fedora 44, Linux 7.2.8, Core i9-12900K, 62.5 GiB usable RAM and Rust 1.98.0. This run explicitly used a directory under `target/`. The host's default temporary filesystem is memory-backed. The earlier track-only results should not be used as disk baselines without confirming their temporary-directory mount.

Each group contains two footprint pads, six two-vertex track segments, one via and one overlay line. Components, nets, schematic instances, board outline and library definitions add records beyond the counted primitives. Overlay lines use the native graphic encoding and exercise opaque-record preservation. The benchmark changes a track width and a schematic value, advances both document revisions and times the full Save All call, including serialization, archive, replacement, file and directory flushes and intent retirement. It reopens the project, checks the typed model and every graphic record, and verifies PCB byte stability after a no-edit save.

| Count | Initial file cache | PCB bytes | Changed Save All, three trials (s) | Median reopen (s) | Median no-edit Save All (s) |
| ---: | --- | ---: | --- | ---: | ---: |
| 50,000 | Warm | 6,815,744 | 0.214, 0.204, 0.199 | 0.029 | 0.043 |
| 50,000 | Evicted | 6,815,744 | 0.208, 0.206, 0.212 | 0.029 | 0.043 |
| 500,000 | Warm | 67,977,216 | 1.338, 1.804, 1.370 | 0.322 | 0.468 |
| 500,000 | Evicted | 67,977,216 | 1.350, 1.495, 1.682 | 0.340 | 0.490 |

All six 500,000-primitive trials met the five-second local save target. Eviction used file-scoped `fadvise DONTNEED` and checked zero resident bytes across all six native files using `fincore` immediately before timing. The edited model remained in memory. Reopen and no-edit timings followed the save with a warm cache. SSD controller caches, desktop rendering and session snapshot transfer were outside this measurement.

To repeat, create a working directory on the volume under test and run the following commands from the repository root. Repeat with `50000` for the smaller workload. The optional cold mode requires Linux util-linux `fadvise` and `fincore`. Each invocation creates and removes its own project subdirectory.

```sh
mkdir -p target/gate6-bench
cargo build --release --locked -p eda-engine --example bench_mixed_save
target/release/examples/bench_mixed_save 500000 target/gate6-bench
target/release/examples/bench_mixed_save 500000 target/gate6-bench --cold
```

## Repeating the 0.15 mixed workload · 2026-12-27

Use the release build and invocation above with a positive multiple of ten and an existing disk directory. The example resolves the directory before creating a disposable child. For [M2](../specs/015-m02.md), run each size three times per cache condition. Record compiler, profile, host, volume and invocation. For example, on Linux, use a fresh log directory for each series and capture the process peak RSS in KiB separately from stderr.

```sh
root=target/gate6-bench
logs=$(mktemp -d "$root/logs-XXXXXXXX") || exit 1
rustc -Vv
uname -a
lscpu
findmnt -T "$root"
for count in 50000 500000; do
  for mode in warm cold; do
    for n in 1 2 3; do
      log="$logs/$count-$mode-$n"
      set --
      if [ "$mode" = cold ]; then set -- --cold; fi
      /usr/bin/time -f '%e %M' -o "$log.time" \
        target/release/examples/bench_mixed_save "$count" "$root" "$@" \
        >"$log.out" 2>"$log.err" || exit 1
      if [ -s "$log.err" ]; then cat "$log.err" >&2; exit 1; fi
    done
  done
done
```

Reject failed runs and any history warning. Report individual observations and medians. Each successful line gives measured additions relative to Power IO. Sum top and bottom tracks, pads, vias and graphics for `count`. Components, nets and schematic instances are extra.

- `initial_save_ms` times the first typed Save All. Fixture generation and subsequent injection of opaque graphics are outside this interval. `initial_load_ms` includes loading the prepared native project.
- `save_ms` covers changed Save All with PCB and schematic edits. Only this call gets file-specific eviction and a zero-residency check in cold mode. `reopen_ms` follows immediately. `pcb_bytes` describes that saved board.
- `noedit_ms` covers the next Save All without edits. `pcb_save_ms` times a second width edit saved with PCB-only scope. `pcb_reopen_ms` measures its fresh load.

Timing excludes edits and verification. Complete typed comparisons, graphic checks, retained-version checks and native byte comparisons contribute to process memory and elapsed time. These checks and the extra selective save extend the earlier Gate 6 series. Treat process totals separately from native call times.
