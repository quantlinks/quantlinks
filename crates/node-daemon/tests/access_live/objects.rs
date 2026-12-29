// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Streamed objects over real `netd` carriers.

use net_access::channel::write_transfer;
use net_access::local::LocalControlClient;
use net_access::protocol::CAP_STREAMING_UPLOAD;
use net_access::{ErrorCode, Handshake, Request, Response};

use super::*;

fn round_trip(client: &mut AccessClient, device: &EncryptionKeyPair, mode: ContentMode) {
    let bytes = content(2_500_000, 7);
    let object = seal(device, mode, "media", &bytes);
    assert!(
        client
            .capabilities()
            .iter()
            .any(|name| name == CAP_STREAMING_UPLOAD)
    );
    let summary = client.upload(&object, None, |_| true).unwrap();
    assert_eq!(summary.id, object.id);
    let key = (mode == ContentMode::PersonalEndpoint).then_some(device);
    let mut reader = client.open_object(&object.id, "media", key).unwrap();
    assert_eq!(reader.recipient().mode, mode);
    assert_eq!(reader.sender(), &object.body.sender);
    let window = 600_000..1_100_000;
    assert_eq!(
        reader
            .read(client, window.start, window.end - window.start)
            .unwrap(),
        bytes[600_000..1_100_000]
    );
    assert_eq!(
        reader.read(client, 2_499_990, 100).unwrap(),
        bytes[2_499_990..]
    );
    assert_eq!(
        client.download(&object.id, "media", key).unwrap().plaintext,
        bytes
    );
}

#[test]
fn multi_megabyte_objects_stream_over_both_carriers() {
    let node = Node::start();
    let app = node.app(object_rules());
    let device = EncryptionKeyPair::generate().unwrap();
    round_trip(
        &mut node.client(&app),
        &device,
        ContentMode::PersonalEndpoint,
    );
    let service = node.enroll("media");
    let address = node.remote();
    let mut remote = node.remote_client(address, &app);
    round_trip(&mut remote, &service, ContentMode::ServiceTerminated);
}

#[test]
fn interrupted_transfers_resume() {
    let mut node = Node::start();
    let app = node.app(object_rules());
    let device = EncryptionKeyPair::generate().unwrap();
    let object = seal(
        &device,
        ContentMode::PersonalEndpoint,
        "media",
        &content(2_000_000, 1),
    );
    let mut client = node.client(&app);

    assert!(client.upload(&object, None, |_| false).is_err());
    assert!(client.list_objects("media").unwrap().is_empty());
    let mut first = None;
    client
        .upload(&object, None, |progress| {
            first.get_or_insert(progress.done);
            true
        })
        .unwrap();
    assert!(first.unwrap() > 256 * 1024);

    let partial = node.dir.join("partial");
    let cancelled = client.download_resumable(&object.id, "media", &partial, |progress| {
        progress.done < 1_000_000
    });
    assert!(cancelled.is_err());
    let kept = std::fs::metadata(&partial).unwrap().len();

    drop(client);
    node.kill();
    node.boot();
    let mut client = node.client(&app);
    let mut resumed = None;
    let bytes = client
        .download_resumable(&object.id, "media", &partial, |progress| {
            resumed.get_or_insert(progress.done);
            true
        })
        .unwrap();
    assert_eq!(resumed, Some(kept));
    assert_eq!(bytes, object.encode().unwrap());
}

fn raw(node: &Node, app: &App, offer: &[&str]) -> LocalControlClient {
    let hello = Handshake::new(app.grant.id().unwrap(), &app.key.public_key())
        .unwrap()
        .offering(offer);
    LocalControlClient::connect(&node.control(), &app.grant, &app.key, &hello).unwrap()
}

#[test]
fn uploads_require_negotiation_authority_and_valid_content() {
    let node = Node::start();
    let writer = node.app(object_rules());
    let reader = node.app(vec![
        rule(IntegrationCapability::ObjectList, ResourceKind::Mailbox),
        rule(IntegrationCapability::ObjectTransfer, ResourceKind::Object),
    ]);
    let device = EncryptionKeyPair::generate().unwrap();
    let object = seal(
        &device,
        ContentMode::PersonalEndpoint,
        "media",
        &content(10_000, 2),
    );
    let bytes = object.encode().unwrap();
    let request = |mailbox: &str| Request::RequestWrite {
        object_id: object.id.clone(),
        mailbox: mailbox.into(),
        length: bytes.len() as u64,
        destination: None,
    };
    let offered = [CAP_STREAMING_UPLOAD, "unknown-capability"];

    for (app, offer, code) in [
        (&writer, &[][..], ErrorCode::Unsupported),
        (&reader, &offered[..], ErrorCode::Denied),
    ] {
        let (response, channel) = raw(&node, app, offer).call(&request("media")).unwrap();
        assert_eq!(response, Response::Error { code });
        assert!(channel.is_none());
    }

    let mut control = raw(&node, &writer, &offered);
    assert_eq!(control.session().capabilities(), [CAP_STREAMING_UPLOAD]);
    let mut attempt = |mailbox: &str, key: &KeyPair, payload: &[u8]| {
        let (Response::Ticket { ticket }, Some(channel)) = control.call(&request(mailbox)).unwrap()
        else {
            panic!("write refused");
        };
        write_transfer(channel, &ticket, key, payload, |_| Ok(()))
    };
    let mut tampered = bytes.clone();
    *tampered.last_mut().unwrap() ^= 1;
    assert!(attempt("media", &reader.key, &bytes).is_err());
    assert!(attempt("media", &writer.key, &tampered).is_err());
    assert_eq!(
        attempt("other", &writer.key, &bytes).unwrap_err(),
        AccessError::Authentication
    );
    assert!(attempt("media", &writer.key, &bytes).is_ok());

    let sender = node.app(vec![rule(
        IntegrationCapability::ObjectSend,
        ResourceKind::Object,
    )]);
    assert_eq!(
        node.client(&sender)
            .download(&object.id, "media", Some(&device))
            .unwrap_err(),
        AccessError::Denied
    );
    assert_eq!(
        node.client(&reader)
            .download(&object.id, "media", Some(&device))
            .unwrap()
            .plaintext
            .len(),
        10_000
    );
}
