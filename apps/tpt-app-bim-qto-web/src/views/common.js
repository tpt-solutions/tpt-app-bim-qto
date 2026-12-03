// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Small render helpers shared by the views. These are plain functions, not components: `h` turns
 * zero-argument function props into getters, so signals must be read inside the views' own
 * closures, not passed as props.
 */
import h from "solid-js/h";
import { ApiFailure } from "../takeoff-api.js";

/**
 * @param {() => string} getMessage
 * @returns {() => any} renders an alert line when the message is non-empty
 */
export function errorLine(getMessage) {
  return () => {
    const message = getMessage();
    return message ? h("p", { class: "error", role: "alert" }, message) : null;
  };
}

/** @param {string} text */
export function note(text) {
  return h("p", { class: "muted" }, text);
}

/** @param {unknown} e @returns {string} */
export function describe(e) {
  if (e instanceof ApiFailure) return `${e.message} (${e.code})`;
  return e instanceof Error ? e.message : String(e);
}
