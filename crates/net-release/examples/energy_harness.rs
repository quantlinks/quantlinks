// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Reproducible energy-per-delivered-byte harness using deterministic airtime
//! and energy models; intended for optional target-hardware author runs.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::format_push_string,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "measurement example emits author-run energy budget metadata without CI thresholds"
)]

use net_air::{AirtimeModel, EnergyModel, MIN_LINK_RATE_BPS};

fn main() {
    let output = std::env::args().nth(1);
    let airtime = AirtimeModel::new(MIN_LINK_RATE_BPS).expect("five-bps airtime model");
    let energy = EnergyModel::new(100, 50).expect("energy model");
    let mut samples = String::new();
    for bytes in [32_usize, 64, 128, 255] {
        let airtime_ms = airtime.airtime_ms(bytes).expect("airtime predicted");
        let energy_uj = energy.tx_energy_uj(airtime_ms).expect("energy predicted");
        let per_byte_uj_x1000 = energy_uj.saturating_mul(1_000) / u64::try_from(bytes).unwrap_or(1);
        if !samples.is_empty() {
            samples.push(',');
        }
        samples.push_str(&format!(
            "{{\"bytes\": {bytes}, \"airtime_ms\": {airtime_ms}, \"energy_uj\": {energy_uj}, \"energy_nuj_per_byte\": {per_byte_uj_x1000}}}"
        ));
    }
    let json = format!(
        "{{\n  \"schema\": \"quantlinks-energy-per-delivered-byte-v1\",\n  \"author_run\": true,\n  \"threshold_enforced\": false,\n  \"energy_model\": {{\"tx_mw\": 100, \"rx_mw\": 50, \"link_rate_bps\": {MIN_LINK_RATE_BPS}}},\n  \"samples\": [{samples}],\n  \"note\": \"MODEL-DERIVED AUTHOR RUN; PAIR WITH TARGET-HARDWARE RADIO MEASUREMENTS BEFORE CLAIMING FIELD ENERGY\"\n}}\n"
    );
    if let Some(path) = output {
        std::fs::write(path, json).expect("write energy report");
    } else {
        print!("{json}");
    }
}
