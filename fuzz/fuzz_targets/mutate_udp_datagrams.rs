//! Fuzz target: mutate arbitrary UDP-like datagrams through transport decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_transport_proto::{ControlFrame, Plane};

fuzz_target!(|data: &[u8]| {
    let _ = Plane::from_alpn(data);
    let _ = ControlFrame::decode(data);
    if data.len() >= 2 {
        let mut mutated = data.to_vec();
        let index = usize::from(data[0]) % mutated.len();
        mutated[index] ^= data[1].rotate_right(1);
        let _ = ControlFrame::decode(&mutated);
        let truncated_len = usize::from(data[1]) % mutated.len();
        let _ = ControlFrame::decode(&mutated[..truncated_len]);
    }
});
