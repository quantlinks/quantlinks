// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for capability token/chain/bundle decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_auth::{
    decode_e1_session_chain, Delegation, E0Grant, InvocationBinding, RevocationBundle,
};

fuzz_target!(|data: &[u8]| {
    if let Ok(token) = Delegation::decode(data)
        && let Ok(encoded) = token.encode()
    {
        let decoded = Delegation::decode(&encoded).expect("encoded token must decode");
        assert_eq!(decoded, token);
    }
    let _ = InvocationBinding::decode(data);
    let _ = RevocationBundle::decode(data);
    let _ = E0Grant::decode(data);
    let _ = decode_e1_session_chain(data);
});
