// SPDX-License-Identifier: MIT OR Apache-2.0
/** One project: its name and the sections that belong to it. Rule sets are the only one so far. */
import { createSignal, onMount } from "solid-js";
import h from "solid-js/h";
import { messageFor } from "../messages.js";
import { pathFor } from "../router.js";
import { listModels } from "../takeoff-api.js";

/**
 * @param {{
 *   api: ReturnType<typeof import("../api.js").createApi>,
 *   pid: string,
 * }} props
 */
export function ProjectHome(props) {
  const [name, setName] = createSignal(/** @type {string | null} */ (null));
  const [error, setError] = createSignal(/** @type {string | null} */ (null));
  const [models, setModels] = createSignal(/** @type {any[]} */ ([]));

  onMount(async () => {
    try {
      const found = (await props.api.listProjects()).find((p) => p.id === props.pid);
      if (found) setName(found.name);
      else setError("Project not found. It may have been removed.");
    } catch (err) {
      setError(messageFor(err));
    }
    try {
      setModels(await listModels({ project: props.pid }));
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
      h("a", { href: `#${pathFor("takeoffs", { pid: props.pid })}` }, "Takeoffs and results"),
    ),
    h("h3", null, "Models"),
    () =>
      models().length === 0
        ? h("p", { class: "muted" }, "No models yet.")
        : h(
            "ul",
            { class: "rules" },
            models().map((m) =>
              h("li", null, h("a", { href: `#${pathFor("model", { pid: props.pid, mid: m.id })}` }, `v${m.version} · ${m.name}`)),
            ),
          ),
  );
}
