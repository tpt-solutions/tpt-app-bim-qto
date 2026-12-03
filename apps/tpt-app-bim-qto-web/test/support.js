// SPDX-License-Identifier: MIT OR Apache-2.0
// Small assertion helper for the web tests. It gives the matcher names the tests use, on top of
// node:assert, so the suite needs no test framework beyond node:test.
import assert from "node:assert/strict";

/**
 * @param {unknown} actual
 */
export function expect(actual) {
  return {
    toBe: (expected) => assert.strictEqual(actual, expected),
    toEqual: (expected) => assert.deepStrictEqual(actual, expected),
    toBeNull: () => assert.strictEqual(actual, null),
    toBeUndefined: () => assert.strictEqual(actual, undefined),
    toBeInstanceOf: (ctor) => assert.ok(actual instanceof ctor),
    toHaveBeenCalledOnce: () => assert.strictEqual(actual.mock.callCount(), 1),
    toHaveBeenCalledWith: (...args) =>
      assert.deepStrictEqual(actual.mock.calls.at(-1).arguments, args),
    /** @param {string} [message] substring the thrown message must contain */
    toThrow: (message) => {
      let thrown;
      try {
        actual();
      } catch (err) {
        thrown = err;
      }
      assert.ok(thrown, "expected a throw");
      if (message !== undefined) {
        assert.ok(
          String(thrown.message).includes(message),
          `expected message to include "${message}", got "${thrown.message}"`,
        );
      }
    },
    resolves: {
      /** @param {unknown} expected */
      toEqual: async (expected) => assert.deepStrictEqual(await actual, expected),
    },
  };
}
