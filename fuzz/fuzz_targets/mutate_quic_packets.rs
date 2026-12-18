//! Fuzz target: mutate QUIC control-stream frames and reject malformed inputs.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_transport_proto::{ControlFrame, Plane};

fuzz_target!(|data: &[u8]| {
    let mut frame = ControlFrame::VersionOffer {
        min_version: 1,
        max_version: 3,
    }
    .encode()
    .unwrap_or_default();
    if !data.is_empty() {
        let index = usize::from(data[0]) % frame.len();
        frame[index] ^= data[0].rotate_left(1);
        if let Ok(decoded) = ControlFrame::decode(&frame) {
            if let Ok(reencoded) = decoded.encode() {
                assert_eq!(ControlFrame::decode(&reencoded), Ok(decoded));
            }
        }
    }
    let _ = Plane::from_alpn(data);
    let _ = ControlFrame::decode(data);
});
