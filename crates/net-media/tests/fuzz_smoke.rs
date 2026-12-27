// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for media bundle, transcript, and frame decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted media decoders"
)]

use net_media::{MediaBundle, MediaFrame, MediaTranscript};

#[test]
fn media_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x6d65_6469_612d_6675_u64;
    for _ in 0..1_500_u32 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let len = usize::try_from(state & 0x1ff).unwrap();
        let mut bytes = Vec::with_capacity(len);
        let mut next = state;
        for _ in 0..len {
            next = next.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            bytes.push(u8::try_from((next >> 32) & 0xff).unwrap());
        }
        if let Ok(bundle) = MediaBundle::decode(&bytes) {
            drop(bundle.decode_payload());
            if let Ok(encoded) = bundle.encode() {
                drop(MediaBundle::decode(&encoded));
            }
        }
        if let Ok(transcript) = MediaTranscript::decode(&bytes)
            && let Ok(encoded) = transcript.encode()
        {
            drop(MediaTranscript::decode(&encoded));
        }
        if let Ok(frame) = MediaFrame::decode(&bytes)
            && let Ok(encoded) = frame.encode()
        {
            drop(MediaFrame::decode(&encoded));
        }
        let mut mutated = bytes.clone();
        if let Some(first) = mutated.first_mut() {
            *first ^= 0xff;
        }
        drop(MediaBundle::decode(&mutated));
        drop(MediaTranscript::decode(&mutated));
        drop(MediaFrame::decode(&mutated));
    }
}
