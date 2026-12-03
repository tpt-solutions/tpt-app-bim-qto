// SPDX-License-Identifier: MIT OR Apache-2.0
import { describe, it } from "node:test";
import { expect } from "./support.js";
import { guard, matchRoute, pathFor, pathFromHash } from "../src/router.js";

describe("pathFromHash", () => {
  it("drops the hash and any query string", () => {
    expect(pathFromHash("#/projects/p1?x=1")).toBe("/projects/p1");
    expect(pathFromHash("")).toBe("/");
    expect(pathFromHash("#")).toBe("/");
  });
});

describe("matchRoute", () => {
  for (const [path, name, params] of [
    ["/login", "login", {}],
    ["/projects", "projects", {}],
    ["/projects/p1", "project", { pid: "p1" }],
    ["/projects/p1/rules", "ruleSets", { pid: "p1" }],
    ["/projects/p1/rules/new", "ruleNew", { pid: "p1" }],
    ["/projects/p1/rules/r9", "ruleEdit", { pid: "p1", rid: "r9" }],
    ["/", "projects", {}],
    ["/nowhere", "notFound", {}],
    ["/projects/p1/takeoffs", "takeoffs", { pid: "p1" }],
    ["/projects/p1/takeoffs/t1", "notFound", {}],
    ["/projects/p1/models/m1", "model", { pid: "p1", mid: "m1" }],
    ["/projects/p1/models", "notFound", {}],
    ["/projects/p1/rules/r9/extra", "notFound", {}],
  ]) {
    it(`${path} -> ${name}`, () => {
      expect(matchRoute(path)).toEqual({ name, params });
    });
  }

  it("treats 'new' as a literal, not a rule set id", () => {
    expect(matchRoute("/projects/p1/rules/new").name).toBe("ruleNew");
  });
});

describe("guard", () => {
  it("sends signed-out users to login from every protected route", () => {
    expect(guard(matchRoute("/projects"), false)).toBe("/login");
    expect(guard(matchRoute("/projects/p1/rules/new"), false)).toBe("/login");
    expect(guard(matchRoute("/nowhere"), false)).toBe("/login");
  });

  it("lets signed-out users see login and signed-in users pass protected routes", () => {
    expect(guard(matchRoute("/login"), false)).toBeNull();
    expect(guard(matchRoute("/projects"), true)).toBeNull();
    expect(guard(matchRoute("/projects/p1/rules"), true)).toBeNull();
  });

  it("keeps signed-in users off the login screen and out of unknown pages", () => {
    expect(guard(matchRoute("/login"), true)).toBe("/projects");
    expect(guard(matchRoute("/nowhere"), true)).toBe("/projects");
  });
});

describe("pathFor", () => {
  it("encodes ids so that the decoded segments match back", () => {
    const path = pathFor("ruleEdit", { pid: "p 1", rid: "r/2" });
    expect(path).toBe("/projects/p%201/rules/r%2F2");
    expect(matchRoute(path)).toEqual({
      name: "ruleEdit",
      params: { pid: "p 1", rid: "r/2" },
    });
  });

  it("rejects unknown route names", () => {
    expect(() => pathFor("nope")).toThrow();
  });
});
