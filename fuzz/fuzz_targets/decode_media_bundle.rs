// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for media bundle, transcript metadata, and frame decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_media::{MediaBundle, MediaFrame, MediaTranscript};

fuzz_target!(|data: &[u8]| {
    if let Ok(bundle) = MediaBundle::decode(data) {
        drop(bundle.decode_payload());
        if let Ok(encoded) = bundle.encode() {
            drop(MediaBundle::decode(&encoded));
        }
    }
    if let Ok(transcript) = MediaTranscript::decode(data) {
        if let Ok(encoded) = transcript.encode() {
            drop(MediaTranscript::decode(&encoded));
        }
    }
    if let Ok(frame) = MediaFrame::decode(data) {
        if let Ok(encoded) = frame.encode() {
            drop(MediaFrame::decode(&encoded));
        }
    }
});
