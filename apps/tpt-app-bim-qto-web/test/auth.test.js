// SPDX-License-Identifier: MIT OR Apache-2.0
import { createRoot } from "solid-js";
import { describe, it } from "node:test";
import { expect } from "./support.js";
import { createAuth, TOKEN_KEY } from "../src/auth.js";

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
