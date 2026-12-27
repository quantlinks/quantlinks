// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Offline policy bundle signing and verification helper.
//!
//! This tool never contacts a running daemon or opens network sockets. It
//! signs deployment `PolicyBundle` JSON with a local ML-DSA-87 seed file (or
//! references a built-in reference bundle) and verifies signed bundles.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::missing_docs_in_private_items,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::manual_is_multiple_of,
    clippy::shadow_reuse,
    clippy::too_many_lines,
    reason = "offline CLI helper writes status to terminal streams and uses bounded local file I/O"
)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use net_auth::DidKey;
use net_crypto::{identity_from_seed, random_bytes};
use net_policy::{PolicyBundle, SignedPolicyBundle, reference_bundle};
use serde_json::json;
use zeroize::Zeroize;

const MAX_BUNDLE_BYTES: u64 = 1_048_576;
const MAX_KEY_BYTES: u64 = 1_024;

const USAGE: &str = "\
Usage:
  quantlinks-policy-sign keygen --out PATH [--force]
  quantlinks-policy-sign sign --input POLICY.json --key KEYFILE [--out SIGNED.json] [--force]
  quantlinks-policy-sign sign --reference NAME --key KEYFILE [--out SIGNED.json] [--force]
  quantlinks-policy-sign verify --input SIGNED.json [--issuer DID] [--json]
  quantlinks-policy-sign --help

Reference names: restricted-egress, high-duty-cycle, deep-space

The signing key is a 32-byte hex seed file (mode 0600 on Unix). This tool is
offline only: it never contacts netd, and private key material is never printed.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("quantlinks-policy-sign: {error}");
            ExitCode::from(1)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(command) = args.first().map(String::as_str) else {
        eprint!("{USAGE}");
        return Err(String::from("missing command"));
    };
    if matches!(command, "--help" | "-h" | "help") {
        print!("{USAGE}");
        return Ok(());
    }
    let rest = &args[1..];
    match command {
        "keygen" => cmd_keygen(rest),
        "sign" => cmd_sign(rest),
        "verify" => cmd_verify(rest),
        other => Err(format!("unknown command {other}; see --help")),
    }
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Result<Option<&'a str>, String> {
    let mut index = 0;
    while index < args.len() {
        if args[index] == flag {
            let Some(value) = args.get(index + 1) else {
                return Err(format!("{flag} requires a value"));
            };
            return Ok(Some(value));
        }
        index += 1;
    }
    Ok(None)
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|arg| arg == flag)
}

fn reject_unknown(args: &[String], allowed: &[&str]) -> Result<(), String> {
    let mut index = 0;
    while index < args.len() {
        let token = args[index].as_str();
        if allowed.contains(&token) {
            if token != "--force" && token != "--json" && token != "--help" && token != "-h" {
                index += 1;
            }
        } else {
            return Err(format!("unexpected argument {token}"));
        }
        index += 1;
    }
    Ok(())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text.trim().as_bytes();
    if bytes.len() % 2 != 0 {
        return Err(String::from("odd-length hex"));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index < bytes.len() {
        let pair = core::str::from_utf8(&bytes[index..index + 2])
            .map_err(|_| String::from("invalid hex"))?;
        out.push(u8::from_str_radix(pair, 16).map_err(|_| String::from("invalid hex digit"))?);
        index += 2;
    }
    Ok(out)
}

fn read_bounded(path: &Path, max_bytes: u64, label: &str) -> Result<Vec<u8>, String> {
    let metadata = fs::metadata(path).map_err(|error| format!("cannot read {label}: {error}"))?;
    if !metadata.is_file() {
        return Err(format!("{label} must be a regular file"));
    }
    if metadata.len() > max_bytes {
        return Err(format!("{label} exceeds {max_bytes} bytes"));
    }
    fs::read(path).map_err(|error| format!("cannot read {label}: {error}"))
}

fn write_atomic(target: &Path, bytes: &[u8], force: bool, owner_only: bool) -> Result<(), String> {
    match fs::symlink_metadata(target) {
        Ok(metadata) => {
            if !force {
                return Err(format!(
                    "{} already exists; pass --force to overwrite",
                    target.display()
                ));
            }
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(format!("{} must be a regular file", target.display()));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("cannot inspect {}: {error}", target.display())),
    }
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let file_name = target.file_name().map_or_else(
        || String::from("policy"),
        |name| name.to_string_lossy().into_owned(),
    );
    let mut created = None;
    for _ in 0..8_u8 {
        let mut suffix = [0_u8; 8];
        random_bytes(&mut suffix).map_err(|error| error.to_string())?;
        let temp = parent.join(format!(
            ".{file_name}.tmp.{}.{}",
            std::process::id(),
            hex_encode(&suffix)
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if owner_only {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&temp) {
            Ok(file) => {
                created = Some((temp, file));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("cannot create temporary file: {error}")),
        }
    }
    let Some((temp, mut file)) = created else {
        return Err(String::from("cannot create a unique temporary file"));
    };
    let write_result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = write_result {
        let _ignored = fs::remove_file(&temp);
        return Err(format!("cannot write {}: {error}", target.display()));
    }
    if force {
        fs::rename(&temp, target).map_err(|error| {
            let _ignored = fs::remove_file(&temp);
            format!("cannot replace {}: {error}", target.display())
        })?;
        return Ok(());
    }
    // Non-force writes must not clobber a file that appears after the early
    // existence check. hard_link fails atomically when the target exists and
    // keeps the completed temp file intact for cleanup on failure.
    match fs::hard_link(&temp, target) {
        Ok(()) => {
            let _ignored = fs::remove_file(&temp);
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ignored = fs::remove_file(&temp);
            Err(format!(
                "{} already exists; pass --force to overwrite",
                target.display()
            ))
        }
        Err(error) => {
            let _ignored = fs::remove_file(&temp);
            Err(format!("cannot publish {}: {error}", target.display()))
        }
    }
}

fn write_output(path: Option<&str>, bytes: &[u8], force: bool) -> Result<(), String> {
    let Some(path) = path else {
        std::io::stdout()
            .write_all(bytes)
            .map_err(|error| format!("cannot write stdout: {error}"))?;
        return Ok(());
    };
    if path == "-" {
        std::io::stdout()
            .write_all(bytes)
            .map_err(|error| format!("cannot write stdout: {error}"))?;
        return Ok(());
    }
    write_atomic(&PathBuf::from(path), bytes, force, false)
}

fn cmd_keygen(args: &[String]) -> Result<(), String> {
    reject_unknown(args, &["--out", "--force", "--help", "-h"])?;
    if has_flag(args, "--help") || has_flag(args, "-h") {
        print!("{USAGE}");
        return Ok(());
    }
    let out =
        flag_value(args, "--out")?.ok_or_else(|| String::from("keygen requires --out PATH"))?;
    let force = has_flag(args, "--force");
    let target = PathBuf::from(out);
    let mut seed = [0_u8; 32];
    random_bytes(&mut seed).map_err(|error| error.to_string())?;
    let key = identity_from_seed(&seed).map_err(|error| error.to_string())?;
    let issuer = DidKey::from_verifying_key(key.public_key().clone()).to_did_string();
    let mut hex = hex_encode(&seed);
    seed.zeroize();
    let mut contents = format!("{hex}\n");
    hex.zeroize();
    let write_result = write_atomic(&target, contents.as_bytes(), force, true);
    contents.zeroize();
    write_result.map_err(|error| format!("cannot write key file {}: {error}", target.display()))?;
    println!("issuer: {issuer}");
    println!("key_file: {}", target.display());
    println!(
        "note: keep this software seed file offline; use an HSM/offline signer for production issuers"
    );
    Ok(())
}

fn read_key(path: &str) -> Result<net_crypto::SignatureKeyPair, String> {
    let target = Path::new(path);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata =
            fs::metadata(target).map_err(|error| format!("cannot read key file: {error}"))?;
        let mode = metadata.permissions().mode();
        if mode & 0o077 != 0 {
            return Err(String::from(
                "key file must not be group/other readable or writable; run chmod 600 on it",
            ));
        }
    }
    let bytes = read_bounded(target, MAX_KEY_BYTES, "key file")?;
    let mut text =
        String::from_utf8(bytes).map_err(|_| String::from("key file is not UTF-8 hex"))?;
    let trimmed = text.trim().to_string();
    text.zeroize();
    let mut seed = hex_decode(&trimmed).map_err(|error| format!("invalid key file: {error}"))?;
    if seed.len() != 32 {
        seed.zeroize();
        return Err(format!(
            "key file must contain exactly 32 bytes (64 hex chars), found {}",
            seed.len()
        ));
    }
    let key = identity_from_seed(&seed).map_err(|error| error.to_string());
    seed.zeroize();
    key
}

fn cmd_sign(args: &[String]) -> Result<(), String> {
    reject_unknown(
        args,
        &[
            "--input",
            "--reference",
            "--key",
            "--out",
            "--force",
            "--help",
            "-h",
        ],
    )?;
    if has_flag(args, "--help") || has_flag(args, "-h") {
        print!("{USAGE}");
        return Ok(());
    }
    let input = flag_value(args, "--input")?;
    let reference = flag_value(args, "--reference")?;
    if input.is_some() == reference.is_some() {
        return Err(String::from(
            "sign requires exactly one of --input PATH or --reference NAME",
        ));
    }
    let key_path =
        flag_value(args, "--key")?.ok_or_else(|| String::from("sign requires --key KEYFILE"))?;
    let force = has_flag(args, "--force");
    let bundle = if let Some(path) = input {
        let bytes = read_bounded(Path::new(path), MAX_BUNDLE_BYTES, "policy bundle")?;
        serde_json::from_slice::<PolicyBundle>(&bytes)
            .map_err(|error| format!("invalid policy bundle JSON: {error}"))?
    } else {
        let class = reference.unwrap_or_default();
        reference_bundle(class)
            .map_err(|error| format!("unknown reference bundle {class}: {error}"))?
    };
    let key = read_key(key_path)?;
    let signed = SignedPolicyBundle::sign(bundle, &key).map_err(|error| error.to_string())?;
    signed
        .verify()
        .map_err(|error| format!("internal self-verification failed: {error}"))?;
    let mut encoded = serde_json::to_string_pretty(&signed)
        .map_err(|error| format!("cannot serialize signed bundle: {error}"))?;
    encoded.push('\n');
    let out = flag_value(args, "--out")?;
    write_output(out, encoded.as_bytes(), force)?;
    eprintln!(
        "signed bundle_id={} issuer={}",
        signed.bundle().bundle_id,
        signed.issuer()
    );
    Ok(())
}

fn cmd_verify(args: &[String]) -> Result<(), String> {
    reject_unknown(args, &["--input", "--issuer", "--json", "--help", "-h"])?;
    if has_flag(args, "--help") || has_flag(args, "-h") {
        print!("{USAGE}");
        return Ok(());
    }
    let input = flag_value(args, "--input")?
        .ok_or_else(|| String::from("verify requires --input SIGNED.json"))?;
    let expected_issuer = flag_value(args, "--issuer")?;
    let bytes = read_bounded(Path::new(input), MAX_BUNDLE_BYTES, "signed policy bundle")?;
    let signed: SignedPolicyBundle = serde_json::from_slice(&bytes)
        .map_err(|error| format!("invalid signed policy bundle JSON: {error}"))?;
    signed.verify().map_err(|error| error.to_string())?;
    if let Some(expected) = expected_issuer
        && expected != signed.issuer()
    {
        return Err(format!(
            "issuer mismatch: expected {expected}, bundle signed by {}",
            signed.issuer()
        ));
    }
    let bundle = signed.bundle();
    let spectrum = bundle.spectrum.as_ref();
    if has_flag(args, "--json") {
        let summary = json!({
            "valid": true,
            "bundle_id": bundle.bundle_id,
            "issuer": signed.issuer(),
            "constraint_class": bundle.constraint_class,
            "suite_floor": bundle.suite_floor,
            "spectrum": spectrum.map(|values| json!({
                "allowed_bands": values.allowed_bands,
                "max_duty_cycle_permille": values.max_duty_cycle_permille,
                "max_dwell_time_ms": values.max_dwell_time_ms,
                "max_tx_power_dbm": values.max_tx_power_dbm,
                "lbt_required": values.lbt_required,
                "max_channel_width_khz": values.max_channel_width_khz,
            })),
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&summary).map_err(|error| error.to_string())?
        );
    } else {
        println!("valid: true");
        println!("bundle_id: {}", bundle.bundle_id);
        println!("issuer: {}", signed.issuer());
        if let Some(class) = &bundle.constraint_class {
            println!("constraint_class: {class}");
        }
        if let Some(floor) = bundle.suite_floor {
            println!("suite_floor: {floor}");
        }
        if let Some(values) = spectrum {
            if let Some(bands) = &values.allowed_bands {
                println!("allowed_bands: {}", bands.join(","));
            }
            if let Some(duty) = values.max_duty_cycle_permille {
                println!("max_duty_cycle_permille: {duty}");
            }
            if let Some(power) = values.max_tx_power_dbm {
                println!("max_tx_power_dbm: {power}");
            }
            if let Some(width) = values.max_channel_width_khz {
                println!("max_channel_width_khz: {width}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::write_atomic;

    #[test]
    fn non_force_write_is_atomic_no_clobber() {
        let dir =
            std::env::temp_dir().join(format!("quantlinks-policy-write-{}", std::process::id()));
        let _removed = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("bundle.json");
        write_atomic(&target, b"first", false, true).unwrap();
        assert!(write_atomic(&target, b"second", false, true).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"first");
        write_atomic(&target, b"forced", true, true).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"forced");
        let _cleanup = std::fs::remove_dir_all(&dir);
    }
}
