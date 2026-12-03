// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import { elementsByNode, nodeIndexOf, quantitiesForElement } from "../src/lib/viewer.js";

const elements = [
  { index: 0, element: "e-wall", name: "W-01", category: "Wall" },
  { index: 1, element: "e-slab", name: "S-01", category: "Slab" },
];

test("elementsByNode keys elements by glTF node index", () => {
  assert.equal(elementsByNode(elements).get(1).element, "e-slab");
  assert.equal(elementsByNode(elements).get(5), undefined);
});

test("nodeIndexOf walks up from a mesh to the node that has an association", () => {
  const node = { parent: null };
  const mesh = { parent: node };
  const lookup = (obj) => (obj === node ? { nodes: 0 } : undefined);
  assert.equal(nodeIndexOf(mesh, lookup), 0);
});

test("nodeIndexOf returns null when no ancestor is a glTF node", () => {
  const scene = { parent: null };
  assert.equal(nodeIndexOf({ parent: scene }, () => undefined), null);
});

test("quantitiesForElement returns only rows for that element", () => {
  const rows = [
    { element_id: "e-wall", quantity: 42 },
    { element_id: "e-slab", quantity: 10 },
    { element_id: "e-wall", quantity: 3 },
  ];
  assert.deepEqual(quantitiesForElement(rows, "e-wall"), [rows[0], rows[2]]);
  assert.deepEqual(quantitiesForElement(rows, "missing"), []);
});
