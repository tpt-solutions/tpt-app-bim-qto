// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Pure state changes for the rule builder. No DOM, no network: every function returns a new array.
 */

/** @typedef {import("./api.js").Rule} Rule */
/** @typedef {import("./api.js").RuleDocument} RuleDocument */
/** @typedef {{ path: string, message: string }} Violation */

/**
 * A rule as the builder edits it. `waste` stays text while the user types, so a half-typed
 * number is not lost; it is converted in `toDocument`.
 * `code` and `note` are optional (ADR 0020). They are sent only when they carry text.
 * @typedef {{ target: string, category: string, waste: string | number, code?: string, note?: string }} EditableRule
 */

/** @param {string} [target] */
export function newRule(target = "concrete") {
  return { target, category: "", waste: "0" };
}

/**
 * @param {EditableRule[]} rules
 * @param {number} index Insert before this index; values past the end append.
 * @param {EditableRule} rule
 */
export function insertRule(rules, index, rule) {
  const at = clamp(index, 0, rules.length);
  return [...rules.slice(0, at), rule, ...rules.slice(at)];
}

/**
 * Move the rule at `from` so it sits at `to` in the final list.
 * @param {EditableRule[]} rules
 * @param {number} from
 * @param {number} to
 */
export function moveRule(rules, from, to) {
  if (!inRange(from, rules.length)) return rules;
  const next = [...rules];
  const [moved] = next.splice(from, 1);
  next.splice(clamp(to, 0, next.length), 0, moved);
  return next;
}

/**
 * @param {EditableRule[]} rules
 * @param {number} index
 */
export function removeRule(rules, index) {
  if (!inRange(index, rules.length)) return rules;
  return rules.filter((_, i) => i !== index);
}

/**
 * @param {EditableRule[]} rules
 * @param {number} index
 * @param {Partial<EditableRule>} patch
 */
export function updateRule(rules, index, patch) {
  if (!inRange(index, rules.length)) return rules;
  return rules.map((r, i) => (i === index ? { ...r, ...patch } : r));
}

/**
 * Convert the editable state to the API document. Waste text that is not a number becomes NaN,
 * which `localProblems` reports before the document is sent.
 * @param {{ name: string, standard: string, rules: EditableRule[] }} state
 * @returns {RuleDocument}
 */
export function toDocument({ name, standard, rules }) {
  return {
    name,
    standard,
    rules: rules.map((r) => {
      /** @type {RuleDocument['rules'][number]} */
      const out = { target: r.target, category: r.category, waste: wasteValue(r.waste) };
      const code = (r.code ?? "").trim();
      const note = (r.note ?? "").trim();
      if (code !== "") out.code = code;
      if (note !== "") out.note = note;
      return out;
    }),
  };
}

/**
 * Problems the builder can see without the validator: a waste that is not a number. Reported
 * with the same path shape as the Rust validator, so they show up on the right row.
 * @param {EditableRule[]} rules
 * @returns {Violation[]}
 */
export function localProblems(rules) {
  /** @type {Violation[]} */
  const out = [];
  rules.forEach((r, i) => {
    if (!Number.isFinite(wasteValue(r.waste))) {
      out.push({ path: `rules[${i}].waste`, message: "must be a number" });
    }
  });
  return out;
}

/**
 * The problems whose path points at rule `index`.
 * @param {Violation[]} violations
 * @param {number} index
 */
export function violationsForRule(violations, index) {
  const prefix = `rules[${index}]`;
  return violations.filter(
    (v) => v.path === prefix || v.path.startsWith(`${prefix}.`) || v.path.startsWith(`${prefix}[`),
  );
}

/**
 * The problems that are not about a single rule (name, standard, rule count).
 * @param {Violation[]} violations
 */
export function setProblems(violations) {
  return violations.filter((v) => !v.path.startsWith("rules["));
}

/**
 * Editable state from an API document.
 * @param {RuleDocument} doc
 */
export function fromDocument(doc) {
  return {
    name: doc.name,
    standard: doc.standard,
    rules: doc.rules.map((r) => ({
      target: r.target,
      category: r.category,
      waste: String(r.waste),
      code: r.code ?? "",
      note: r.note ?? "",
    })),
  };
}

/** @param {string | number} value */
function wasteValue(value) {
  if (typeof value === "number") return value;
  const trimmed = value.trim();
  return trimmed === "" ? Number.NaN : Number(trimmed);
}

/** @param {number} i @param {number} length */
function inRange(i, length) {
  return Number.isInteger(i) && i >= 0 && i < length;
}

/** @param {number} n @param {number} lo @param {number} hi */
function clamp(n, lo, hi) {
  return Math.min(Math.max(n, lo), hi);
}
