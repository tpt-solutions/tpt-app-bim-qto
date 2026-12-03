// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Wraps the WASM bindings (crates/tpt-app-bim-qto-wasm) for the rule builder.
 *
 * The bindings return JSON strings; this module parses them. Validation logic stays in Rust, so
 * the live feedback matches the server's 400 and 422 responses.
 */

/**
 * @typedef {{
 *   validate_rule_document: (text: string) => string,
 *   standards: () => string,
 *   targets: () => string,
 *   limits: () => string,
 * }} Bindings
 */

/**
 * @typedef {{
 *   ok: true, name: string, standard: string, rules: number,
 * } | {
 *   ok: false, error: "malformed", message: string,
 * } | {
 *   ok: false, error: "invalid", violations: { path: string, message: string }[],
 * }} ValidationResult
 */

/**
 * @param {Bindings} bindings
 */
export function createValidator(bindings) {
  return {
    /** @type {string[]} */
    standards: JSON.parse(bindings.standards()),
    /** @type {{ target: string, engine_method: string }[]} */
    targets: JSON.parse(bindings.targets()),
    /** @type {{ max_rules: number, max_category_chars: number, max_name_chars: number }} */
    limits: JSON.parse(bindings.limits()),
    /**
     * @param {unknown} document A `{name, standard, rules}` object.
     * @returns {ValidationResult}
     */
    validate(document) {
      return JSON.parse(bindings.validate_rule_document(JSON.stringify(document)));
    },
  };
}

/**
 * Load and initialise the WASM module. Resolves to null when it cannot be loaded, so the app
 * still works; the server then validates on save.
 * @param {() => Promise<any>} [importer]
 */
/**
 * Path is held in a variable so the bundler does not try to resolve the generated file at build
 * time. The wasm-pack output is not produced by this repo's build yet.
 */
const WASM_MODULE = "./wasm/tpt_app_bim_qto_wasm.js";

export async function loadValidator(importer = () => import(/* @vite-ignore */ WASM_MODULE)) {
  try {
    const mod = await importer();
    await mod.default();
    return createValidator(mod);
  } catch (err) {
    console.warn("rule validation unavailable:", err);
    return null;
  }
}
