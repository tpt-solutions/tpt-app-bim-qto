// SPDX-License-Identifier: MIT OR Apache-2.0
/** Sign-in: takes a bearer token, checks it with the server, then stores it. */
import { createSignal } from "solid-js";
import h from "solid-js/h";
import { ApiError } from "../api.js";
import { messageFor } from "../messages.js";
import { pathFor } from "../router.js";

/**
 * @param {{
 *   api: ReturnType<typeof import("../api.js").createApi>,
 *   auth: ReturnType<typeof import("../auth.js").createAuth>,
 *   navigate: (path: string) => void,
 * }} props
 */
export function Login(props) {
  const [value, setValue] = createSignal("");
  const [error, setError] = createSignal(/** @type {string | null} */ (null));
  const [busy, setBusy] = createSignal(false);

  async function submit(event) {
    event.preventDefault();
    setError(null);
    setBusy(true);
    try {
      props.auth.signIn(value());
      await props.api.me();
      setValue("");
      props.navigate(pathFor("projects"));
    } catch (err) {
      props.auth.signOut();
      setError(
        err instanceof ApiError && err.status === 401
          ? "That token was not accepted."
          : messageFor(err),
      );
    } finally {
      setBusy(false);
    }
  }

  return h(
    "section",
    { class: "panel" },
    h("h2", null, "Sign in"),
    h(
      "p",
      { class: "muted" },
      "Paste the access token for your tenant. Interactive sign-in is not built yet.",
    ),
    h(
      "form",
      { onsubmit: submit, class: "stack" },
      h(
        "label",
        null,
        "Access token",
        h("input", {
          type: "password",
          autocomplete: "off",
          required: true,
          value: () => value(),
          oninput: (e) => setValue(e.currentTarget.value),
        }),
      ),
      h("button", { type: "submit", disabled: () => busy() }, "Sign in"),
      () => (error() ? h("p", { class: "error", role: "alert" }, error()) : null),
    ),
  );
}
