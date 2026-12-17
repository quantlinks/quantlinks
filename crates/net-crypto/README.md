# net-crypto

CNSA 2.0 Suite v1 cryptography, identity primitives, and suite-tagged framing
for quantlinks.

## Suite v1

Strict CNSA 2.0, with no classical-only fallback:

| Role | Algorithm | Wire sizes |
| --- | --- | --- |
| KEM | ML-KEM-1024 (FIPS 203) | 1,568 B pk / 3,168 B sk / 1,568 B ct / 32 B secret |
| Signature | ML-DSA-87 (FIPS 204) | 2,592 B pk / 4,627 B sig / 32 B seed / 4,896 B expanded sk |
| AEAD | AES-256-GCM | 32 B key / 12 B nonce / 16 B tag |
| Hash | SHA-384, SHA-512 | 48 B, 64 B digests |
| KDF | HKDF-SHA384 | variable, max 12,240 B |

TLS integration (`tls::crypto_provider`) restricts rustls to
`TLS13_AES_256_GCM_SHA384` and the `SecP384r1MLKEM1024` hybrid group using
aws-lc-rs. No `ring` or native TLS provider is used.

## Provider boundary

All primitives are accessed through the object-safe `Provider` trait (or the
convenience functions wrapping `AwsLcProvider`). Only `src/provider.rs` imports
`aws_lc_rs`. Later phases add libcrux/RustCrypto providers and suite lifecycle
states behind the same trait; other crates must not import provider crates
directly (enforced by the `ast-grep` rules in `rules/`).

Secret key types (`KemSecretKey`, `SharedSecret`, `SigningKey`, `AeadKey`) wrap
`zeroize::Zeroizing` and have redacted `Debug` output.

## Suite-tagged encoding

`encoding::encode_tagged` / `decode_tagged` use a fixed 8-byte header:

```
suite_id: u16 BE | kind: u8 | flags: u8 (0) | payload_len: u32 BE | payload
```

Decoding rejects truncated headers, non-zero flags, unknown kinds, length
mismatches, trailing bytes, and payloads over 16 MiB.

Sealed records (`aead::seal_record` / `open_record`) use
`ObjectKind::SealedRecord` with payload `nonce || ciphertext || tag`. The AEAD
associated data binds the suite id and object kind in addition to caller AAD.

## Known-answer tests

`tests/kat.rs` verifies Suite v1 against curated NIST vectors in
`tests/data/vectors.rs`:

- ML-KEM-1024 keyGen and encapDecap vectors from NIST ACVP
  (`usnistgov/ACVP-Server`, `ML-KEM-keyGen-FIPS203` / `ML-KEM-encapDecap-FIPS203`,
  vsId 42, tcId 51 and tcId 51).
- ML-DSA-87 keyGen and sigGen vectors from `ML-DSA-keyGen-FIPS204` /
  `ML-DSA-sigGen-FIPS204` (vsId 42, tcId 51 and tcId 66; deterministic external
  pure, empty context).
- AES-256-GCM from the NIST GCM specification test case 16.
- SHA-384/SHA-512 FIPS 180-4 "abc" vectors, plus HKDF-SHA384 reference outputs.

The ML-DSA-87 signature generation API is randomized in the current aws-lc-rs
backend, so the sigGen vector is verified with `verify`, while key generation
is checked deterministically against the ACVP public key and round-trip
signatures are verified with freshly generated keys.

These vectors are documentation/conformance data published under CC BY 4.0.

## Fuzzing

`fuzz/` at the repository root contains cargo-fuzz targets for `decode_tagged`
and `open_record` (`cargo +nightly fuzz run decode_objects` /
`open_record`). Phase 24 wires continuous fuzzing; the targets are checked in
now so new parser code cannot land without a harness.

## Local checks

```sh
./scripts/lint.sh rust
./scripts/lint.sh deny
./scripts/lint.sh ast-grep
```
