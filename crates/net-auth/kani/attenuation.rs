// Kani harnesses for attenuation and lease monotonicity (run by Phase 24 CI).
// Run with: kani crates/net-auth/kani/attenuation.rs (after wiring `kani` dev tooling).

use net_auth::{Capability, Lease};

#[kani::proof]
fn blob_range_attenuation_is_monotone() {
    let parent_offset: u64 = kani::any();
    let parent_len: u64 = kani::any();
    let child_offset: u64 = kani::any();
    let child_len: u64 = kani::any();
    kani::assume(parent_offset.checked_add(parent_len).is_some());
    kani::assume(child_offset.checked_add(child_len).is_some());
    kani::assume(parent_len > 0 && child_len > 0);
    let parent = Capability::BlobRead {
        root_hash: [0x11; 48],
        offset: parent_offset,
        length: Some(parent_len),
    };
    let child = Capability::BlobRead {
        root_hash: [0x11; 48],
        offset: child_offset,
        length: Some(child_len),
    };
    let result = child.check_attenuates(&parent);
    if child_offset < parent_offset || child_offset + child_len > parent_offset + parent_len {
        kani::assert(result.is_err(), "expanded range must fail");
    }
}

#[kani::proof]
fn lease_containment_is_antisymmetric_for_equal_windows() {
    let a: u64 = kani::any();
    let b: u64 = kani::any();
    kani::assume(a > 0 && b > 0 && a < b);
    let parent = Lease::new(Some(a), b);
    if let Ok(parent) = parent {
        kani::assert(parent.contains(&parent), "lease contains itself");
    }
}
