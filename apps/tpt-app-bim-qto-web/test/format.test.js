// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  auditFor,
  comparable,
  formatQuantity,
  isInFlight,
  shortId,
  sortQuantities,
  statusLabel,
} from "../src/format.js";

test("only pending and running takeoffs are in flight", () => {
  assert.equal(isInFlight("pending"), true);
  assert.equal(isInFlight("running"), true);
  assert.equal(isInFlight("completed"), false);
  assert.equal(isInFlight("failed"), false);
});

test("status labels cover every server status and pass unknown ones through", () => {
  assert.equal(statusLabel("pending"), "Pending");
  assert.equal(statusLabel("running"), "Running");
  assert.equal(statusLabel("completed"), "Completed");
  assert.equal(statusLabel("failed"), "Failed");
  assert.equal(statusLabel("weird"), "weird");
});

test("quantities keep up to three decimals and carry no symbol prefix", () => {
  assert.equal(formatQuantity(42), "42");
  assert.equal(formatQuantity(1.23456), "1.235");
  assert.equal(formatQuantity(1234.5), "1,234.5");
  assert.equal(formatQuantity(NaN), "—");
  assert.equal(formatQuantity(undefined), "—");
});

test("short ids truncate long ids and keep short ones", () => {
  assert.equal(shortId("0123456789abcdef"), "01234567…");
  assert.equal(shortId("abc"), "abc");
});

test("quantities sort by element, then unit, without mutating the input", () => {
  const input = [
    { element_id: "e2", unit: "m3" },
    { element_id: "e1", unit: "m3" },
    { element_id: "e1", unit: "m2" },
  ];
  const sorted = sortQuantities(input);
  assert.deepEqual(
    sorted.map((q) => `${q.element_id}/${q.unit}`),
    ["e1/m2", "e1/m3", "e2/m3"],
  );
  assert.equal(input[0].element_id, "e2");
});

test("audit events are filtered to one quantity and ordered oldest first", () => {
  const events = [
    { quantity_id: "q1", changed_at: 30, kind: "adjusted" },
    { quantity_id: "q2", changed_at: 10, kind: "created" },
    { quantity_id: "q1", changed_at: 20, kind: "created" },
  ];
  assert.deepEqual(
    auditFor(events, "q1").map((e) => e.kind),
    ["created", "adjusted"],
  );
  assert.deepEqual(auditFor(events, "missing"), []);
});

test("only completed takeoffs can be compared", () => {
  const list = [{ status: "completed" }, { status: "running" }, { status: "failed" }];
  assert.deepEqual(comparable(list), [{ status: "completed" }]);
});
