// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Client-side mirror of the server's rule-set checks
 * (crates/tpt-app-bim-qto-rules, `parse` and its semantic pass). It gives live
 * feedback only. The server stays the authority: its 422 violations are still shown.
 * Paths and messages match the server's, so the same field can be highlighted.
 */

/** @typedef {import('./types.js').RuleSetDocument} RuleSetDocument */
/** @typedef {import('./types.js').Violation} Violation */

/**
 * @typedef {Object} RuleDraft
 * @property {string} target
 * @property {string} category Raw text as typed.
 * @property {number | null} waste Null while the field is empty or not a number.
 */

export const STANDARDS = /** @type {const} */ (["NRM2", "CESMM4", "MasterFormat", "Custom"]);
export const TARGETS = /** @type {const} */ (["concrete", "formwork", "rebar", "paint", "flooring"]);

export const LIMITS = Object.freeze({
  maxRules: 500,
  maxCategoryChars: 100,
  maxNameChars: 200,
});

/** @returns {RuleDraft} */
export function emptyRule() {
  return { target: "concrete", category: "", waste: null };
}

/**
 * @param {string} name
 * @param {string} standard
 * @param {RuleDraft[]} rules
 * @returns {{valid: boolean, errors: Violation[]}}
 */
export function validateRuleSet(name, standard, rules) {
  /** @type {Violation[]} */
  const errors = [];
  const push = (path, message) => errors.push({ path, message });

  const trimmedName = name.trim();
  if (trimmedName === "") {
    push("name", "must not be empty");
  } else if ([...trimmedName].length > LIMITS.maxNameChars) {
    push("name", `must be at most ${LIMITS.maxNameChars} characters`);
  }

  if (!STANDARDS.some((s) => s === standard)) {
    push("standard", "must be one of NRM2, CESMM4, MasterFormat, Custom");
  }

  if (rules.length > LIMITS.maxRules) {
    push("rules", `holds ${rules.length} rules; the limit is ${LIMITS.maxRules}`);
  }

  /** @type {Set<string>} */
  const seen = new Set();
  rules.forEach((rule, i) => {
    const at = (/** @type {string} */ field) => `rules[${i}].${field}`;

    const targetOk = TARGETS.some((t) => t === rule.target);
    if (!targetOk) {
      push(at("target"), "must be one of concrete, formwork, rebar, paint, flooring");
    }

    const category = rule.category.trim();
    let categoryOk = true;
    if (category === "") {
      push(at("category"), "must not be empty");
      categoryOk = false;
    } else if ([...category].length > LIMITS.maxCategoryChars) {
      push(at("category"), `must be at most ${LIMITS.maxCategoryChars} characters`);
      categoryOk = false;
    }

    const wasteOk = typeof rule.waste === "number" && Number.isFinite(rule.waste)
      && rule.waste >= 0 && rule.waste <= 1;
    if (!wasteOk) {
      push(at("waste"), "must be a ratio between 0 and 1 (0.07 means 7%, not 7)");
    }

    if (targetOk && categoryOk) {
      const key = `${rule.target}\u0000${category.toLowerCase()}`;
      if (seen.has(key)) {
        push(at("category"), "repeats an earlier rule with the same target and category");
      }
      seen.add(key);
    }
  });

  return { valid: errors.length === 0, errors };
}

/**
 * Build the request body from the editor state. Names and categories are trimmed,
 * as the server trims them. Call only after validateRuleSet passes.
 * @param {string} name
 * @param {string} standard
 * @param {RuleDraft[]} rules
 * @returns {RuleSetDocument}
 */
export function toDocument(name, standard, rules) {
  return {
    name: name.trim(),
    standard,
    rules: rules.map((r) => ({
      target: r.target,
      category: r.category.trim(),
      waste: /** @type {number} */ (r.waste),
    })),
  };
}

/**
 * Return a copy with the item moved from `from` to `to`. Out-of-range indexes
 * leave the list unchanged.
 * @template T
 * @param {T[]} list
 * @param {number} from
 * @param {number} to
 * @returns {T[]}
 */
export function moveItem(list, from, to) {
  const copy = list.slice();
  if (from < 0 || from >= copy.length || to < 0 || to >= copy.length || from === to) {
    return copy;
  }
  const [item] = copy.splice(from, 1);
  copy.splice(to, 0, item);
  return copy;
}
