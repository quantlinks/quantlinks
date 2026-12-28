// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Encrypted object and personal-device directory tests.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::unnecessary_mut_passed,
    reason = "tests use concise fixture assertions"
)]

use net_access::{
    ContentMode, DeviceDirectory, DeviceEntry, EncryptionKeyPair, KeyPair, ObjectDocument,
    ObjectMetadata, Recipient, RecipientKey,
};

fn metadata(length: u64) -> ObjectMetadata {
    ObjectMetadata {
        filename: "photo.jpg".into(),
        media_type: "image/jpeg".into(),
        length,
    }
}

fn recipient_keys(keys: &[&EncryptionKeyPair]) -> Vec<RecipientKey> {
    keys.iter()
        .map(|key| RecipientKey {
            key_id: key.key_id().to_owned(),
            key: key.public_key().unwrap(),
        })
        .collect()
}

#[test]
fn enrolled_devices_open_an_object_but_a_relay_cannot() {
    let sender = KeyPair::generate().unwrap();
    let identity = KeyPair::generate().unwrap();
    let laptop = EncryptionKeyPair::generate().unwrap();
    let phone = EncryptionKeyPair::generate().unwrap();
    let relay = EncryptionKeyPair::generate().unwrap();
    let directory = DeviceDirectory::create(
        &identity,
        1,
        vec![
            DeviceEntry {
                device_id: "laptop".into(),
                encryption_key: laptop.public_key().unwrap(),
            },
            DeviceEntry {
                device_id: "phone".into(),
                encryption_key: phone.public_key().unwrap(),
            },
        ],
    )
    .unwrap();
    directory.verify().unwrap();
    assert_eq!(directory.body.devices.len(), 2);
    let keys: Vec<RecipientKey> = directory
        .body
        .devices
        .iter()
        .map(|device| RecipientKey {
            key_id: device.encryption_key.key_id().unwrap(),
            key: device.encryption_key.clone(),
        })
        .collect();
    let plaintext = vec![42_u8; 2 * 1024 * 1024 + 17];
    let object = ObjectDocument::seal(
        &sender,
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: "alice".into(),
        },
        &keys,
        metadata(plaintext.len() as u64),
        &plaintext,
        100,
        500,
    )
    .unwrap();
    object.verify(200).unwrap();
    let opened = object.open(&laptop, 200).unwrap();
    assert_eq!(opened.sender, sender.public_key());
    assert_eq!(opened.plaintext, plaintext);
    assert_eq!(opened.metadata.filename, "photo.jpg");
    assert_eq!(object.open(&phone, 200).unwrap().plaintext, plaintext);
    assert!(object.open(&relay, 200).is_err());
}

#[test]
fn tampering_with_content_manifest_or_identity_fails_before_returning_bytes() {
    let sender = KeyPair::generate().unwrap();
    let laptop = EncryptionKeyPair::generate().unwrap();
    let key = laptop.public_key().unwrap();
    let object = ObjectDocument::seal(
        &sender,
        Recipient {
            mode: ContentMode::ServiceTerminated,
            mailbox: "files".into(),
        },
        &[RecipientKey {
            key_id: key.key_id().unwrap(),
            key,
        }],
        metadata(4),
        b"data",
        100,
        500,
    )
    .unwrap();
    let mut changed_chunk = object.clone();
    changed_chunk.body.chunks[0].ciphertext[20] ^= 1;
    assert!(changed_chunk.open(&laptop, 200).is_err());
    let mut changed_metadata = object.clone();
    changed_metadata.body.manifest.ciphertext[20] ^= 1;
    assert!(changed_metadata.open(&laptop, 200).is_err());
    let mut changed_recipient = object.clone();
    changed_recipient.body.recipient.mailbox = "somewhere-else".into();
    assert!(changed_recipient.open(&laptop, 200).is_err());
    let mut changed_id = object;
    changed_id.id = net_access::ObjectId::from_bytes(vec![0; 48]).unwrap();
    assert!(changed_id.verify(200).is_err());
}

#[test]
fn expired_objects_are_rejected() {
    let sender = KeyPair::generate().unwrap();
    let laptop = EncryptionKeyPair::generate().unwrap();
    let object = ObjectDocument::seal(
        &sender,
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: "alice".into(),
        },
        &recipient_keys(&[&laptop]),
        metadata(4),
        b"data",
        100,
        200,
    )
    .unwrap();
    assert!(object.verify(200).is_err());
    assert!(object.open(&laptop, 200).is_err());
}

#[test]
fn directory_version_bounds_and_duplicate_devices_are_rejected() {
    let identity = KeyPair::generate().unwrap();
    let laptop = EncryptionKeyPair::generate().unwrap();
    assert!(
        DeviceDirectory::create(
            &identity,
            1,
            vec![DeviceEntry {
                device_id: "same".into(),
                encryption_key: laptop.public_key().unwrap(),
            }]
        )
        .is_ok()
    );
    assert!(
        DeviceDirectory::create(
            &identity,
            1,
            vec![
                DeviceEntry {
                    device_id: "same".into(),
                    encryption_key: laptop.public_key().unwrap(),
                },
                DeviceEntry {
                    device_id: "same".into(),
                    encryption_key: laptop.public_key().unwrap(),
                },
            ]
        )
        .is_err()
    );
}
