// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Shaping for version comparison. Quantities are matched by (element_id, unit),
 * as the server's compare endpoint does. Nothing here recomputes a quantity:
 * it only lines up values the server already produced.
 */

/** @typedef {import('./types.js').Quantity} Quantity */
/** @typedef {import('./types.js').CompareResponse} CompareResponse */

/**
 * @typedef {"added"|"removed"|"changed"|"unchanged"} DiffKind
 */

/**
 * @typedef {Object} SideBySideRow
 * @property {string} element_id
 * @property {string} unit
 * @property {number | null} from Value in this takeoff, or null when absent.
 * @property {number | null} to Value in the other takeoff, or null when absent.
 * @property {DiffKind} status
 */

/**
 * @typedef {Object} DiffRow
 * @property {"added"|"removed"|"changed"} kind
 * @property {string} element_id
 * @property {string} unit
 * @property {number | null} from
 * @property {number | null} to
 * @property {number | null} delta `to - from`, using 0 for a missing side.
 */

/**
 * @param {Quantity[]} quantities
 * @returns {Map<string, {element_id: string, unit: string, value: number}>}
 */
function sumByKey(quantities) {
  /** @type {Map<string, {element_id: string, unit: string, value: number}>} */
  const map = new Map();
  for (const q of quantities) {
    const key = JSON.stringify([q.element_id, q.unit]);
    const hit = map.get(key);
    if (hit) {
      hit.value += q.quantity;
    } else {
      map.set(key, { element_id: q.element_id, unit: q.unit, value: q.quantity });
    }
  }
  return map;
}

/**
 * Join two takeoffs' quantities into one row per (element_id, unit).
 * Quantities that share a key are summed. This is a display choice; the server's
 * compare endpoint is the source of truth for the counts.
 * Status follows the compare semantics: "added" means present only in the other
 * takeoff, and "removed" means present only in this one.
 * @param {Quantity[]} thisQuantities
 * @param {Quantity[]} otherQuantities
 * @returns {SideBySideRow[]}
 */
export function buildSideBySide(thisQuantities, otherQuantities) {
  const a = sumByKey(thisQuantities);
  const b = sumByKey(otherQuantities);
  const keys = new Set([...a.keys(), ...b.keys()]);
  /** @type {SideBySideRow[]} */
  const rows = [];
  for (const key of keys) {
    const left = a.get(key);
    const right = b.get(key);
    const from = left ? left.value : null;
    const to = right ? right.value : null;
    const element_id = (left ?? right).element_id;
    const unit = (left ?? right).unit;
    /** @type {DiffKind} */
    let status = "unchanged";
    if (from === null) status = "added";
    else if (to === null) status = "removed";
    else if (from !== to) status = "changed";
    rows.push({ element_id, unit, from, to, status });
  }
  rows.sort((x, y) => x.element_id.localeCompare(y.element_id) || x.unit.localeCompare(y.unit));
  return rows;
}

/**
 * Turn a compare response into a list for the diff view, plus the counts.
 * Order: changed, added, removed. Unchanged rows are counted only.
 * @param {CompareResponse} compare
 * @returns {{takeoffId: string, with: string, counts: {added: number, removed: number, changed: number, unchanged: number}, rows: DiffRow[]}}
 */
export function shapeDiff(compare) {
  const added = compare.added ?? [];
  const removed = compare.removed ?? [];
  const changed = compare.changed ?? [];

  /** @type {DiffRow[]} */
  const rows = [
    ...changed.map((c) => ({
      kind: /** @type {const} */ ("changed"),
      element_id: c.element_id,
      unit: c.unit,
      from: c.from,
      to: c.to,
      delta: c.to - c.from,
    })),
    ...added.map((a) => ({
      kind: /** @type {const} */ ("added"),
      element_id: a.element_id,
      unit: a.unit,
      from: null,
      to: a.to,
      delta: a.to,
    })),
    ...removed.map((r) => ({
      kind: /** @type {const} */ ("removed"),
      element_id: r.element_id,
      unit: r.unit,
      from: r.from,
      to: null,
      delta: -r.from,
    })),
  ];

  return {
    takeoffId: compare.takeoff_id,
    with: compare.with,
    counts: {
      added: added.length,
      removed: removed.length,
      changed: changed.length,
      unchanged: compare.unchanged ?? 0,
    },
    rows,
  };
}
