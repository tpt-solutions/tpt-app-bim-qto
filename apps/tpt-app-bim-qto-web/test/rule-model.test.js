// SPDX-License-Identifier: MIT OR Apache-2.0
import { describe, it } from "node:test";
import { expect } from "./support.js";
import {
  fromDocument,
  insertRule,
  localProblems,
  moveRule,
  newRule,
  removeRule,
  setProblems,
  toDocument,
  updateRule,
  violationsForRule,
} from "../src/rule-model.js";

const rule = (category) => ({ target: "concrete", category, waste: "0.05" });

describe("list edits return new arrays and never mutate", () => {
  it("inserts at an index, clamped to the list", () => {
    const list = [rule("a"), rule("b")];
    expect(insertRule(list, 1, rule("x")).map((r) => r.category)).toEqual(["a", "x", "b"]);
    expect(insertRule(list, 99, rule("y")).map((r) => r.category)).toEqual(["a", "b", "y"]);
    expect(insertRule(list, -5, rule("z")).map((r) => r.category)).toEqual(["z", "a", "b"]);
    expect(list.map((r) => r.category)).toEqual(["a", "b"]);
  });

  it("moves a rule to its final position", () => {
    const list = [rule("a"), rule("b"), rule("c")];
    expect(moveRule(list, 0, 2).map((r) => r.category)).toEqual(["b", "c", "a"]);
    expect(moveRule(list, 2, 0).map((r) => r.category)).toEqual(["c", "a", "b"]);
    expect(moveRule(list, 1, 1)).toEqual(list);
    expect(moveRule(list, 5, 0)).toBe(list);
  });

  it("removes and updates by index, ignoring out-of-range indexes", () => {
    const list = [rule("a"), rule("b")];
    expect(removeRule(list, 0).map((r) => r.category)).toEqual(["b"]);
    expect(removeRule(list, 7)).toBe(list);
    const updated = updateRule(list, 1, { waste: "0.2" });
    expect(updated[1].waste).toBe("0.2");
    expect(list[1].waste).toBe("0.05");
    expect(updateRule(list, -1, { waste: "1" })).toBe(list);
  });

  it("starts a new rule with an empty category and zero waste", () => {
    expect(newRule("paint")).toEqual({ target: "paint", category: "", waste: "0" });
  });
});

describe("toDocument and fromDocument", () => {
  it("converts text waste to numbers for the API", () => {
    const doc = toDocument({
      name: "Walls",
      standard: "NRM2",
      rules: [{ target: "concrete", category: "wall", waste: " 0.07 " }],
    });
    expect(doc).toEqual({
      name: "Walls",
      standard: "NRM2",
      rules: [{ target: "concrete", category: "wall", waste: 0.07 }],
    });
  });

  it("round-trips a document", () => {
    const doc = {
      name: "Slabs",
      standard: "Custom",
      rules: [{ target: "rebar", category: "slab", waste: 0.1 }],
    };
    expect(toDocument(fromDocument(doc))).toEqual(doc);
  });
});

describe("problems", () => {
  it("reports a waste that is not a number, on its row", () => {
    expect(localProblems([rule("a"), { target: "paint", category: "b", waste: "" }])).toEqual([
      { path: "rules[1].waste", message: "must be a number" },
    ]);
    expect(localProblems([rule("a")])).toEqual([]);
  });

  it("groups violations by row and separates set-level ones", () => {
    const violations = [
      { path: "rules[0].waste", message: "too big" },
      { path: "rules[1]", message: "bad rule" },
      { path: "rules[10].category", message: "other row" },
      { path: "name", message: "required" },
      { path: "", message: "malformed" },
    ];
    expect(violationsForRule(violations, 0).map((v) => v.message)).toEqual(["too big"]);
    expect(violationsForRule(violations, 1).map((v) => v.message)).toEqual(["bad rule"]);
    expect(violationsForRule(violations, 10).map((v) => v.message)).toEqual(["other row"]);
    expect(setProblems(violations).map((v) => v.message)).toEqual(["required", "malformed"]);
  });
});

describe("optional code and note (ADR 0020)", () => {
  it("sends code and note only when they carry text", () => {
    const doc = toDocument({
      name: "Walls",
      standard: "Custom",
      rules: [
        { target: "paint", category: "wall", waste: "0.1", code: "  M20 ", note: "" },
        { target: "paint", category: "ceiling", waste: "0.05", code: "", note: "  Two coats " },
      ],
    });
    expect(doc.rules[0]).toEqual({ target: "paint", category: "wall", waste: 0.1, code: "M20" });
    expect(doc.rules[1]).toEqual({ target: "paint", category: "ceiling", waste: 0.05, note: "Two coats" });
  });

  it("keeps code and note through a load and save, so the builder never drops them", () => {
    const original = {
      name: "Walls",
      standard: "Custom",
      rules: [{ target: "paint", category: "wall", waste: 0.1, code: "M20", note: "Two coats" }],
    };
    const state = fromDocument(original);
    expect(state.rules[0].code).toBe("M20");
    expect(toDocument(state)).toEqual(original);
  });

  it("a rule without the optional fields still round-trips without them", () => {
    const original = { name: "x", standard: "Custom", rules: [{ target: "paint", category: "w", waste: 0.1 }] };
    expect(toDocument(fromDocument(original))).toEqual(original);
  });
});
