// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * tpt-app-bim-qto frontend entry point (spec §9).
 *
 * Holds no domain logic: measurement and quantity logic live in tpt-construction and reach the UI
 * through the WASM bindings. The rule validator loads in the background; the app is usable without it.
 */
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import h from "solid-js/h";
import { createApi } from "./api.js";
import { useToken } from "./takeoff-api.js";
import { createAuth, isLocalAuth } from "./auth.js";
import { App } from "./app.js";
import { loadValidator } from "./validator.js";
import "./styles.css";

/**
 * Ask the server how it authenticates, before the first render, so the route guard never shows
 * the login screen in local mode. Any failure (timeout, no server, a non-JSON reply from a dev
 * server) means token sign-in, which is the safe default.
 * @returns {Promise<boolean>}
 */
async function detectLocalMode() {
  try {
    const res = await fetch("/health", { signal: AbortSignal.timeout(3000) });
    if (!res.ok) return false;
    return isLocalAuth(await res.json());
  } catch {
    return false;
  }
}

detectLocalMode().then((localMode) => {
  const auth = createAuth(undefined, { localMode });
  const api = createApi({
    getToken: auth.getToken,
    onUnauthorized: () => auth.signOut(),
  });

  // The takeoff client reads the same token and signs out on a 401, as the other API calls do.
  useToken(auth.getToken, auth.signOut);

  const [validator, setValidator] = createSignal(null);

  render(() => h(App, { api, auth, validator }), document.getElementById("app"));

  loadValidator().then(setValidator);
});
