// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Personal identity lifecycle on the owner's own devices.

use std::path::{Path, PathBuf};

use net_access::identity::{
    DeviceRequest, DirectoryHost, DirectoryTerms, MAX_DIRECTORY_LIFETIME, PRIOR_CONTENT_NOTICE,
};
use net_access::{
    AccessError, AdminRequest, AdminResponse, DeviceDirectory, DeviceEntry, EncryptionKey,
    EncryptionKeyPair, KeyPair,
};
use net_keystore::{FileOsStore, KeyClass, KeyStore, SecretBytes, UnlockPolicy};
use serde_json::{Value, json};

use super::args::{Args, io, outside, private_dir, read_json, replace};
use super::{CliError, accepted, admin_call, now_ms, now_secs, read_passphrase, signing_key};

const ROOT: &str = "identity-root";
const DEVICE: &str = "device-content";
const COMMON: [&str; 3] = ["home", "passphrase-file", "state-dir"];

pub(super) const USAGE: &str = "Personal identity (keys stay in --home DIR on your own device; output is JSON)\n  identity-init <device-id> --home DIR --passphrase-file FILE [--mailbox NAME] [--host ENDPOINT | --state-dir DIR] [--days N]\n  identity-show --home DIR\n  device-request <device-id> --home DIR --passphrase-file FILE [--out FILE] [--node]\n  device-inspect <request>\n  device-enroll <request> --fingerprint SHOWN-ON-DEVICE --home DIR --passphrase-file FILE [--allow-node] [--days N]\n  device-remove <device-id> --home DIR --passphrase-file FILE\n  device-recover [<request> --fingerprint F] --acknowledge-prior-content --home DIR --passphrase-file FILE [--after-version N]\n  identity-publish --home DIR [--days N --mailbox NAME --host ENDPOINT --passphrase-file FILE to reissue] [--out FILE] [--state-dir DIR [--owner-passphrase-file FILE] [--attach]]\n  directories --state-dir DIR\n";

struct Home {
    root: PathBuf,
    store: KeyStore<FileOsStore>,
}

pub(super) fn handles(command: &str) -> bool {
    command.starts_with("identity-") || command.starts_with("device-")
}

fn parse(args: &[String], count: usize, extra: &[&str], flags: &[&str]) -> Result<Args, CliError> {
    Args::parse(args, count, &[COMMON.as_slice(), extra].concat(), flags)
}

pub(super) fn run(command: &str, raw: &[String]) -> Result<String, CliError> {
    let output = match command {
        "identity-init" => init(&parse(raw, 1, &["mailbox", "host", "days"], &[])?)?,
        "identity-show" => {
            let args = parse(raw, 0, &[], &[])?;
            let path = args.path("home")?;
            outside(path, args.opt("state-dir"))?;
            if path.join("identity-keys").is_dir() {
                Home::at(path, false)?.view(None)?
            } else {
                json!({ "identity": null, "this_device": null })
            }
        }
        "device-request" => {
            let args = parse(raw, 1, &["out"], &["node"])?;
            let mut home = Home::open(&args, true)?;
            let passphrase = read_passphrase(args.path("passphrase-file")?)?;
            let request = home.own_request(args.arg(), args.flag("node"), &passphrase)?;
            if let Some(out) = args.opt("out") {
                replace(Path::new(out), &serde_json::to_vec_pretty(&request)?)?;
            }
            describe(&request)?
        }
        "device-inspect" => {
            let args = Args::parse(raw, 1, &["state-dir"], &[])?;
            describe(&read_json!(args.arg())?)?
        }
        "device-enroll" => {
            let args = parse(raw, 1, &["fingerprint", "days"], &["allow-node"])?;
            let (entry, node) = confirmed(&args, args.arg())?;
            update(&args, None, |terms| {
                if node {
                    terms.node_devices.push(entry.device_id.clone());
                }
                terms.devices.push(entry);
                Ok(())
            })?
        }
        "device-remove" => {
            let args = parse(raw, 1, &["days"], &[])?;
            update(&args, Some(PRIOR_CONTENT_NOTICE), |terms| {
                let device = args.arg();
                if !terms.devices.iter().any(|entry| entry.device_id == device) {
                    return Err(CliError(format!("no enrolled device named {device}")));
                }
                if terms.devices.len() == 1 {
                    return Err("the last device cannot be removed; use device-recover".into());
                }
                terms.devices.retain(|entry| entry.device_id != device);
                terms.node_devices.retain(|known| known != device);
                Ok(())
            })?
        }
        "device-recover" => recover(raw)?,
        "identity-publish" => publish(&parse(
            raw,
            0,
            &["mailbox", "host", "days", "out", "owner-passphrase-file"],
            &["attach"],
        )?)?,
        _ => return Err(super::usage().into()),
    };
    Ok(serde_json::to_string_pretty(&output)?)
}

fn describe(request: &DeviceRequest) -> Result<Value, CliError> {
    Ok(json!({
        "device_id": request.device.device_id,
        "node": request.node,
        "fingerprint": request.fingerprint()?,
        "request": request,
    }))
}

fn confirmed(args: &Args, source: &str) -> Result<(DeviceEntry, bool), CliError> {
    let request: DeviceRequest = read_json!(source)?;
    let entry = request
        .confirm(args.need("fingerprint")?, args.flag("allow-node"))
        .map_err(|error| match error {
            AccessError::Authentication => {
                CliError::from("fingerprint does not match this device request")
            }
            other => other.into(),
        })?;
    Ok((entry, request.node))
}

fn expiry(args: &Args) -> Result<u64, CliError> {
    let days = args.number("days", 30)?;
    if days == 0 || days > MAX_DIRECTORY_LIFETIME / 86_400 {
        return Err("--days must be between 1 and 366".into());
    }
    Ok(now_secs() + days * 86_400)
}

fn host(args: &Args, current: Option<DirectoryHost>) -> Result<Option<DirectoryHost>, CliError> {
    if args.opt("mailbox").is_none() && args.opt("host").is_none() {
        return Ok(current);
    }
    let endpoint = match (args.opt("host"), &current) {
        (Some(endpoint), _) => endpoint.to_owned(),
        (None, Some(current)) => current.endpoint.clone(),
        (None, None) => {
            let state = args
                .opt("state-dir")
                .ok_or("--mailbox needs --host or --state-dir")?;
            match admin_call(Path::new(state), &AdminRequest::DeliveryReport)? {
                AdminResponse::DeliveryReport { report } => report
                    .endpoint
                    .ok_or("this node has no mesh endpoint; omit --mailbox")?,
                _ => return Err("cannot read the node's mesh endpoint".into()),
            }
        }
    };
    let mailbox = match (args.opt("mailbox"), current) {
        (Some(mailbox), _) => mailbox.to_owned(),
        (None, Some(current)) => current.mailbox,
        (None, None) => return Err("--host needs --mailbox".into()),
    };
    Ok(Some(DirectoryHost { endpoint, mailbox }))
}

impl Home {
    fn open(args: &Args, create: bool) -> Result<Self, CliError> {
        let path = args.path("home")?;
        outside(path, args.opt("state-dir"))?;
        Self::at(path, create)
    }

    fn at(path: &Path, create: bool) -> Result<Self, CliError> {
        if !create && !path.join("identity-keys").is_dir() {
            return Err("no identity exists in this directory".into());
        }
        let root = private_dir(path)?;
        let backend = FileOsStore::new(root.join("identity-keys"), "quantlinks-identity")?;
        Ok(Self {
            root,
            store: KeyStore::open(backend, UnlockPolicy::default())?,
        })
    }

    fn file(&self, name: &str) -> Result<String, CliError> {
        self.root
            .join(name)
            .into_os_string()
            .into_string()
            .map_err(|_| "--home must be valid UTF-8".into())
    }

    fn directory(&self) -> Result<Option<DeviceDirectory>, CliError> {
        if !self.root.join("directory.json").exists() {
            return Ok(None);
        }
        let directory: DeviceDirectory = read_json!(&self.file("directory.json")?)?;
        directory.verify()?;
        Ok(Some(directory))
    }

    fn current(&self) -> Result<DeviceDirectory, CliError> {
        self.directory()?
            .ok_or_else(|| "this directory holds no identity".into())
    }

    fn save(&self, directory: &DeviceDirectory) -> Result<(), CliError> {
        replace(
            &self.root.join("directory.json"),
            &serde_json::to_vec(directory)?,
        )
    }

    fn unlock(
        &mut self,
        id: &str,
        class: KeyClass,
        passphrase: &SecretBytes,
        create: bool,
    ) -> Result<(), CliError> {
        if create && self.store.key_metadata(id).is_none() {
            self.store
                .create_purpose_key(id, class, Some(passphrase), now_ms())?;
        }
        let metadata = self.store.unlock_key(id, Some(passphrase), now_ms())?;
        if metadata.class != class {
            return Err("stored key has the wrong purpose".into());
        }
        Ok(())
    }

    fn root_key(&mut self, args: &Args) -> Result<KeyPair, CliError> {
        let passphrase = read_passphrase(args.path("passphrase-file")?)?;
        self.unlock(ROOT, KeyClass::UserIdentity, &passphrase, false)?;
        signing_key(&mut self.store, ROOT)
    }

    fn own_request(
        &mut self,
        device_id: &str,
        node: bool,
        passphrase: &SecretBytes,
    ) -> Result<DeviceRequest, CliError> {
        self.unlock(DEVICE, KeyClass::ContentDevice, passphrase, true)?;
        let pair = EncryptionKeyPair::from_kem_keypair(
            self.store.content_keypair(DEVICE, now_ms())?.as_ref(),
        )?;
        let request = DeviceRequest {
            device: DeviceEntry {
                device_id: device_id.to_owned(),
                encryption_key: pair.public_key()?,
            },
            node,
        };
        request.fingerprint()?;
        replace(
            &self.root.join("device.json"),
            &serde_json::to_vec(&request)?,
        )?;
        Ok(request)
    }

    fn own_device(&self) -> Result<Option<DeviceRequest>, CliError> {
        if !self.root.join("device.json").exists() {
            return Ok(None);
        }
        let request: DeviceRequest = read_json!(&self.file("device.json")?)?;
        let public = self
            .store
            .public_key_bytes(DEVICE)
            .ok_or("device key is missing")?;
        if request.device.encryption_key != EncryptionKey::new(public.to_vec())? {
            return Err("device record does not match the stored key".into());
        }
        Ok(Some(request))
    }

    fn view(&self, notice: Option<&str>) -> Result<Value, CliError> {
        let own = self.own_device()?;
        let device = own.as_ref().map(describe).transpose()?;
        let Some(directory) = self.directory()? else {
            return Ok(json!({ "identity": null, "this_device": device }));
        };
        let mut devices = Vec::new();
        for entry in &directory.body.devices {
            let node = directory.is_node(&entry.device_id);
            let request = DeviceRequest {
                device: entry.clone(),
                node,
            };
            devices.push(json!({
                "device_id": entry.device_id,
                "node": node,
                "fingerprint": request.fingerprint()?,
                "this_device": own.as_ref().is_some_and(|own| own.device.encryption_key == entry.encryption_key),
            }));
        }
        Ok(json!({
            "identity": directory.body.identity.identifier(),
            "version": directory.body.version,
            "expires_at": directory.body.expires_at,
            "stale": now_secs() >= directory.body.expires_at,
            "host": directory.body.host,
            "devices": devices,
            "notice": notice,
        }))
    }

    fn advance(&self, key: &KeyPair, terms: DirectoryTerms) -> Result<DeviceDirectory, CliError> {
        let directory = DeviceDirectory::issue(key, terms)?;
        self.save(&directory)?;
        Ok(directory)
    }
}

fn init(args: &Args) -> Result<Value, CliError> {
    let passphrase = read_passphrase(args.path("passphrase-file")?)?;
    let host = host(args, None)?;
    let expires_at = expiry(args)?;
    let mut home = Home::open(args, true)?;
    if home.directory()?.is_some() {
        return Err("an identity already exists in this directory".into());
    }
    // An interrupted init left keys behind; reuse them with their passphrase.
    home.unlock(ROOT, KeyClass::UserIdentity, &passphrase, true)?;
    let key = signing_key(&mut home.store, ROOT)?;
    let request = home.own_request(args.arg(), false, &passphrase)?;
    home.advance(
        &key,
        DirectoryTerms {
            version: 1,
            expires_at,
            host,
            devices: vec![request.device],
            node_devices: Vec::new(),
        },
    )?;
    home.view(None)
}

fn update(
    args: &Args,
    notice: Option<&str>,
    change: impl FnOnce(&mut DirectoryTerms) -> Result<(), CliError>,
) -> Result<Value, CliError> {
    let mut home = Home::open(args, false)?;
    let mut terms = home.current()?.terms();
    terms.version = terms.version.checked_add(1).ok_or("version overflow")?;
    terms.expires_at = expiry(args)?;
    change(&mut terms)?;
    let key = home.root_key(args)?;
    home.advance(&key, terms)?;
    home.view(notice)
}

/// Replaces every enrolled device with one fresh device.
fn recover(raw: &[String]) -> Result<Value, CliError> {
    let options = ["fingerprint", "days", "after-version"];
    let flags = ["acknowledge-prior-content", "allow-node"];
    let args = match parse(raw, 0, &options, &flags) {
        Ok(args) => args,
        Err(_) => parse(raw, 1, &options, &flags)?,
    };
    let external = if args.arg().is_empty() {
        None
    } else {
        Some(confirmed(&args, args.arg())?)
    };
    if !args.flag("acknowledge-prior-content") {
        return Err(CliError(format!(
            "Recovery replaces all enrolled devices. {PRIOR_CONTENT_NOTICE} Content not yet downloaded may become unreadable. Pass --acknowledge-prior-content to continue."
        )));
    }
    let floor = args.number("after-version", 0)?;
    let expires_at = expiry(&args)?;
    let mut home = Home::open(&args, false)?;
    let mut terms = home.current()?.terms();
    terms.version = terms
        .version
        .max(floor)
        .checked_add(1)
        .ok_or("version overflow")?;
    terms.expires_at = expires_at;
    let local = match &external {
        Some((entry, _)) => {
            if terms
                .devices
                .iter()
                .any(|known| known.encryption_key == entry.encryption_key)
            {
                return Err("recovery needs a device that is not enrolled now".into());
            }
            None
        }
        None => Some(
            home.own_device()?
                .ok_or("no local device; pass a request")?,
        ),
    };
    let key = home.root_key(&args)?;
    let (entry, node) = match (external, local) {
        (Some(chosen), _) => chosen,
        (None, Some(own)) => {
            let passphrase = read_passphrase(args.path("passphrase-file")?)?;
            home.unlock(DEVICE, KeyClass::ContentDevice, &passphrase, false)?;
            home.store.rotate_key(DEVICE, now_ms())?;
            std::fs::remove_file(home.root.join("device.json")).map_err(io)?;
            let fresh = home.own_request(&own.device.device_id, false, &passphrase)?;
            (fresh.device, false)
        }
        (None, None) => return Err("recovery needs a device".into()),
    };
    terms.node_devices = if node {
        vec![entry.device_id.clone()]
    } else {
        Vec::new()
    };
    terms.devices = vec![entry];
    home.advance(&key, terms)?;
    home.view(Some(PRIOR_CONTENT_NOTICE))
}

/// Optionally reissues the directory, then writes it and submits it.
fn publish(args: &Args) -> Result<Value, CliError> {
    let mut home = Home::open(args, false)?;
    let mut directory = home.current()?;
    // `--attach` hosts an unhosted directory on this node and renews an
    // expired one, so a single action suits a graphical client.
    let attach = args.flag("attach");
    let reissue = ["days", "host", "mailbox"]
        .iter()
        .any(|name| args.opt(name).is_some())
        || (attach
            && (directory.body.host.is_none() || directory.check_fresh(now_secs()).is_err()));
    let fallback;
    let args = if attach && directory.body.host.is_none() && args.opt("mailbox").is_none() {
        let identity = directory.body.identity.identifier();
        fallback = args.with("mailbox", &format!("id-{}", &identity[..24]));
        &fallback
    } else {
        args
    };
    let mailbox = if reissue || directory.body.host.is_some() {
        let mut terms = directory.terms();
        terms.host = host(args, terms.host)?;
        if reissue {
            terms.version = terms.version.checked_add(1).ok_or("version overflow")?;
            terms.expires_at = expiry(args)?;
            let key = home.root_key(args)?;
            directory = home.advance(&key, terms)?;
        }
        directory
            .body
            .host
            .as_ref()
            .map(|host| host.mailbox.clone())
    } else {
        return Err("set --mailbox and --host or --state-dir before publishing".into());
    }
    .ok_or("directory names no mailbox")?;
    directory
        .check_fresh(now_secs())
        .map_err(|_| CliError::from("directory has expired; renew it with --days"))?;
    if let Some(out) = args.opt("out") {
        replace(Path::new(out), &serde_json::to_vec(&directory)?)?;
    }
    let mut published = None;
    if let Some(state) = args.opt("state-dir").map(Path::new) {
        let mut owner_pass = args
            .opt("owner-passphrase-file")
            .or_else(|| attach.then(|| args.opt("passphrase-file")).flatten());
        let mut current = false;
        let mut bind = true;
        if attach && owner_pass.is_some() {
            let AdminResponse::Directories { directories } =
                admin_call(state, &AdminRequest::ListDirectories)?
            else {
                return Err("cannot list directories on this node".into());
            };
            if let Some(entry) = directories
                .iter()
                .find(|entry| entry.local && entry.mailbox == mailbox)
            {
                bind = false;
                if !super::commands::settings(state)?.presence.enrollment {
                    owner_pass = None;
                }
                current = entry.identity == directory.body.identity.identifier()
                    && entry.version == directory.body.version;
            }
        }
        if current {
            published = Some(format!("directory {mailbox} is already published"));
            return finish(&home, published);
        }
        published = Some(match owner_pass {
            Some(file) => {
                let (owner, _) = super::unlock_owner(state, Path::new(file))?;
                super::presence::endorse(state, &owner, mailbox, directory, bind)?
            }
            None => accepted(admin_call(
                state,
                &AdminRequest::PublishDeviceDirectory {
                    mailbox,
                    directory,
                    binding: None,
                    consent: None,
                },
            )?)?,
        });
    }
    finish(&home, published)
}

fn finish(home: &Home, published: Option<String>) -> Result<Value, CliError> {
    let mut view = home.view(None)?;
    if let Some(map) = view.as_object_mut() {
        map.insert("published".into(), json!(published));
    }
    Ok(view)
}

/// Opens the content key of the device kept in `home`, for applications on
/// that same device that decrypt personal content.
pub fn device_key(home: &Path, passphrase_file: &Path) -> Result<EncryptionKeyPair, CliError> {
    let passphrase = read_passphrase(passphrase_file)?;
    let mut home = Home::at(home, false)?;
    home.unlock(DEVICE, KeyClass::ContentDevice, &passphrase, false)?;
    Ok(EncryptionKeyPair::from_kem_keypair(
        home.store.content_keypair(DEVICE, now_ms())?.as_ref(),
    )?)
}
