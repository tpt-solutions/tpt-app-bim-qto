// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import { matchRoute, routePath } from "./routes.js";

test("matches each screen with its params", () => {
  assert.deepEqual(matchRoute("#/sign-in"), { name: "signin", params: {} });
  assert.deepEqual(matchRoute("#/projects"), { name: "projects", params: {} });
  assert.deepEqual(matchRoute("#/projects/p1"), { name: "project", params: { pid: "p1" } });
  assert.deepEqual(matchRoute("#/projects/p1/rules"), { name: "rules", params: { pid: "p1" } });
  assert.deepEqual(matchRoute("#/projects/p1/rules/new"), { name: "rule-new", params: { pid: "p1" } });
  assert.deepEqual(matchRoute("#/projects/p1/rules/r1"), { name: "rule", params: { pid: "p1", rid: "r1" } });
  assert.deepEqual(matchRoute("#/projects/p1/takeoffs"), { name: "takeoffs", params: { pid: "p1" } });
  assert.deepEqual(matchRoute("#/projects/p1/takeoffs/t1"), { name: "takeoff", params: { pid: "p1", tid: "t1" } });
  assert.deepEqual(matchRoute("#/projects/p1/takeoffs/t1/compare"), {
    name: "compare",
    params: { pid: "p1", tid: "t1" },
  });
});

test("an empty hash goes to the project list, and unknown paths are not-found", () => {
  assert.equal(matchRoute("").name, "projects");
  assert.equal(matchRoute("#/").name, "projects");
  assert.equal(matchRoute("#/nope/x/y/z/w").name, "not-found");
});

test("a query string is ignored when matching", () => {
  assert.deepEqual(matchRoute("#/projects/p1/takeoffs/t1/compare?with=t2"), {
    name: "compare",
    params: { pid: "p1", tid: "t1" },
  });
});

test("ids are decoded when matched and encoded when built", () => {
  assert.deepEqual(matchRoute("#/projects/a%2Fb").params, { pid: "a/b" });
  assert.equal(routePath("project", { pid: "a/b" }), "#/projects/a%2Fb");
});

test("routePath builds hash links that round-trip through matchRoute", () => {
  const href = routePath("takeoff", { pid: "p1", tid: "t9" });
  assert.equal(href, "#/projects/p1/takeoffs/t9");
  assert.deepEqual(matchRoute(href), { name: "takeoff", params: { pid: "p1", tid: "t9" } });
  assert.equal(routePath("signin"), "#/sign-in");
});
