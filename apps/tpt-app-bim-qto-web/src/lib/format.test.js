// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import { formatNumber, formatTime } from "./format.js";

test("numbers show up to four decimals, with a dash for non-numbers", () => {
  assert.equal(formatNumber(42), "42");
  assert.equal(formatNumber(1234.5), "1,234.5");
  assert.equal(formatNumber(0.123456), "0.1235");
  assert.equal(formatNumber(Number.NaN), "—");
  assert.equal(formatNumber(null), "—");
});

test("epoch-second timestamps render in UTC, strings pass through", () => {
  assert.equal(formatTime(1700000000), "2023-11-14 22:13 UTC");
  assert.equal(formatTime("2026-01-01T00:00:00Z"), "2026-01-01T00:00:00Z");
  assert.equal(formatTime(null), "—");
});
