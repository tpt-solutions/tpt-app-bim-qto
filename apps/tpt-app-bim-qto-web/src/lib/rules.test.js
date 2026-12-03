// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import { LIMITS, emptyRule, moveItem, toDocument, validateRuleSet } from "./rules.js";

/** @param {Partial<{target: string, category: string, waste: number | null}>} over */
const rule = (over = {}) => ({ target: "concrete", category: "wall", waste: 0.07, ...over });

test("a valid set has no errors", () => {
  const res = validateRuleSet("Draft", "NRM2", [rule(), rule({ target: "rebar", waste: 0 })]);
  assert.deepEqual(res, { valid: true, errors: [] });
});

test("name is required and trimmed", () => {
  assert.deepEqual(validateRuleSet("   ", "NRM2", []).errors, [{ path: "name", message: "must not be empty" }]);
  const long = "x".repeat(LIMITS.maxNameChars + 1);
  assert.deepEqual(validateRuleSet(long, "NRM2", []).errors, [
    { path: "name", message: `must be at most ${LIMITS.maxNameChars} characters` },
  ]);
});

test("standard must be one of the four", () => {
  assert.equal(validateRuleSet("x", "IFC", []).errors[0].path, "standard");
  for (const s of ["NRM2", "CESMM4", "MasterFormat", "Custom"]) {
    assert.equal(validateRuleSet("x", s, []).valid, true);
  }
});

test("waste must be a finite ratio in [0, 1], and null is rejected", () => {
  for (const bad of [-0.01, 1.01, 7, Number.NaN, Number.POSITIVE_INFINITY, null]) {
    const res = validateRuleSet("x", "NRM2", [rule({ waste: /** @type {any} */ (bad) })]);
    assert.deepEqual(res.errors.map((e) => e.path), ["rules[0].waste"], `waste ${bad}`);
  }
  assert.equal(validateRuleSet("x", "NRM2", [rule({ waste: 0 })]).valid, true);
  assert.equal(validateRuleSet("x", "NRM2", [rule({ waste: 1 })]).valid, true);
});

test("category is trimmed, required, and capped", () => {
  assert.deepEqual(validateRuleSet("x", "NRM2", [rule({ category: "   " })]).errors, [
    { path: "rules[0].category", message: "must not be empty" },
  ]);
  const over = "y".repeat(LIMITS.maxCategoryChars + 1);
  assert.equal(validateRuleSet("x", "NRM2", [rule({ category: over })]).errors[0].path, "rules[0].category");
  const exact = "y".repeat(LIMITS.maxCategoryChars);
  assert.equal(validateRuleSet("x", "NRM2", [rule({ category: exact })]).valid, true);
});

test("target must be one of the five", () => {
  const res = validateRuleSet("x", "NRM2", [rule({ target: "steel" })]);
  assert.deepEqual(res.errors, [
    { path: "rules[0].target", message: "must be one of concrete, formwork, rebar, paint, flooring" },
  ]);
});

test("duplicate target and category is rejected case-insensitively, on the later row only", () => {
  const res = validateRuleSet("x", "NRM2", [
    rule({ category: "Wall" }),
    rule({ category: "  wall " }),
    rule({ category: "WALL", target: "paint" }),
  ]);
  assert.deepEqual(res.errors, [
    { path: "rules[1].category", message: "repeats an earlier rule with the same target and category" },
  ]);
});

test("more than the rule limit is rejected", () => {
  const many = Array.from({ length: LIMITS.maxRules + 1 }, (_, i) => rule({ category: `c${i}` }));
  const res = validateRuleSet("x", "NRM2", many);
  assert.equal(res.errors[0].path, "rules");
});

test("toDocument trims names and categories and drops editor-only fields", () => {
  const doc = toDocument("  Draft  ", "CESMM4", [{ ...emptyRule(), category: " slab ", waste: 0.05 }]);
  assert.deepEqual(doc, {
    name: "Draft",
    standard: "CESMM4",
    rules: [{ target: "concrete", category: "slab", waste: 0.05 }],
  });
});

test("moveItem reorders and ignores out-of-range or no-op moves", () => {
  assert.deepEqual(moveItem(["a", "b", "c"], 0, 2), ["b", "c", "a"]);
  assert.deepEqual(moveItem(["a", "b", "c"], 2, 0), ["c", "a", "b"]);
  assert.deepEqual(moveItem(["a", "b"], 1, 1), ["a", "b"]);
  assert.deepEqual(moveItem(["a", "b"], -1, 0), ["a", "b"]);
  assert.deepEqual(moveItem(["a", "b"], 0, 5), ["a", "b"]);
});
