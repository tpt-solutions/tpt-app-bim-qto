// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Side-panel data for one quantity: its provenance, the measurement it came from
 * (matched on id), and the audit events that name it. Pure lookups, no computation.
 */

/** @typedef {import('./types.js').Quantity} Quantity */
/** @typedef {import('./types.js').Measurement} Measurement */
/** @typedef {import('./types.js').AuditEvent} AuditEvent */
/** @typedef {import('./types.js').Provenance} Provenance */

/**
 * @typedef {Object} QuantityDetail
 * @property {Quantity} quantity
 * @property {Provenance | null} provenance
 * @property {Measurement | null} measurement The measurement whose id equals provenance.measurement_id.
 * @property {AuditEvent[]} audit Events for this quantity, oldest first.
 */

/**
 * @param {Quantity} quantity
 * @param {Measurement[]} measurements
 * @param {AuditEvent[]} auditItems All audit events for the takeoff.
 * @returns {QuantityDetail}
 */
export function buildQuantityDetail(quantity, measurements, auditItems) {
  const provenance = quantity.provenance ?? null;
  const measurement = provenance
    ? measurements.find((m) => m.id === provenance.measurement_id) ?? null
    : null;
  const audit = auditItems
    .filter((e) => e.quantity_id === quantity.id)
    .sort((x, y) => x.changed_at - y.changed_at);
  return { quantity, provenance, measurement, audit };
}
