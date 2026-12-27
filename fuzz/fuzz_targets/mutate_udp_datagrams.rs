// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target: mutate real noq-proto packets inside UDP datagrams/coalesced
//! batches, including long/short headers and datagram boundary truncation.
#![no_main]

use bytes::BytesMut;
use libfuzzer_sys::fuzz_target;
use noq_proto::{FixedLengthConnectionIdParser, PartialDecode};

fn decode_datagram(bytes: BytesMut) {
    let parser = FixedLengthConnectionIdParser::new(8);
    let mut next = Some(bytes);
    let mut steps = 0_usize;
    while let Some(datagram) = next.take() {
        steps = steps.saturating_add(1);
        if steps > 8 {
            break;
        }
        match PartialDecode::new(datagram, &parser, &[1, 2, 3], false) {
            Ok((decoded, remaining)) => {
                let _cid = decoded.dst_cid();
                let _len = decoded.len();
                next = remaining;
            }
            Err(_) => break,
        }
    }
}

fuzz_target!(|data: &[u8]| {
    decode_datagram(BytesMut::from(data));
    if data.len() >= 2 {
        let mut mutated = data.to_vec();
        let index = usize::from(data[0]) % mutated.len();
        mutated[index] ^= data[1].rotate_right(1);
        decode_datagram(BytesMut::from(mutated.as_slice()));
        let truncation = usize::from(data[1]) % (mutated.len() + 1);
        decode_datagram(BytesMut::from(&mutated[..truncation]));
    }
});
