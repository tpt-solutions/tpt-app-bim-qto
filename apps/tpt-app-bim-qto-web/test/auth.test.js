// SPDX-License-Identifier: MIT OR Apache-2.0
import { createRoot } from "solid-js";
import { describe, it } from "node:test";
import { expect } from "./support.js";
import { createAuth, isLocalAuth, TOKEN_KEY } from "../src/auth.js";

function memoryStorage(initial = {}) {
  const map = new Map(Object.entries(initial));
  return {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => map.set(k, String(v)),
    removeItem: (k) => map.delete(k),
  };
}

describe("createAuth", () => {
  it("starts signed in when a token is already stored", () => {
    createRoot((dispose) => {
      const auth = createAuth(memoryStorage({ [TOKEN_KEY]: "abc" }));
      expect(auth.signedIn()).toBe(true);
      expect(auth.getToken()).toBe("abc");
      dispose();
    });
  });

  it("stores a trimmed token on sign-in and clears it on sign-out", () => {
    createRoot((dispose) => {
      const storage = memoryStorage();
      const auth = createAuth(storage);
      expect(auth.signedIn()).toBe(false);
      auth.signIn("  tok  ");
      expect(storage.getItem(TOKEN_KEY)).toBe("tok");
      expect(auth.signedIn()).toBe(true);
      auth.signOut();
      expect(storage.getItem(TOKEN_KEY)).toBeNull();
      expect(auth.signedIn()).toBe(false);
      dispose();
    });
  });

  it("refuses a blank token", () => {
    createRoot((dispose) => {
      const auth = createAuth(memoryStorage());
      expect(() => auth.signIn("   ")).toThrow("a token is required");
      expect(auth.signedIn()).toBe(false);
      dispose();
    });
  });
});

describe("local single-user mode (ADR 0019)", () => {
  it("reads local mode only from an explicit auth field in /health", () => {
    expect(isLocalAuth({ status: "ok", auth: "local" })).toBe(true);
    expect(isLocalAuth({ status: "ok", auth: "token" })).toBe(false);
    expect(isLocalAuth({ status: "ok" })).toBe(false);
    expect(isLocalAuth(null)).toBe(false);
    expect(isLocalAuth("local")).toBe(false);
  });

  it("is signed in without a token when local, and not otherwise", () => {
    createRoot((dispose) => {
      const local = createAuth(memoryStorage(), { localMode: true });
      expect(local.signedIn()).toBe(true);
      expect(local.isLocal()).toBe(true);
      const remote = createAuth(memoryStorage());
      expect(remote.signedIn()).toBe(false);
      expect(remote.isLocal()).toBe(false);
      dispose();
    });
  });
});
