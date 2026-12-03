// SPDX-License-Identifier: MIT OR Apache-2.0
/** Project list and creation. Selecting a project opens its rule sets. */
import { createSignal, onMount } from "solid-js";
import h from "solid-js/h";
import { messageFor } from "../messages.js";
import { pathFor } from "../router.js";

/**
 * @param {{
 *   api: ReturnType<typeof import("../api.js").createApi>,
 *   navigate: (path: string) => void,
 * }} props
 */
export function Projects(props) {
  const [projects, setProjects] = createSignal(/** @type {any[] | null} */ (null));
  const [loadError, setLoadError] = createSignal(/** @type {string | null} */ (null));
  const [name, setName] = createSignal("");
  const [createError, setCreateError] = createSignal(/** @type {string | null} */ (null));
  const [busy, setBusy] = createSignal(false);

  async function load() {
    try {
      setProjects(await props.api.listProjects());
      setLoadError(null);
    } catch (err) {
      setLoadError(messageFor(err));
    }
  }

  async function create(event) {
    event.preventDefault();
    setCreateError(null);
    setBusy(true);
    try {
      const project = await props.api.createProject(name().trim());
      props.navigate(pathFor("project", { pid: project.id }));
    } catch (err) {
      setCreateError(messageFor(err));
    } finally {
      setBusy(false);
    }
  }

  onMount(load);

  return h(
    "section",
    { class: "panel" },
    h("h2", null, "Projects"),
    () => (loadError() ? h("p", { class: "error", role: "alert" }, loadError()) : null),
    () =>
      projects() === null && !loadError()
        ? h("p", { class: "muted" }, "Loading…")
        : null,
    () =>
      projects() !== null && projects().length === 0
        ? h("p", { class: "muted" }, "No projects yet. Create one below.")
        : null,
    () =>
      (projects() ?? []).length > 0
        ? h(
            "ul",
            { class: "list", "aria-label": "Projects" },
            projects().map((p) =>
              h(
                "li",
                null,
                h("a", { href: `#${pathFor("project", { pid: p.id })}` }, p.name),
              ),
            ),
          )
        : null,
    h(
      "form",
      { class: "stack", onsubmit: create },
      h(
        "label",
        null,
        "New project name",
        h("input", {
          type: "text",
          required: true,
          maxlength: 200,
          value: () => name(),
          oninput: (e) => setName(e.currentTarget.value),
        }),
      ),
      h("button", { type: "submit", disabled: () => busy() || name().trim() === "" }, "Create project"),
      () => (createError() ? h("p", { class: "error", role: "alert" }, createError()) : null),
    ),
  );
}
