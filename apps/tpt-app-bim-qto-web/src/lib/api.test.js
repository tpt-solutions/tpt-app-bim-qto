// SPDX-License-Identifier: MIT OR Apache-2.0
import { test } from "node:test";
import assert from "node:assert/strict";
import { ApiError, buildUrl, createApiClient, toRuleRecord } from "./api.js";

/**
 * A fake fetch that records calls and answers with the queued responses.
 * @param {Array<{status?: number, body?: unknown, throws?: boolean}>} replies
 */
function fakeFetch(replies) {
  /** @type {Array<{url: string, init: any}>} */
  const calls = [];
  const fetchImpl = async (url, init) => {
    calls.push({ url: String(url), init });
    const reply = replies.shift();
    if (!reply) throw new Error("no reply queued");
    if (reply.throws) throw new TypeError("fetch failed");
    const status = reply.status ?? 200;
    return {
      ok: status >= 200 && status < 300,
      status,
      statusText: "",
      json: async () => {
        if (reply.body === undefined) throw new SyntaxError("no body");
        return reply.body;
      },
    };
  };
  return { fetchImpl: /** @type {typeof fetch} */ (/** @type {unknown} */ (fetchImpl)), calls };
}

test("buildUrl joins an origin prefix with a path and query", () => {
  assert.equal(buildUrl("", "/api/v1/me"), "/api/v1/me");
  assert.equal(buildUrl("https://h.example/", "/api/v1/me"), "https://h.example/api/v1/me");
  assert.equal(
    buildUrl("", "/api/v1/x/takeoffs/t/compare", { with: "a b" }),
    "/api/v1/x/takeoffs/t/compare?with=a+b",
  );
});

test("requests carry the bearer token and JSON body", async () => {
  const { fetchImpl, calls } = fakeFetch([{ body: { id: "p1", name: "Site A" } }]);
  const api = createApiClient({ baseUrl: "", token: "t.o.k", fetchImpl });
  const project = await api.createProject("Site A");
  assert.deepEqual(project, { id: "p1", name: "Site A" });
  assert.equal(calls[0].url, "/api/v1/projects");
  assert.equal(calls[0].init.method, "POST");
  assert.equal(calls[0].init.headers.Authorization, "Bearer t.o.k");
  assert.equal(calls[0].init.body, JSON.stringify({ name: "Site A" }));
});

test("error envelope and violations are surfaced as ApiError", async () => {
  const { fetchImpl } = fakeFetch([
    {
      status: 422,
      body: {
        error: { code: "invalid_rule_set", message: "rule set is invalid" },
        violations: [{ path: "rules[0].waste", message: "bad" }],
      },
    },
  ]);
  const api = createApiClient({ baseUrl: "", token: "t", fetchImpl });
  await assert.rejects(
    () => api.createRule("p1", { name: "x", standard: "NRM2", rules: [] }),
    (e) => {
      assert.ok(e instanceof ApiError);
      assert.equal(e.status, 422);
      assert.equal(e.code, "invalid_rule_set");
      assert.deepEqual(e.violations, [{ path: "rules[0].waste", message: "bad" }]);
      return true;
    },
  );
});

test("a network failure becomes ApiError with status 0", async () => {
  const { fetchImpl } = fakeFetch([{ throws: true }]);
  const api = createApiClient({ baseUrl: "", token: "t", fetchImpl });
  await assert.rejects(() => api.me(), (e) => e instanceof ApiError && e.status === 0);
});

test("listProjects returns null when the server has no list route", async () => {
  const { fetchImpl } = fakeFetch([{ status: 405, body: { error: { code: "method_not_allowed", message: "use POST" } } }]);
  const api = createApiClient({ baseUrl: "", token: "t", fetchImpl });
  assert.equal(await api.listProjects(), null);
});

test("listProjects returns items when the route exists", async () => {
  const { fetchImpl } = fakeFetch([{ body: { items: [{ id: "p1", name: "A" }] } }]);
  const api = createApiClient({ baseUrl: "", token: "t", fetchImpl });
  assert.deepEqual(await api.listProjects(), [{ id: "p1", name: "A" }]);
});

test("health is requested without a token", async () => {
  const { fetchImpl, calls } = fakeFetch([{ body: { status: "ok" } }]);
  const api = createApiClient({ baseUrl: "", token: "t", fetchImpl });
  assert.equal(await api.health(), "ok");
  assert.equal(calls[0].url, "/health");
  assert.equal(calls[0].init, undefined);
});

test("compare sends the with parameter and returns the body", async () => {
  const body = { takeoff_id: "a", with: "b", added: [], removed: [], changed: [], unchanged: 2 };
  const { fetchImpl, calls } = fakeFetch([{ body }]);
  const api = createApiClient({ baseUrl: "", token: "t", fetchImpl });
  assert.deepEqual(await api.compare("p1", "a", "b"), body);
  assert.equal(calls[0].url, "/api/v1/projects/p1/takeoffs/a/compare?with=b");
});

test("export posts the format and returns the link", async () => {
  const body = { format: "csv", key: "k", url: "https://s3.example/k", expires_in: 900 };
  const { fetchImpl, calls } = fakeFetch([{ status: 201, body }]);
  const api = createApiClient({ baseUrl: "", token: "t", fetchImpl });
  assert.deepEqual(await api.exportTakeoff("p1", "t1", "csv"), body);
  assert.equal(calls[0].url, "/api/v1/projects/p1/takeoffs/t1/export");
  assert.equal(calls[0].init.body, JSON.stringify({ format: "csv" }));
});

test("ids are URL-encoded in paths", async () => {
  const { fetchImpl, calls } = fakeFetch([{ body: { items: [] } }]);
  const api = createApiClient({ baseUrl: "", token: "t", fetchImpl });
  await api.listModels("a/b");
  assert.equal(calls[0].url, "/api/v1/projects/a%2Fb/models");
});

test("toRuleRecord accepts the wrapper and the bare document", () => {
  const doc = { name: "Draft", standard: "NRM2", rules: [] };
  assert.deepEqual(toRuleRecord({ id: "r1", project_id: "p", updated_at: 5, document: doc }), {
    id: "r1",
    updated_at: 5,
    document: doc,
  });
  assert.deepEqual(toRuleRecord({ ...doc, id: "r2" }), { id: "r2", updated_at: null, document: doc });
  assert.deepEqual(toRuleRecord(doc), { id: null, updated_at: null, document: doc });
});
