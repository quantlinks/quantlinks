// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Object mailbox and single-use transfer ticket tests.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    reason = "tests use concise arithmetic and fixture assertions"
)]

use net_access::{
    ContentMode, EncryptionKeyPair, GrantId, KeyPair, ObjectDocument, ObjectMetadata, ObjectStore,
    Recipient, RecipientKey, TicketReplayCache, TransferPurpose, TransferTicket,
};

fn grant_id() -> GrantId {
    serde_json::from_value(serde_json::Value::String("grant-1".into())).unwrap()
}

fn stored_object(now: u64) -> ObjectDocument {
    let sender = KeyPair::generate().unwrap();
    let device = EncryptionKeyPair::generate().unwrap();
    ObjectDocument::seal(
        &sender,
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: "alice".into(),
        },
        &[RecipientKey {
            key_id: device.key_id().to_owned(),
            key: device.public_key().unwrap(),
        }],
        ObjectMetadata {
            filename: "attachment.bin".into(),
            media_type: "application/octet-stream".into(),
            length: 4,
        },
        b"data",
        now,
        now + 100,
    )
    .unwrap()
}

#[test]
fn mailboxes_hide_encrypted_metadata_and_reject_changed_duplicates() {
    let now = 100;
    let object = stored_object(now);
    let mut store = ObjectStore::default();
    let summary = store.put(object.clone(), now + 1).unwrap();
    assert_eq!(summary.recipient.mailbox, "alice");
    assert_eq!(store.list("alice").len(), 1);
    assert!(store.list("bob").is_empty());
    assert!(!format!("{:?}", store.list("alice")).contains("attachment.bin"));
    let mut changed = object;
    changed.body.expires_at += 1;
    assert!(store.put(changed, now + 2).is_err());
    assert_eq!(store.remove_expired(now + 101).len(), 1);
}

#[test]
fn tickets_are_signed_bounded_and_single_use() {
    let server = KeyPair::generate().unwrap();
    let device = KeyPair::generate().unwrap();
    let object = stored_object(100);
    let ticket = TransferTicket::issue(
        &server,
        [5_u8; 24],
        grant_id(),
        device.public_key(),
        object.id,
        "alice".into(),
        0,
        4,
        TransferPurpose::Read,
        110,
        30,
    )
    .unwrap();
    let verified = ticket.verify(&server.public_key(), 111).unwrap();
    let mut replay = TicketReplayCache::default();
    replay.consume(&verified, 111).unwrap();
    assert!(replay.consume(&verified, 112).is_err());
    assert!(ticket.verify(&server.public_key(), 140).is_err());
    let other = KeyPair::generate().unwrap();
    assert!(ticket.verify(&other.public_key(), 111).is_err());
    assert_eq!(verified.subject, device.public_key());
}

#[test]
fn ticket_range_overflow_and_excessive_lifetime_are_rejected() {
    let server = KeyPair::generate().unwrap();
    let device = KeyPair::generate().unwrap();
    let object = stored_object(100);
    assert!(
        TransferTicket::issue(
            &server,
            [5_u8; 24],
            grant_id(),
            device.public_key(),
            object.id.clone(),
            "alice".into(),
            u64::MAX,
            1,
            TransferPurpose::Read,
            100,
            30,
        )
        .is_err()
    );
    assert!(
        TransferTicket::issue(
            &server,
            [5_u8; 24],
            grant_id(),
            device.public_key(),
            object.id,
            "alice".into(),
            0,
            1,
            TransferPurpose::Read,
            100,
            301,
        )
        .is_err()
    );
}
