// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * tpt-app-bim-qto frontend shell (Phase 1 skeleton).
 *
 * Shows the server health. It holds no domain logic: measurement and quantity
 * logic live in tpt-construction and reach the UI through the WASM bindings.
 */
import { createSignal, onMount } from "solid-js";
import { render } from "solid-js/web";
import h from "solid-js/h";

/** @returns {Promise<string>} "ok" when the server answers, otherwise a short reason. */
async function fetchHealth() {
  try {
    const res = await fetch("/health");
    if (!res.ok) return `HTTP ${res.status}`;
    const body = await res.json();
    return body.status ?? "unknown";
  } catch {
    return "unreachable";
  }
}

function App() {
  const [status, setStatus] = createSignal("checking…");
  onMount(async () => setStatus(await fetchHealth()));

  return h("main", null, h("h1", null, "tpt-app-bim-qto"), h("p", null, "Server status: ", status));
}

render(() => h(App, null), document.getElementById("app"));
