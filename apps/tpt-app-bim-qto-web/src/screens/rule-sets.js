// SPDX-License-Identifier: MIT OR Apache-2.0
/** Rule sets in one project: list, and links to create or edit. */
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
export function RuleSetList(props) {
  const [items, setItems] = createSignal(/** @type {any[] | null} */ (null));
  const [error, setError] = createSignal(/** @type {string | null} */ (null));

  onMount(async () => {
    try {
      setItems(await props.api.listRuleSets(props.pid));
    } catch (err) {
      setError(messageFor(err));
    }
  });

  return h(
    "section",
    { class: "panel" },
    h(
      "header",
      { class: "row" },
      h("h2", null, "Measurement rule sets"),
      h("a", { class: "button", href: `#${pathFor("ruleNew", { pid: props.pid })}` }, "New rule set"),
    ),
    () => (error() ? h("p", { class: "error", role: "alert" }, error()) : null),
    () => (items() === null && !error() ? h("p", { class: "muted" }, "Loading…") : null),
    () =>
      items() !== null && items().length === 0
        ? h("p", { class: "muted" }, "No rule sets yet.")
        : null,
    () =>
      (items() ?? []).length > 0
        ? h(
            "table",
            null,
            h(
              "thead",
              null,
              h(
                "tr",
                null,
                h("th", { scope: "col" }, "Name"),
                h("th", { scope: "col" }, "Standard"),
                h("th", { scope: "col" }, "Rules"),
                h("th", { scope: "col" }, "Updated"),
                h("th", { scope: "col" }, h("span", { class: "visually-hidden" }, "Actions")),
              ),
            ),
            h(
              "tbody",
              null,
              items().map((rs) =>
                h(
                  "tr",
                  null,
                  h("td", null, rs.document.name),
                  h("td", null, rs.document.standard),
                  h("td", null, String(rs.document.rules.length)),
                  h("td", null, new Date(rs.updated_at * 1000).toLocaleString()),
                  h(
                    "td",
                    null,
                    h(
                      "a",
                      {
                        href: `#${pathFor("ruleEdit", { pid: props.pid, rid: rs.id })}`,
                        "aria-label": `Edit ${rs.document.name}`,
                      },
                      "Edit",
                    ),
                  ),
                ),
              ),
            ),
          )
        : null,
  );
}
