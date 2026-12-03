// SPDX-License-Identifier: MIT OR Apache-2.0
/** Pure display helpers. No DOM, no network, so they run under `node --test`. */

/** A takeoff in one of these states may still change, so the UI keeps polling it. */
export const IN_FLIGHT = ["pending", "running"];

/** @param {string} status @returns {boolean} */
export function isInFlight(status) {
  return IN_FLIGHT.includes(status);
}

/** @param {string} status @returns {string} */
export function statusLabel(status) {
  switch (status) {
    case "pending":
      return "Pending";
    case "running":
      return "Running";
    case "completed":
      return "Completed";
    case "failed":
      return "Failed";
    default:
      return status;
  }
}

/**
 * Quantities are shown with up to three decimals and carry only their unit.
 * @param {number} value
 * @returns {string}
 */
export function formatQuantity(value) {
  if (typeof value !== "number" || !Number.isFinite(value)) return "—";
  return value.toLocaleString("en-US", { maximumFractionDigits: 3 });
}

/**
 * Server times are unix seconds.
 * @param {number | null | undefined} seconds
 * @returns {string}
 */
export function formatTime(seconds) {
  if (typeof seconds !== "number") return "—";
  return new Date(seconds * 1000).toLocaleString("en-US");
}

/** Short id for tables. Full ids stay in the title attribute. @param {string} id */
export function shortId(id) {
  return typeof id === "string" && id.length > 8 ? `${id.slice(0, 8)}…` : String(id ?? "");
}

/**
 * Sort order for result tables: element, then unit, so the same element stays together.
 * @template {{ element_id: string, unit: string }} T
 * @param {T[]} items
 * @returns {T[]}
 */
export function sortQuantities(items) {
  return [...items].sort(
    (a, b) => a.element_id.localeCompare(b.element_id) || a.unit.localeCompare(b.unit),
  );
}

/**
 * Audit events for one quantity, oldest first.
 * @template {{ quantity_id: string, changed_at: number }} T
 * @param {T[]} events
 * @param {string} quantityId
 * @returns {T[]}
 */
export function auditFor(events, quantityId) {
  return events
    .filter((e) => e.quantity_id === quantityId)
    .sort((a, b) => a.changed_at - b.changed_at);
}

/**
 * Takeoffs that can be compared: both sides must be completed (server answers 409 otherwise).
 * @template {{ status: string }} T
 * @param {T[]} takeoffs
 * @returns {T[]}
 */
export function comparable(takeoffs) {
  return takeoffs.filter((t) => t.status === "completed");
}

/**
 * Short label for a takeoff in a picker.
 * @param {{ id: string, status: string, created_at: number }} t
 * @returns {string}
 */
export function takeoffLabel(t) {
  return `${formatTime(t.created_at)} · ${statusLabel(t.status)} · ${shortId(t.id)}`;
}
