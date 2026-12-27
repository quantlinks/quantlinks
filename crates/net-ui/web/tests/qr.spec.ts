// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import { expect, test } from "@playwright/test";
import { encodeQr } from "../src/qr";

test.describe("QR encoder geometry", () => {
  test("uses standard version sizes for long pairing links", () => {
    const link = "p2p://contact?peer=lunar-ops&name=Lunar%20Ops&endpoint=2e7c9a1b4d5e6f708192a3b4c5d6e7f8";
    expect(encodeQr(link).length).toBe(17 + 4 * 6);
    expect(encodeQr("a".repeat(213)).length).toBe(17 + 4 * 10);
    expect(() => encodeQr("a".repeat(214))).toThrow("qr-payload-too-large");
  });
});
