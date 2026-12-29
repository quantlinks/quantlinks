// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Acceptance tests that drive real `netd` processes over real sockets.

#![allow(
    clippy::redundant_pub_crate,
    clippy::manual_is_multiple_of,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::assert_is_empty,
    clippy::cast_possible_truncation,
    clippy::clone_on_ref_ptr,
    clippy::disallowed_methods,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::items_after_statements,
    clippy::missing_docs_in_private_items,
    clippy::needless_pass_by_value,
    clippy::panic,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::arbitrary_source_item_ordering,
    clippy::doc_markdown,
    clippy::single_match_else,
    clippy::map_unwrap_or,
    clippy::missing_panics_doc,
    clippy::match_same_arms,
    clippy::implicit_clone,
    clippy::redundant_closure,
    clippy::uninlined_format_args,
    clippy::cloned_instead_of_copied,
    clippy::match_wildcard_for_single_variants,
    clippy::needless_collect,
    clippy::if_not_else,
    clippy::str_to_string,
    clippy::shadow_same,
    clippy::significant_drop_tightening,
    clippy::significant_drop_in_scrutinee,
    clippy::missing_const_for_fn,
    clippy::let_underscore_must_use,
    clippy::used_underscore_binding,
    clippy::similar_names,
    clippy::manual_let_else,
    clippy::wildcard_imports,
    clippy::integer_division,
    clippy::large_futures,
    clippy::struct_field_names,
    clippy::option_if_let_else,
    clippy::too_many_arguments,
    clippy::let_underscore_untyped,
    clippy::float_cmp,
    clippy::unused_self,
    clippy::struct_excessive_bools,
    clippy::empty_line_after_doc_comments,
    clippy::needless_raw_string_hashes,
    clippy::redundant_closure_for_method_calls,
    unused_qualifications,
    reason = "integration tests use concise fixtures and assertions"
)]

#[cfg(unix)]
mod contract;
#[cfg(unix)]
mod delivery;
#[cfg(unix)]
mod identities;
mod objects;
#[cfg(unix)]
mod presence;
#[cfg(unix)]
mod relay;
mod revocation;
#[cfg(unix)]
mod store;
mod transport;

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use net_access::channel::unix_now;
use net_access::{
    AccessError, AdminRequest, AdminResponse, CapabilityRule, ContentMode, EncryptionKeyPair,
    Grant, IntegrationCapability, KeyPair, ObjectDocument, ObjectMetadata, PublicKey, Recipient,
    RecipientKey, ResourceKind, ResourceSelector,
};
use net_access_client::{AccessClient, LocalAccessClient, RemoteAccessClient};

fn pause(millis: u64) {
    std::thread::sleep(Duration::from_millis(millis));
}

fn wait_for<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(value) = probe() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        pause(50);
    }
}

fn unique() -> String {
    net_access::key::hex_bytes_for_platform(&net_crypto::random_array::<6>().unwrap())
}

fn scratch() -> PathBuf {
    let root = if cfg!(unix) {
        PathBuf::from("/tmp")
    } else {
        std::env::temp_dir()
    };
    root.join(format!("qlv-{}", unique()))
}

fn rule(capability: IntegrationCapability, kind: ResourceKind) -> CapabilityRule {
    CapabilityRule {
        capability,
        resources: vec![ResourceSelector::kind(kind)],
    }
}

fn object_rules() -> Vec<CapabilityRule> {
    vec![
        rule(IntegrationCapability::ObjectList, ResourceKind::Mailbox),
        rule(IntegrationCapability::ObjectSend, ResourceKind::Object),
        rule(IntegrationCapability::ObjectTransfer, ResourceKind::Object),
    ]
}

fn content(length: usize, seed: u8) -> Vec<u8> {
    (0..length)
        .map(|index| ((index / 251) as u8) ^ (index as u8) ^ seed)
        .collect()
}

fn seal(
    device: &EncryptionKeyPair,
    mode: ContentMode,
    mailbox: &str,
    bytes: &[u8],
) -> ObjectDocument {
    let now = unix_now();
    ObjectDocument::seal(
        &KeyPair::generate().unwrap(),
        Recipient {
            mode,
            mailbox: mailbox.into(),
        },
        &[RecipientKey {
            key_id: device.key_id().into(),
            key: device.public_key().unwrap(),
        }],
        ObjectMetadata {
            filename: "clip.bin".into(),
            media_type: "application/octet-stream".into(),
            length: bytes.len() as u64,
        },
        bytes,
        now - 5,
        now + 3600,
    )
    .unwrap()
}

struct Node {
    dir: PathBuf,
    owner: KeyPair,
    service: PublicKey,
    certificate: Vec<u8>,
    child: Option<Child>,
    state: net_access_client::AccessClientState,
}

struct App {
    key: KeyPair,
    grant: Grant,
}

impl Node {
    fn start() -> Self {
        Self::start_with("")
    }

    fn start_with(config: &str) -> Self {
        let dir = scratch();
        std::fs::create_dir_all(&dir).unwrap();
        if !config.is_empty() {
            std::fs::write(dir.join("config.toml"), config).unwrap();
        }
        let owner = KeyPair::generate().unwrap();
        node_daemon::initialize_owner_public(&dir, &owner.public_key()).unwrap();
        let service = owner.public_key();
        let state = net_access_client::AccessClientState::open(dir.join("client")).unwrap();
        let mut node = Self {
            state,
            dir,
            owner,
            service,
            certificate: Vec::new(),
            child: None,
        };
        node.boot();
        let AdminResponse::Info {
            service,
            remote_certificate,
            ..
        } = node.admin(AdminRequest::Info)
        else {
            panic!("no access info");
        };
        node.service = service;
        node.certificate = remote_certificate;
        node
    }

    fn control(&self) -> PathBuf {
        self.dir.join("access").join("control")
    }

    fn boot(&mut self) {
        drop(std::fs::remove_file(self.control()));
        let log = std::fs::File::create(self.dir.join("netd.log")).unwrap();
        self.child = Some(
            Command::new(env!("CARGO_BIN_EXE_netd"))
                .arg("--state-dir")
                .arg(&self.dir)
                .args(["--no-host-network", "--role", "desktop"])
                .stdin(Stdio::null())
                .stdout(log.try_clone().unwrap())
                .stderr(log)
                .spawn()
                .unwrap(),
        );
        wait_for("netd", || {
            let child = self.child.as_mut().unwrap();
            if let Some(status) = child.try_wait().unwrap() {
                panic!(
                    "netd exited {status}: {}",
                    std::fs::read_to_string(self.dir.join("netd.log")).unwrap()
                );
            }
            (cfg!(windows) || self.control().exists())
                .then_some(())
                .filter(|()| node_daemon::admin_call(&self.dir, &AdminRequest::Info).is_ok())
        });
    }

    fn settings(&self) -> net_access::command::NodeSettings {
        match self.admin(AdminRequest::Settings) {
            AdminResponse::Settings { settings } => settings,
            other => panic!("{other:?}"),
        }
    }

    fn command(&self, action: net_access::command::OwnerCommand) {
        let command = net_access::command::SignedCommand::create(
            &self.owner,
            &self.service,
            self.settings().sequence + 1,
            unix_now() + 600,
            action,
        )
        .unwrap();
        self.admin(AdminRequest::SubmitCommand { command });
    }

    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            drop(child.kill());
            drop(child.wait());
        }
    }

    fn try_admin(&self, request: AdminRequest) -> Result<AdminResponse, AccessError> {
        match node_daemon::admin_call(&self.dir, &request)
            .map_err(|error| AccessError::Transport(error.to_string()))?
        {
            AdminResponse::Error { code, .. } => Err(code.into()),
            other => Ok(other),
        }
    }

    fn admin(&self, request: AdminRequest) -> AdminResponse {
        self.try_admin(request).unwrap()
    }

    fn app(&self, rules: Vec<CapabilityRule>) -> App {
        let key = KeyPair::generate().unwrap();
        let now = unix_now();
        let grant = Grant::issue_with_binding(
            &self.owner,
            key.public_key(),
            rules,
            now - 5,
            now + 3600,
            Some(self.service.clone()),
            None,
        )
        .unwrap();
        self.admin(AdminRequest::RegisterGrant {
            grant: grant.clone(),
        });
        self.state.enroll(&grant).unwrap();
        App { key, grant }
    }

    fn client(&self, app: &App) -> AccessClient {
        AccessClient::Local(
            LocalAccessClient::connect(
                &self.control(),
                &app.grant,
                app.key.duplicate().unwrap(),
                &self.state,
            )
            .unwrap(),
        )
    }

    fn remote(&self) -> std::net::SocketAddr {
        self.command(net_access::command::OwnerCommand::SetRemote {
            listen: Some("127.0.0.1:0".into()),
        });
        let AdminResponse::RemoteStatus {
            listen: Some(listen),
            ..
        } = self.admin(AdminRequest::RemoteStatus)
        else {
            panic!("remote listener is off");
        };
        listen.parse().unwrap()
    }

    fn remote_client(&self, address: std::net::SocketAddr, app: &App) -> AccessClient {
        AccessClient::Remote(
            RemoteAccessClient::connect(
                address,
                net_access::remote::tls_server_name(),
                &self.certificate,
                &app.grant,
                app.key.duplicate().unwrap(),
                &self.state,
            )
            .unwrap(),
        )
    }

    fn enroll(&self, mailbox: &str) -> EncryptionKeyPair {
        let key = EncryptionKeyPair::generate().unwrap();
        self.admin(AdminRequest::EnrollService {
            enrollment: net_access::ServiceEnrollment::create(
                &self.owner,
                mailbox,
                key.public_key().unwrap(),
                unix_now(),
            )
            .unwrap(),
            private_key: key.encode_secret().unwrap(),
        });
        key
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.kill();
        drop(std::fs::remove_dir_all(&self.dir));
    }
}
