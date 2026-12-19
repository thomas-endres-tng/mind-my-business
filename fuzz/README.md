# Parser fuzzing

Fuzzes `mindmap_format::parse_bytes` with libFuzzer. Requires a nightly toolchain
and [`cargo-fuzz`](https://github.com/rust-fuzz/cargo-fuzz):

```sh
cargo install cargo-fuzz --locked
mkdir -p fuzz/corpus/parse_map
cargo +nightly fuzz run parse_map fuzz/corpus/parse_map fixtures/maps -- -max_total_time=600
```

The committed fixture maps seed the corpus. Crashes are written to
`fuzz/artifacts/parse_map/`; add a minimized reproducer as a regression test in
`crates/mindmap-format`. CI runs this weekly (`.github/workflows/fuzz.yml`).
