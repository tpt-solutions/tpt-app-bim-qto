// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import { PROJECTS_KEY, mergeProjects, readLocalProjects, rememberProject } from "./local-projects.js";

/** @returns {import('./session.js').KeyValueStorage & {map: Map<string,string>}} */
function fakeStorage() {
  const map = new Map();
  return {
    map,
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => void map.set(k, String(v)),
    removeItem: (k) => void map.delete(k),
  };
}

test("remember puts the newest project first and dedupes by id", () => {
  const storage = fakeStorage();
  rememberProject(storage, { id: "p1", name: "A" });
  rememberProject(storage, { id: "p2", name: "B" });
  const list = rememberProject(storage, { id: "p1", name: "A renamed" });
  assert.deepEqual(list, [
    { id: "p1", name: "A renamed" },
    { id: "p2", name: "B" },
  ]);
  assert.deepEqual(readLocalProjects(storage), list);
});

test("malformed storage is ignored rather than thrown", () => {
  const storage = fakeStorage();
  storage.setItem(PROJECTS_KEY, "{not json");
  assert.deepEqual(readLocalProjects(storage), []);
  storage.setItem(PROJECTS_KEY, JSON.stringify([{ id: "ok", name: "Fine" }, { id: 3 }, null]));
  assert.deepEqual(readLocalProjects(storage), [{ id: "ok", name: "Fine" }]);
});

test("merge shows server projects first, then local-only ones", () => {
  const remote = [{ id: "p1", name: "Server" }];
  const local = [
    { id: "p1", name: "Local copy" },
    { id: "p2", name: "Only here" },
  ];
  assert.deepEqual(mergeProjects(remote, local), [
    { id: "p1", name: "Server" },
    { id: "p2", name: "Only here" },
  ]);
});

test("merge falls back to the local list when the server has no list route", () => {
  const local = [{ id: "p2", name: "Only here" }];
  assert.deepEqual(mergeProjects(null, local), local);
});
