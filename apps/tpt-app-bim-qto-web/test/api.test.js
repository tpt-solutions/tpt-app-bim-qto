// SPDX-License-Identifier: MIT OR Apache-2.0
import { describe, it } from "node:test";
import { mock } from "node:test";
import { expect } from "./support.js";
import { ApiError, createApi } from "../src/api.js";

function jsonResponse(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status,
    text: async () => (body === undefined ? "" : JSON.stringify(body)),
  };
}

describe("createApi", () => {
  it("sends the bearer token and JSON body", async () => {
    const fetchImpl = mock.fn(async () => jsonResponse(201, { id: "r1" }));
    const api = createApi({ fetchImpl, getToken: () => "tok" });
    const doc = { name: "W", standard: "NRM2", rules: [] };
    await expect(api.createRuleSet("p1", doc)).resolves.toEqual({ id: "r1" });

    const [url, init] = fetchImpl.mock.calls[0].arguments;
    expect(url).toBe("/api/v1/projects/p1/rules");
    expect(init.method).toBe("POST");
    expect(init.headers.Authorization).toBe("Bearer tok");
    expect(init.headers["Content-Type"]).toBe("application/json");
    expect(JSON.parse(init.body)).toEqual(doc);
  });

  it("omits the Authorization header when there is no token", async () => {
    const fetchImpl = mock.fn(async () => jsonResponse(200, { items: [] }));
    const api = createApi({ fetchImpl, getToken: () => null });
    await api.listProjects();
    expect(fetchImpl.mock.calls[0].arguments[1].headers.Authorization).toBeUndefined();
  });

  it("unwraps list responses and encodes path segments", async () => {
    const fetchImpl = mock.fn(async () => jsonResponse(200, { items: [{ id: "a" }] }));
    const api = createApi({ fetchImpl });
    expect(await api.listRuleSets("p/1")).toEqual([{ id: "a" }]);
    expect(fetchImpl.mock.calls[0].arguments[0]).toBe("/api/v1/projects/p%2F1/rules");
  });

  it("uses PUT for updates", async () => {
    const fetchImpl = mock.fn(async () => jsonResponse(200, { id: "r1" }));
    await createApi({ fetchImpl }).updateRuleSet("p1", "r1", { name: "x" });
    expect(fetchImpl.mock.calls[0].arguments[1].method).toBe("PUT");
    expect(fetchImpl.mock.calls[0].arguments[0]).toBe("/api/v1/projects/p1/rules/r1");
  });

  it("turns error bodies into ApiError with the 422 violations", async () => {
    const body = {
      error: { code: "invalid_rule_set", message: "the rule set has 1 problem(s)" },
      violations: [{ path: "rules[0].waste", message: "must be between 0 and 1" }],
    };
    const api = createApi({ fetchImpl: async () => jsonResponse(422, body) });
    const err = await api.createRuleSet("p1", {}).catch((e) => e);
    expect(err).toBeInstanceOf(ApiError);
    expect(err.status).toBe(422);
    expect(err.code).toBe("invalid_rule_set");
    expect(err.violations).toEqual(body.violations);
  });

  it("calls onUnauthorized on 401 and falls back when the body is not JSON", async () => {
    const onUnauthorized = mock.fn();
    const api = createApi({
      fetchImpl: async () => ({ ok: false, status: 401, text: async () => "<html>" }),
      onUnauthorized,
    });
    const err = await api.me().catch((e) => e);
    expect(onUnauthorized).toHaveBeenCalledOnce();
    expect(err.code).toBe("http_error");
    expect(err.message).toBe("HTTP 401");
  });
});
