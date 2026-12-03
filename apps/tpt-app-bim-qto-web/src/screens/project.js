// SPDX-License-Identifier: MIT OR Apache-2.0
/** One project: its name and the sections that belong to it. Rule sets are the only one so far. */
import { createSignal, onMount } from "solid-js";
import h from "solid-js/h";
import { messageFor } from "../messages.js";
import { pathFor } from "../router.js";

/**
 * @param {{
 *   api: ReturnType<typeof import("../api.js").createApi>,
 *   pid: string,
 * }} props
 */
export function ProjectHome(props) {
  const [name, setName] = createSignal(/** @type {string | null} */ (null));
  const [error, setError] = createSignal(/** @type {string | null} */ (null));

  onMount(async () => {
    try {
      const found = (await props.api.listProjects()).find((p) => p.id === props.pid);
      if (found) setName(found.name);
      else setError("Project not found. It may have been removed.");
    } catch (err) {
      setError(messageFor(err));
    }
  });

  return h(
    "section",
    { class: "panel" },
    h("h2", null, () => name() ?? "Project"),
    () => (error() ? h("p", { class: "error", role: "alert" }, error()) : null),
    h(
      "nav",
      { "aria-label": "Project sections" },
      h("a", { href: `#${pathFor("ruleSets", { pid: props.pid })}` }, "Measurement rule sets"),
    ),
  );
}
