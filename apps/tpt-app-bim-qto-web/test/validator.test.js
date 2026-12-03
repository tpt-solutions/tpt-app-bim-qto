// SPDX-License-Identifier: MIT OR Apache-2.0
import { describe, it, mock } from "node:test";
import { expect } from "./support.js";
import { createValidator, loadValidator } from "../src/validator.js";

function fakeBindings(overrides = {}) {
  return {
    standards: () => '["NRM2","Custom"]',
    targets: () => '[{"target":"concrete","engine_method":"with_concrete_waste"}]',
    limits: () => '{"max_rules":500,"max_category_chars":100,"max_name_chars":200}',
    validate_rule_document: mock.fn(() => '{"ok":true,"name":"W","standard":"NRM2","rules":1}'),
    ...overrides,
  };
}

describe("createValidator", () => {
  it("parses the lists and limits", () => {
    const v = createValidator(fakeBindings());
    expect(v.standards).toEqual(["NRM2", "Custom"]);
    expect(v.targets[0].engine_method).toBe("with_concrete_waste");
    expect(v.limits.max_rules).toBe(500);
  });

  it("sends the document as JSON and parses the result", () => {
    const bindings = fakeBindings();
    const v = createValidator(bindings);
    const doc = { name: "W", standard: "NRM2", rules: [] };
    expect(v.validate(doc)).toEqual({ ok: true, name: "W", standard: "NRM2", rules: 1 });
    expect(bindings.validate_rule_document).toHaveBeenCalledWith(JSON.stringify(doc));
  });
});

describe("loadValidator", () => {
  it("initialises the module and wraps its bindings", async () => {
    const mod = { default: mock.fn(async () => {}), ...fakeBindings() };
    const v = await loadValidator(async () => mod);
    expect(mod.default).toHaveBeenCalledOnce();
    expect(v.standards).toEqual(["NRM2", "Custom"]);
  });

  it("resolves to null when the module cannot load", async () => {
    const warn = mock.method(console, "warn", () => {});
    try {
      const v = await loadValidator(async () => {
        throw new Error("missing wasm");
      });
      expect(v).toBeNull();
    } finally {
      warn.mock.restore();
    }
  });
});
