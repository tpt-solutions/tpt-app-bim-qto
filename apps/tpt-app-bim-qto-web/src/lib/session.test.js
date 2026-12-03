// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  BASE_URL_KEY,
  TOKEN_KEY,
  clearSession,
  normalizeBaseUrl,
  normalizeToken,
  readSession,
  writeSession,
} from "./session.js";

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

test("base URL accepts same origin, a path prefix, or an http(s) origin", () => {
  assert.deepEqual(normalizeBaseUrl(""), { ok: true, value: "" });
  assert.deepEqual(normalizeBaseUrl("  /  "), { ok: true, value: "" });
  assert.deepEqual(normalizeBaseUrl("/api"), { ok: true, value: "" });
  assert.deepEqual(normalizeBaseUrl("/proxy/"), { ok: true, value: "/proxy" });
  assert.deepEqual(normalizeBaseUrl("https://api.example.com/"), { ok: true, value: "https://api.example.com" });
  assert.deepEqual(normalizeBaseUrl("https://api.example.com/api"), { ok: true, value: "https://api.example.com" });
});

test("base URL rejects other schemes and protocol-relative values", () => {
  assert.equal(normalizeBaseUrl("ftp://x").ok, false);
  assert.equal(normalizeBaseUrl("//evil.example").ok, false);
  assert.equal(normalizeBaseUrl("api.example.com").ok, false);
});

test("token accepts a JWT shape and strips a Bearer prefix", () => {
  assert.deepEqual(normalizeToken("  Bearer aaa.bbb.ccc "), { ok: true, value: "aaa.bbb.ccc" });
  assert.deepEqual(normalizeToken("abc_-1.def.g-h"), { ok: true, value: "abc_-1.def.g-h" });
});

test("token rejects non-JWT text", () => {
  assert.equal(normalizeToken("").ok, false);
  assert.equal(normalizeToken("only.two").ok, false);
  assert.equal(normalizeToken("a.b.c.d").ok, false);
  assert.equal(normalizeToken("a.b.c d").ok, false);
});

test("session round-trips through storage and clears fully", () => {
  const storage = fakeStorage();
  assert.equal(readSession(storage), null);
  writeSession(storage, { token: "a.b.c", baseUrl: "/proxy" });
  assert.deepEqual(readSession(storage), { token: "a.b.c", baseUrl: "/proxy" });
  clearSession(storage);
  assert.equal(storage.map.has(TOKEN_KEY), false);
  assert.equal(storage.map.has(BASE_URL_KEY), false);
  assert.equal(readSession(storage), null);
});

test("a stored token without a base URL reads as same origin", () => {
  const storage = fakeStorage();
  storage.setItem(TOKEN_KEY, "a.b.c");
  assert.deepEqual(readSession(storage), { token: "a.b.c", baseUrl: "" });
});
