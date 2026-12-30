// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for E0 parcel, SCHC, and resource transfer frame parsing.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_constrained::{Parcel, ParcelFrame, SchcParcelFrame};
use net_resource::{ResourceChunk, ResourceFrame, ResourceOffer, ResourceReceiver};

fn resource(bytes: &[u8]) {
    if let Ok(frame) = ResourceFrame::decode(bytes) {
        // Empty chunks decode but never encode.
        if let Ok(encoded) = frame.encode() {
            assert_eq!(encoded, bytes, "resource frames must be canonical");
            assert_eq!(ResourceFrame::decode(&encoded).as_ref(), Ok(&frame));
        }
        if let ResourceFrame::DescribedOffer { offer, descriptor } = frame {
            assert!(descriptor.validate().is_ok());
            assert!(offer.verify(bytes).is_err());
            let id = offer.id;
            if let Ok(mut receiver) = ResourceReceiver::new(offer) {
                drop(receiver.accept_chunk(&ResourceChunk {
                    id,
                    index: 0,
                    data: bytes.iter().copied().take(128).collect(),
                }));
                drop(receiver.missing_batch(8));
            }
        }
    }
}

fuzz_target!(|data: &[u8]| {
    if let Ok(frame) = ParcelFrame::decode(data) {
        if let Ok(encoded) = frame.encode() {
            let _ = ParcelFrame::decode(&encoded);
        }
    }
    if let Ok(frame) = SchcParcelFrame::decode(data) {
        if let Ok(encoded) = frame.encode() {
            let _ = SchcParcelFrame::decode(&encoded);
        }
    }
    if let Ok(parcel) = Parcel::decode(data) {
        if let Ok(encoded) = parcel.encode() {
            let _ = Parcel::decode(&encoded);
        }
    }
    resource(data);
    // Supply the magic, and then a valid offer, so inputs reach new frames.
    let mut framed = b"QLR1".to_vec();
    framed.extend_from_slice(data);
    resource(&framed);
    if let Ok(offer) = ResourceOffer::new(b"seed", 128)
        && let Ok(encoded) = offer.encode()
    {
        let mut described = b"QLR1\x06".to_vec();
        described.extend_from_slice(&encoded);
        described.push(1);
        described.extend_from_slice(data);
        resource(&described);
        // Also frame the input as well-formed fields to reach validation.
        let mut fields = described[..described.len() - data.len()].to_vec();
        fields.extend_from_slice(&[7; 16]);
        fields.push(data.first().map_or(0, |b| b % 5));
        let mut parts = data.get(1..).unwrap_or(&[]).splitn(3, |b| *b == b'|');
        for fallback in [&b"a.txt"[..], b"text/plain", b""] {
            let part = parts.next().unwrap_or(fallback);
            let part = &part[..part.len().min(255)];
            fields.push(u8::try_from(part.len()).unwrap_or(0));
            fields.extend_from_slice(part);
        }
        resource(&fields);
    }
});
