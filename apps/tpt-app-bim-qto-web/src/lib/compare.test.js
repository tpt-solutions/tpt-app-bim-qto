// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import { buildSideBySide, shapeDiff } from "./compare.js";

/** @param {string} element_id @param {string} unit @param {number} quantity */
const q = (element_id, unit, quantity) => ({
  id: `${element_id}-${unit}`,
  element_id,
  unit,
  quantity,
  classification: "wall",
});

test("side-by-side marks added, removed, changed and unchanged rows", () => {
  const rows = buildSideBySide(
    [q("e1", "m2", 10), q("e2", "m2", 5), q("e3", "m3", 1)],
    [q("e1", "m2", 10), q("e2", "m2", 6), q("e4", "m2", 2)],
  );
  const byId = Object.fromEntries(rows.map((r) => [r.element_id, r]));
  assert.equal(byId.e1.status, "unchanged");
  assert.equal(byId.e2.status, "changed");
  assert.equal(byId.e3.status, "removed");
  assert.equal(byId.e3.to, null);
  assert.equal(byId.e4.status, "added");
  assert.equal(byId.e4.from, null);
});

test("the same element in different units is two rows", () => {
  const rows = buildSideBySide([q("e1", "m2", 3), q("e1", "m3", 1)], [q("e1", "m2", 3)]);
  assert.equal(rows.length, 2);
  assert.deepEqual(rows.map((r) => r.status), ["unchanged", "removed"]);
});

test("quantities sharing a key are summed", () => {
  const rows = buildSideBySide([q("e1", "m2", 2), q("e1", "m2", 3)], [q("e1", "m2", 5)]);
  assert.equal(rows[0].from, 5);
  assert.equal(rows[0].status, "unchanged");
});

test("side-by-side rows are sorted by element then unit", () => {
  const rows = buildSideBySide([q("b", "m2", 1), q("a", "m3", 1), q("a", "m2", 1)], []);
  assert.deepEqual(rows.map((r) => `${r.element_id}/${r.unit}`), ["a/m2", "a/m3", "b/m2"]);
});

test("shapeDiff counts and orders changed, added, removed", () => {
  const shaped = shapeDiff({
    takeoff_id: "a",
    with: "b",
    added: [{ element_id: "e9", unit: "m2", to: 4 }],
    removed: [{ element_id: "e8", unit: "m2", from: 3 }],
    changed: [{ element_id: "e1", unit: "m2", from: 40, to: 42 }],
    unchanged: 7,
  });
  assert.deepEqual(shaped.counts, { added: 1, removed: 1, changed: 1, unchanged: 7 });
  assert.deepEqual(shaped.rows, [
    { kind: "changed", element_id: "e1", unit: "m2", from: 40, to: 42, delta: 2 },
    { kind: "added", element_id: "e9", unit: "m2", from: null, to: 4, delta: 4 },
    { kind: "removed", element_id: "e8", unit: "m2", from: 3, to: null, delta: -3 },
  ]);
  assert.equal(shaped.takeoffId, "a");
  assert.equal(shaped.with, "b");
});

test("shapeDiff tolerates missing lists", () => {
  const shaped = shapeDiff(/** @type {any} */ ({ takeoff_id: "a", with: "b", unchanged: 0 }));
  assert.deepEqual(shaped.counts, { added: 0, removed: 0, changed: 0, unchanged: 0 });
  assert.deepEqual(shaped.rows, []);
});
