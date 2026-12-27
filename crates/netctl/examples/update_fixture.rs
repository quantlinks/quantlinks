// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic signed-update fixture generator for the system integration harness.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "developer integration fixture writes deterministic test keys/artifacts to a specified output directory"
)]

use std::path::PathBuf;
use std::process::ExitCode;

use net_crypto::{XmssSha256H10KeyPair, identity_from_seed};
use net_update::{
    ReleaseManifest, ReleaseTrustRoot, SignedReleaseManifest, StatefulScheme, StatefulSignature,
    UpdateChannel, sign_manifest_ml_dsa,
};

fn main() -> ExitCode {
    let Some(output_dir) = std::env::args().nth(1) else {
        eprintln!("Usage: update_fixture OUTPUT_DIR");
        return ExitCode::from(2);
    };
    let output = PathBuf::from(output_dir);
    if let Err(error) = run(&output) {
        eprintln!("update_fixture: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run(output: &PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(output).map_err(|error| error.to_string())?;
    let artifact = b"quantlinks system-integration signed update artifact\n".to_vec();
    std::fs::write(output.join("artifact.bin"), &artifact).map_err(|error| error.to_string())?;
    let digest = net_crypto::hash::sha384(&artifact)
        .map_err(|error| error.to_string())?
        .to_vec();
    let manifest = ReleaseManifest::new_full("v9.0.0", 9, UpdateChannel::Stable, digest, None)
        .map_err(|error| error.to_string())?;
    let ml = identity_from_seed(&[0x91_u8; 32]).map_err(|error| error.to_string())?;
    let mut xmss =
        XmssSha256H10KeyPair::from_seed(&[0x92_u8; 96]).map_err(|error| error.to_string())?;
    let payload = manifest
        .signing_bytes()
        .map_err(|error| error.to_string())?;
    let ml_signature = sign_manifest_ml_dsa(&manifest, &ml).map_err(|error| error.to_string())?;
    let stateful_signature = xmss
        .sign_detached(&payload)
        .map_err(|error| error.to_string())?;
    let signed = SignedReleaseManifest::new(
        manifest,
        ml_signature,
        StatefulSignature::new(StatefulScheme::XmssSha256H10, stateful_signature),
    );
    let manifest_json = serde_json::to_string_pretty(&signed).map_err(|error| error.to_string())?;
    std::fs::write(output.join("signed-manifest.json"), manifest_json)
        .map_err(|error| error.to_string())?;

    let root = ReleaseTrustRoot::new(
        ml.public_key().as_bytes().to_vec(),
        None,
        Some(xmss.verifying_key_bytes()),
    )
    .map_err(|error| error.to_string())?;
    let trust_root_json = serde_json::json!({
        "ml_dsa_public_key_hex": hex_encode(&root.ml_dsa_public_key),
        "lms_public_key_hex": null,
        "xmss_public_key_hex": hex_encode(&xmss.verifying_key_bytes()),
    });
    std::fs::write(
        output.join("trust-root.json"),
        serde_json::to_string_pretty(&trust_root_json).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}
