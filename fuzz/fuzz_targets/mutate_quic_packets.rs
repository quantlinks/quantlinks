// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target: mutate real noq-proto QUIC packets and coalesced datagrams.
#![no_main]

use bytes::BytesMut;
use libfuzzer_sys::fuzz_target;
use noq_proto::{FixedLengthConnectionIdParser, PartialDecode};

fn inspect(bytes: BytesMut) {
    let parser = FixedLengthConnectionIdParser::new(8);
    if let Ok((decoded, remaining)) = PartialDecode::new(bytes, &parser, &[1, 2, 3], false) {
        let _cid = decoded.dst_cid();
        let _len = decoded.len();
        if let Some(tail) = remaining {
            let parser = FixedLengthConnectionIdParser::new(4);
            drop(PartialDecode::new(tail, &parser, &[1], false));
        }
    }
}

fuzz_target!(|data: &[u8]| {
    inspect(BytesMut::from(data));
    if !data.is_empty() {
        let mut mutated = data.to_vec();
        let index = usize::from(data[0]) % mutated.len();
        mutated[index] ^= data[0].rotate_left(1);
        if data.len() > 1 {
            let tail = BytesMut::from(mutated.as_slice());
            inspect(tail);
        }
        inspect(BytesMut::from(mutated.as_slice()));
    }
});
