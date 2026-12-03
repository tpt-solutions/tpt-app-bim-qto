// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import { buildQuantityDetail } from "./provenance.js";

const quantity = {
  id: "q1",
  element_id: "e1",
  classification: "wall",
  quantity: 42,
  unit: "m2",
  provenance: { measurement_id: "m1", rule_id: "r1", computed_at: "2026-01-01T00:00:00Z" },
};

const measurements = [
  { id: "m0", takeoff_id: "t", element_id: "e0", classification: "wall", value: 1, unit: "m2", rule_id: "r1", measured_at: 1 },
  { id: "m1", takeoff_id: "t", element_id: "e1", classification: "wall", value: 42, unit: "m2", rule_id: "r1", measured_at: 2 },
];

test("detail matches the measurement on provenance.measurement_id", () => {
  const detail = buildQuantityDetail(quantity, measurements, []);
  assert.equal(detail.measurement?.id, "m1");
  assert.equal(detail.provenance?.rule_id, "r1");
});

test("audit is filtered by quantity_id and sorted oldest first", () => {
  const audit = [
    { id: "a2", takeoff_id: "t", quantity_id: "q1", kind: "adjusted", old_value: 40, new_value: 42, changed_by: "u", changed_at: 20 },
    { id: "a3", takeoff_id: "t", quantity_id: "q2", kind: "created", old_value: null, new_value: 9, changed_by: "u", changed_at: 5 },
    { id: "a1", takeoff_id: "t", quantity_id: "q1", kind: "created", old_value: null, new_value: 40, changed_by: "u", changed_at: 10 },
  ];
  const detail = buildQuantityDetail(quantity, measurements, audit);
  assert.deepEqual(detail.audit.map((e) => e.id), ["a1", "a2"]);
});

test("a quantity without provenance has no measurement", () => {
  const bare = { ...quantity, provenance: undefined };
  const detail = buildQuantityDetail(bare, measurements, []);
  assert.equal(detail.provenance, null);
  assert.equal(detail.measurement, null);
});

test("an unknown measurement id gives null, not another row", () => {
  const detail = buildQuantityDetail({ ...quantity, provenance: { ...quantity.provenance, measurement_id: "nope" } }, measurements, []);
  assert.equal(detail.measurement, null);
});
