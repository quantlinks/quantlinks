// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Provider parity KAT tests for secondary cryptographic backends.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::shadow_unrelated,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert against static KAT vectors"
)]

#[path = "data/vectors.rs"]
mod vectors;

use net_crypto::provider::Provider;
use net_crypto::{
    AwsLcProvider, Error, KemCiphertext, KemPublicKey, KemSecretKey, Signature, VerifyingKey,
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
    use core::fmt::Write as _;
    let mut output = String::new();
    for byte in bytes {
        write!(output, "{byte:02x}").unwrap();
    }
    output
}

fn check_kem_kat(provider: &dyn Provider) {
    let suite = net_crypto::Suite::V1;
    let public_key = KemPublicKey::from_bytes(&hex(vectors::ML_KEM_1024_ENCAP_EK)).unwrap();
    let secret_key = KemSecretKey::from_bytes(&hex(vectors::ML_KEM_1024_ENCAP_DK)).unwrap();
    let acvp_ciphertext = KemCiphertext::from_bytes(&hex(vectors::ML_KEM_1024_ENCAP_C)).unwrap();

    let acvp_secret = provider
        .kem_decapsulate(&suite, &secret_key, &acvp_ciphertext)
        .unwrap();
    assert_eq!(
        hex_string(acvp_secret.as_bytes()),
        vectors::ML_KEM_1024_ENCAP_K.to_lowercase()
    );

    let (ciphertext, shared) = provider.kem_encapsulate(&suite, &public_key).unwrap();
    assert_eq!(ciphertext.as_bytes().len(), 1568);
    let recovered = provider
        .kem_decapsulate(&suite, &secret_key, &ciphertext)
        .unwrap();
    assert_eq!(recovered.as_bytes(), shared.as_bytes());

    let generated = provider.kem_generate(&suite).unwrap();
    let (ct, generated_shared) = provider
        .kem_encapsulate(&suite, generated.public_key())
        .unwrap();
    let generated_recovered = provider
        .kem_decapsulate(&suite, generated.secret_key(), &ct)
        .unwrap();
    assert_eq!(generated_recovered.as_bytes(), generated_shared.as_bytes());

    let keygen_public = KemPublicKey::from_bytes(&hex(vectors::ML_KEM_1024_KEYGEN_EK)).unwrap();
    let keygen_secret = KemSecretKey::from_bytes(&hex(vectors::ML_KEM_1024_KEYGEN_DK)).unwrap();
    let (keygen_ct, keygen_shared) = provider.kem_encapsulate(&suite, &keygen_public).unwrap();
    let keygen_recovered = provider
        .kem_decapsulate(&suite, &keygen_secret, &keygen_ct)
        .unwrap();
    assert_eq!(keygen_recovered.as_bytes(), keygen_shared.as_bytes());
}

fn check_signature_kat(
    provider: &dyn Provider,
    supports_from_bytes: bool,
    deterministic_signing: bool,
) {
    let suite = net_crypto::Suite::V1;
    let seed = hex(vectors::ML_DSA_87_KEYGEN_SEED);
    let derived = provider.signature_from_seed(&suite, &seed).unwrap();
    assert_eq!(
        hex_string(derived.public_key().as_bytes()),
        vectors::ML_DSA_87_KEYGEN_PK.to_lowercase()
    );

    let message = hex(vectors::ML_DSA_87_SIGGEN_MESSAGE);
    let public_key = VerifyingKey::from_bytes(&hex(vectors::ML_DSA_87_SIGGEN_PK)).unwrap();
    let acvp_signature = Signature::from_bytes(&hex(vectors::ML_DSA_87_SIGGEN_SIGNATURE)).unwrap();
    provider
        .verify(&suite, &public_key, &message, &acvp_signature)
        .unwrap();

    let signature = provider
        .sign(&suite, derived.secret_key(), &message)
        .unwrap();
    provider
        .verify(&suite, derived.public_key(), &message, &signature)
        .unwrap();

    let mut tampered = message.clone();
    tampered[0] ^= 1;
    assert_eq!(
        provider.verify(&suite, derived.public_key(), &tampered, &signature),
        Err(Error::AuthenticationFailed)
    );

    if supports_from_bytes {
        let secret = provider
            .signature_from_bytes(&suite, &hex(vectors::ML_DSA_87_SIGGEN_SK))
            .unwrap();
        assert_eq!(
            hex_string(secret.public_key().as_bytes()),
            vectors::ML_DSA_87_SIGGEN_PK.to_lowercase()
        );
        let signature = provider
            .sign(&suite, secret.secret_key(), &message)
            .unwrap();
        provider
            .verify(&suite, secret.public_key(), &message, &signature)
            .unwrap();
        if deterministic_signing {
            assert_eq!(
                hex_string(signature.as_bytes()),
                vectors::ML_DSA_87_SIGGEN_SIGNATURE.to_lowercase()
            );
        }
    } else {
        assert!(matches!(
            provider.signature_from_bytes(&suite, &hex(vectors::ML_DSA_87_SIGGEN_SK)),
            Err(Error::UnsupportedOperation)
        ));
    }
}

#[test]
fn primary_provider_matches_parity_contract() {
    let provider = AwsLcProvider::new();
    check_kem_kat(&provider);
    check_signature_kat(&provider, true, false);
}

#[cfg(feature = "providers-libcrux")]
#[test]
fn libcrux_provider_matches_acvp_vectors() {
    let provider = net_crypto::LibcruxProvider::new();
    check_kem_kat(&provider);
    check_signature_kat(&provider, false, false);
}

#[cfg(feature = "providers-rustcrypto")]
#[test]
fn rustcrypto_provider_matches_acvp_vectors() {
    let provider = net_crypto::RustCryptoProvider::new();
    check_kem_kat(&provider);
    check_signature_kat(&provider, true, true);
}
