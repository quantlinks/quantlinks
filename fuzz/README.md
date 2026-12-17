# Fuzz targets

Fuzz targets for `net-crypto` parsers and framing, built with
[`cargo-fuzz`](https://github.com/rust-fuzz/cargo-fuzz) (nightly toolchain).

```sh
cargo install cargo-fuzz
cargo +nightly fuzz run decode_objects
cargo +nightly fuzz run open_record
```

Corpus directories are `fuzz/corpus/<target>/`; crashes and artifacts are
written to `fuzz/artifacts/<target>/` and must be committed with a regression
test when fixed.
