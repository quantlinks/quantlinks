// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Known-answer, round-trip, and negative tests for `net-crypto`.
#![allow(
    clippy::arbitrary_source_item_ordering,
    reason = "vectors and tests are grouped for readability"
)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert against static KAT vectors"
)]

#[path = "data/vectors.rs"]
mod vectors;

use core::fmt::Write as _;
use net_crypto::encoding::{ObjectKind, decode_tagged, encode_tagged};
use net_crypto::hash::{hkdf_sha384, sha384, sha512};
use net_crypto::identity::{generate_identity, identity_from_seed, sign, verify};
use net_crypto::provider::Provider;
use net_crypto::{
    AeadKey, AwsLcProvider, CiphertextWithTag, Error, HashAlgorithm, KemCiphertext, KemPublicKey,
    KemSecretKey, Nonce, Signature, SigningKey, Suite, SuiteId, SuitePolicy, SuiteRegistry,
    VerifyingKey, open_record, seal_record,
};

fn hex(input: &str) -> Vec<u8> {
    input
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let text = core::str::from_utf8(pair.as_slice()).unwrap();
            u8::from_str_radix(text, 16).unwrap()
        })
        .collect()
}

fn hex_string(bytes: &[u8]) -> String {
    let mut output = String::new();
    for byte in bytes {
        write!(output, "{byte:02x}").unwrap();
    }
    output
}

#[test]
fn suite_v1_is_strict_cnsa_2_0() {
    assert_eq!(Suite::V1.id(), SuiteId::V1);
    assert_eq!(Suite::V1.name(), "cnsa2.0-suite-v1");
    assert_eq!(
        Suite::V1.kem().public_key_len(),
        vectors::ML_KEM_1024_KEYGEN_EK.len() / 2
    );
    assert_eq!(
        Suite::V1.signature().public_key_len(),
        vectors::ML_DSA_87_KEYGEN_PK.len() / 2
    );
    assert_eq!(
        Suite::V1.signature().signature_len(),
        vectors::ML_DSA_87_SIGGEN_SIGNATURE.len() / 2
    );
    assert_eq!(
        Suite::V1.aead().key_len(),
        vectors::AES_256_GCM_KEY.len() / 2
    );
    assert_eq!(Suite::V1.aead().nonce_len(), 12);
    assert_eq!(Suite::V1.aead().tag_len(), 16);
    assert_eq!(Suite::V1.hash().digest_len(), 48);
}

#[test]
fn suite_registry_policy_selection_fails_closed() {
    let registry = SuiteRegistry::new();
    let policy = SuitePolicy::new(SuiteId::V1, vec![SuiteId::V1]);
    let selected = registry
        .select(&[SuiteId::V1], &policy)
        .expect("suite v1 must be selectable");
    assert_eq!(selected.id(), SuiteId::V1);

    let floor_above = SuitePolicy::new(SuiteId::from_u16(2), vec![]);
    assert_eq!(
        registry.select(&[SuiteId::V1], &floor_above),
        Err(Error::NoCommonSuite)
    );

    let restricted = SuitePolicy::new(SuiteId::V1, vec![SuiteId::from_u16(9)]);
    assert_eq!(
        registry.select(&[SuiteId::V1], &restricted),
        Err(Error::NoCommonSuite)
    );
    assert!(registry.get(SuiteId::from_u16(0)).is_none());
}

#[test]
fn ml_kem_1024_matches_acvp_vectors() {
    let provider = AwsLcProvider::new();
    let suite = Suite::V1;

    let public_key = KemPublicKey::from_bytes(&hex(vectors::ML_KEM_1024_ENCAP_EK)).unwrap();
    let secret_key = KemSecretKey::from_bytes(&hex(vectors::ML_KEM_1024_ENCAP_DK)).unwrap();

    let (ciphertext, shared) = provider.kem_encapsulate(&suite, &public_key).unwrap();
    assert_eq!(ciphertext.as_bytes().len(), 1568);
    assert_eq!(shared.as_bytes().len(), 32);
    let recovered = provider
        .kem_decapsulate(&suite, &secret_key, &ciphertext)
        .unwrap();
    assert_eq!(recovered.as_bytes(), shared.as_bytes());

    let acvp_ciphertext = KemCiphertext::from_bytes(&hex(vectors::ML_KEM_1024_ENCAP_C)).unwrap();
    let acvp_secret = provider
        .kem_decapsulate(&suite, &secret_key, &acvp_ciphertext)
        .unwrap();
    assert_eq!(
        hex_string(acvp_secret.as_bytes()),
        vectors::ML_KEM_1024_ENCAP_K.to_lowercase()
    );

    let keygen_public = KemPublicKey::from_bytes(&hex(vectors::ML_KEM_1024_KEYGEN_EK)).unwrap();
    let keygen_secret = KemSecretKey::from_bytes(&hex(vectors::ML_KEM_1024_KEYGEN_DK)).unwrap();
    let (keygen_ct, keygen_shared) = provider.kem_encapsulate(&suite, &keygen_public).unwrap();
    let keygen_recovered = provider
        .kem_decapsulate(&suite, &keygen_secret, &keygen_ct)
        .unwrap();
    assert_eq!(keygen_recovered.as_bytes(), keygen_shared.as_bytes());

    let generated = provider.kem_generate(&suite).unwrap();
    let (ct, generated_shared) = provider
        .kem_encapsulate(&suite, generated.public_key())
        .unwrap();
    let generated_recovered = provider
        .kem_decapsulate(&suite, generated.secret_key(), &ct)
        .unwrap();
    assert_eq!(generated_recovered.as_bytes(), generated_shared.as_bytes());
    assert_eq!(generated.public_key().as_bytes().len(), 1568);
    assert_eq!(generated.secret_key().as_bytes().len(), 3168);

    let mut tampered = acvp_ciphertext.as_bytes().to_vec();
    tampered[0] ^= 1;
    let tampered_ciphertext = KemCiphertext::from_bytes(&tampered).unwrap();
    let rejected = provider
        .kem_decapsulate(&suite, &secret_key, &tampered_ciphertext)
        .unwrap();
    assert_ne!(
        hex_string(rejected.as_bytes()),
        vectors::ML_KEM_1024_ENCAP_K.to_lowercase()
    );

    assert!(matches!(
        KemPublicKey::from_bytes(&[0_u8; 4]),
        Err(Error::InvalidKeyLength { expected: 1568, .. })
    ));
    assert!(matches!(
        KemCiphertext::from_bytes(&[0_u8; 4]),
        Err(Error::InvalidKeyLength { expected: 1568, .. })
    ));
}

#[test]
fn ml_dsa_87_matches_acvp_keygen_and_siggen_vectors() {
    let provider = AwsLcProvider::new();
    let suite = Suite::V1;

    let seed = hex(vectors::ML_DSA_87_KEYGEN_SEED);
    let derived = identity_from_seed(&seed).unwrap();
    assert_eq!(
        hex_string(derived.public_key().as_bytes()),
        vectors::ML_DSA_87_KEYGEN_PK.to_lowercase()
    );

    let acvp_secret = SigningKey::from_bytes(&hex(vectors::ML_DSA_87_SIGGEN_SK)).unwrap();
    let acvp_keypair = provider
        .signature_from_bytes(&suite, &hex(vectors::ML_DSA_87_SIGGEN_SK))
        .unwrap();
    assert_eq!(
        hex_string(acvp_keypair.public_key().as_bytes()),
        vectors::ML_DSA_87_SIGGEN_PK.to_lowercase()
    );

    let message = hex(vectors::ML_DSA_87_SIGGEN_MESSAGE);
    let public_key = VerifyingKey::from_bytes(&hex(vectors::ML_DSA_87_SIGGEN_PK)).unwrap();
    let acvp_signature = Signature::from_bytes(&hex(vectors::ML_DSA_87_SIGGEN_SIGNATURE)).unwrap();
    verify(&public_key, &message, &acvp_signature).unwrap();

    let signature = sign(&acvp_secret, &message).unwrap();
    verify(&public_key, &message, &signature).unwrap();

    let mut tampered_message = message.clone();
    tampered_message[0] ^= 1;
    assert_eq!(
        verify(&public_key, &tampered_message, &signature),
        Err(Error::AuthenticationFailed)
    );

    let mut tampered_signature = signature.as_bytes().to_vec();
    tampered_signature[0] ^= 1;
    let bad_signature = Signature::from_bytes(&tampered_signature).unwrap();
    assert_eq!(
        verify(&public_key, &message, &bad_signature),
        Err(Error::AuthenticationFailed)
    );

    let generated = generate_identity().unwrap();
    let generated_signature = sign(generated.secret_key(), b"quantlinks").unwrap();
    verify(generated.public_key(), b"quantlinks", &generated_signature).unwrap();

    assert!(matches!(
        VerifyingKey::from_bytes(&[0_u8; 3]),
        Err(Error::InvalidKeyLength { expected: 2592, .. })
    ));
    assert!(matches!(
        Signature::from_bytes(&[0_u8; 3]),
        Err(Error::InvalidSignatureLength { expected: 4627, .. })
    ));
    assert!(matches!(
        identity_from_seed(&[0_u8; 4]),
        Err(Error::InvalidSeedLength { expected: 32, .. })
    ));
    assert!(matches!(
        provider.signature_from_bytes(&suite, &[0_u8; 8]),
        Err(Error::KeyRejected)
    ));
}

#[test]
fn aes_256_gcm_matches_nist_vector_and_record_framing() {
    let provider = AwsLcProvider::new();
    let suite = Suite::V1;
    let key = AeadKey::from_bytes(&hex(vectors::AES_256_GCM_KEY)).unwrap();
    let nonce = Nonce::from_bytes(&hex(vectors::AES_256_GCM_IV)).unwrap();
    let aad = hex(vectors::AES_256_GCM_AAD);
    let plaintext = hex(vectors::AES_256_GCM_PT);

    let raw = provider
        .aead_seal(&suite, &key, &nonce, &aad, &plaintext)
        .unwrap();
    let mut expected_raw = hex(vectors::AES_256_GCM_CT);
    expected_raw.extend_from_slice(&hex(vectors::AES_256_GCM_TAG));
    assert_eq!(hex_string(raw.as_bytes()), hex_string(&expected_raw));

    let sealed = seal_record(&provider, &suite, &key, &nonce, &aad, &plaintext).unwrap();
    let object = decode_tagged(&sealed).unwrap();
    assert_eq!(object.suite(), SuiteId::V1);
    assert_eq!(object.kind(), ObjectKind::SealedRecord);
    assert_eq!(
        hex_string(object.payload().get(..12).unwrap()),
        vectors::AES_256_GCM_IV
    );
    assert_eq!(object.payload().len(), 12 + 60 + 16);
    assert_eq!(
        hex_string(object.payload().get(12..72).unwrap()),
        vectors::AES_256_GCM_CT
    );

    let opened = open_record(&provider, &suite, &key, &aad, &sealed).unwrap();
    assert_eq!(opened.as_slice(), plaintext.as_slice());

    let mut bad_aad = aad.clone();
    bad_aad[0] ^= 1;
    assert_eq!(
        open_record(&provider, &suite, &key, &bad_aad, &sealed),
        Err(Error::AuthenticationFailed)
    );

    let mut tampered = sealed.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 1;
    assert_eq!(
        open_record(&provider, &suite, &key, &aad, &tampered),
        Err(Error::AuthenticationFailed)
    );

    let mut wrong_suite = sealed.clone();
    wrong_suite[1] = 2;
    assert_eq!(
        open_record(&provider, &suite, &key, &aad, &wrong_suite),
        Err(Error::UnsupportedSuite(2))
    );

    let empty = seal_record(&provider, &suite, &key, &nonce, b"", b"").unwrap();
    assert!(
        open_record(&provider, &suite, &key, b"", &empty)
            .unwrap()
            .is_empty()
    );

    assert!(matches!(
        AeadKey::from_bytes(&[0_u8; 31]),
        Err(Error::InvalidKeyLength { expected: 32, .. })
    ));
    assert!(matches!(
        Nonce::from_bytes(&[0_u8; 11]),
        Err(Error::InvalidNonceLength { expected: 12, .. })
    ));
    assert!(matches!(
        CiphertextWithTag::from_bytes(&[0_u8; 15]),
        Err(Error::InvalidCiphertextLength { minimum: 16, .. })
    ));
}

#[test]
fn hashes_match_fips_vectors_and_hkdf_matches_reference() {
    let provider = AwsLcProvider::new();
    let sha384_input = hex(vectors::SHA_384_ABC);
    let sha512_input = hex(vectors::SHA_512_ABC);

    assert_eq!(
        hex_string(&sha384(&sha384_input).unwrap()),
        vectors::SHA_384_ABC_DIGEST
    );
    assert_eq!(
        hex_string(&sha512(&sha512_input).unwrap()),
        vectors::SHA_512_ABC_DIGEST
    );
    assert_eq!(
        hex_string(&provider.hash(HashAlgorithm::Sha384, &sha384_input).unwrap()),
        vectors::SHA_384_ABC_DIGEST
    );
    assert_eq!(
        hex_string(&provider.hash(HashAlgorithm::Sha512, &sha512_input).unwrap()),
        vectors::SHA_512_ABC_DIGEST
    );

    let salt1 = sha384(b"quantlinks-kat-salt").unwrap();
    let derived = hkdf_sha384(&salt1, b"input key material", b"context", 64).unwrap();
    assert_eq!(
        hex_string(&derived),
        "e015dc9e86662064790164de7af854b9499518c48661340d5b12239e338de8c015dc1a9ac01e6c14524804b127a35282ff3142506abe3889817ac9987610395b"
    );
    let salt2 = sha384(b"quantlinks-kat-salt-2").unwrap();
    let derived2 = hkdf_sha384(&salt2, &salt2[..22], b"", 42).unwrap();
    assert_eq!(
        hex_string(&derived2),
        "c718ed3b59c5ca35b39fa5f4ec8fcad7d9de769349c79ac1ef5d156f3b2e4d14e42e95ac6c26ec1205e9"
    );
    assert_eq!(
        hkdf_sha384(&salt1, b"ikm", b"", 12_241).unwrap_err(),
        Error::HkdfOutputTooLong {
            requested: 12_241,
            maximum: 12_240
        }
    );
}

#[test]
fn tagged_encoding_and_secret_debug_are_safe() {
    let payload = b"public bytes";
    let encoded = encode_tagged(SuiteId::V1, ObjectKind::VerifyingKey, payload).unwrap();
    let decoded = decode_tagged(&encoded).unwrap();
    assert_eq!(decoded.suite(), SuiteId::V1);
    assert_eq!(decoded.kind(), ObjectKind::VerifyingKey);
    assert_eq!(decoded.payload(), payload);

    assert!(matches!(
        decode_tagged(&[]),
        Err(Error::InvalidEncoding("truncated header"))
    ));
    let mut bad_flags = encoded.clone();
    bad_flags[3] = 1;
    assert!(matches!(
        decode_tagged(&bad_flags),
        Err(Error::InvalidEncoding("non-zero reserved flags"))
    ));
    let unknown = encode_tagged(SuiteId::V1, ObjectKind::Signature, payload).unwrap();
    let mut unknown_kind = unknown;
    unknown_kind[2] = 99;
    assert_eq!(
        decode_tagged(&unknown_kind),
        Err(Error::UnknownObjectKind(99))
    );

    let mut trailing = encoded.clone();
    trailing.push(0);
    assert!(matches!(
        decode_tagged(&trailing),
        Err(Error::InvalidEncoding(_))
    ));

    let oversized = encode_tagged(SuiteId::V1, ObjectKind::Signature, &[0_u8; 8]).unwrap();
    let mut declared_too_large = oversized;
    declared_too_large[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(matches!(
        decode_tagged(&declared_too_large),
        Err(Error::PayloadTooLarge { .. })
    ));

    let keypair = generate_identity().unwrap();
    let debug = format!("{:?}", keypair.secret_key());
    assert_eq!(debug, "SigningKey([redacted])");
    let kem = AwsLcProvider::new().kem_generate(&Suite::V1).unwrap();
    assert_eq!(
        format!("{:?}", kem.secret_key()),
        "KemSecretKey([redacted])"
    );
    let key = AeadKey::from_bytes(&[1_u8; 32]).unwrap();
    assert_eq!(format!("{key:?}"), "AeadKey([redacted])");
}

#[test]
fn tls_provider_is_restricted_to_suite_v1_algorithms() {
    let provider = net_crypto::tls::crypto_provider().unwrap();
    let default = rustls::crypto::aws_lc_rs::default_provider();
    assert!(default.cipher_suites.len() > 1);
    assert!(default.kx_groups.len() > 1);
    assert_eq!(provider.cipher_suites.len(), 2);
    assert_eq!(provider.kx_groups.len(), 1);
    assert_eq!(
        provider
            .cipher_suites
            .first()
            .map(rustls::SupportedCipherSuite::suite),
        Some(rustls::CipherSuite::TLS13_AES_256_GCM_SHA384)
    );
    assert_eq!(
        provider
            .cipher_suites
            .get(1)
            .map(rustls::SupportedCipherSuite::suite),
        Some(rustls::CipherSuite::TLS13_AES_128_GCM_SHA256)
    );
    assert_eq!(
        provider.kx_groups.first().map(|group| group.name()),
        Some(rustls::NamedGroup::secp384r1MLKEM1024)
    );
    for suite in &default.cipher_suites {
        let id = suite.suite();
        if id != rustls::CipherSuite::TLS13_AES_256_GCM_SHA384
            && id != rustls::CipherSuite::TLS13_AES_128_GCM_SHA256
        {
            assert!(
                provider
                    .cipher_suites
                    .iter()
                    .all(|pinned| pinned.suite() != id)
            );
        }
    }
    for group in &default.kx_groups {
        if group.name() != rustls::NamedGroup::secp384r1MLKEM1024 {
            assert!(
                provider
                    .kx_groups
                    .iter()
                    .all(|pinned| pinned.name() != group.name())
            );
        }
    }
}
