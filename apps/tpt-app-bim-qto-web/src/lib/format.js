// SPDX-License-Identifier: MIT OR Apache-2.0
/** Display helpers for quantities and timestamps. Units are shown beside values; no symbol prefix. */

/**
 * @param {unknown} value
 * @returns {string} Up to 4 decimal places, or an em dash when the value is not a finite number.
 */
export function formatNumber(value) {
  if (typeof value !== "number" || !Number.isFinite(value)) return "—";
  return value.toLocaleString("en-US", { maximumFractionDigits: 4 });
}

/**
 * The API sends epoch seconds for timestamps such as created_at. Provenance
 * computed_at may already be a string, which is returned as it is.
 * @param {unknown} value
 * @returns {string}
 */
export function formatTime(value) {
  if (typeof value === "number" && Number.isFinite(value)) {
    return new Date(value * 1000).toISOString().replace("T", " ").slice(0, 16) + " UTC";
  }
  if (typeof value === "string" && value !== "") return value;
  return "—";
}
