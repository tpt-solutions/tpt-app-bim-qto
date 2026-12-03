// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Version comparison between two completed takeoffs (spec §1, §7, §9).
 * Side-by-side shows both takeoffs' quantities as stored. Diff shows the server's comparison
 * (added, removed, changed), so no matching rules live in the browser.
 */
import { createEffect, createSignal, on } from "solid-js";
import h from "solid-js/h";
import { compareTakeoffs, getTakeoff, listTakeoffs } from "../takeoff-api.js";
import { comparable, formatQuantity, sortQuantities, takeoffLabel } from "../format.js";
import { epoch, settings } from "../state.js";
import { describe, errorLine, note } from "./common.js";

/** @returns {any} */
export default function CompareView() {
  const [takeoffs, setTakeoffs] = createSignal(/** @type {any[]} */ ([]));
  const [baseId, setBaseId] = createSignal("");
  const [otherId, setOtherId] = createSignal("");
  const [mode, setMode] = createSignal(/** @type {"side" | "diff"} */ ("side"));
  const [sides, setSides] = createSignal(/** @type {{ base: any, other: any } | null} */ (null));
  const [diff, setDiff] = createSignal(/** @type {any} */ (null));
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);

  async function refreshList() {
    setError("");
    try {
      const items = comparable(await listTakeoffs(settings()));
      setTakeoffs(items);
      if (!items.some((t) => t.id === baseId())) setBaseId(items.length ? items[0].id : "");
      if (!items.some((t) => t.id === otherId())) setOtherId(items.length > 1 ? items[1].id : "");
    } catch (e) {
      setError(describe(e));
    }
  }

  /** Loads whichever view the mode needs, for the current pair. */
  async function load() {
    setSides(null);
    setDiff(null);
    const base = baseId();
    const other = otherId();
    if (!base || !other || base === other) return;
    setBusy(true);
    setError("");
    try {
      const s = settings();
      if (mode() === "side") {
        const [a, b] = await Promise.all([getTakeoff(s, base), getTakeoff(s, other)]);
        setSides({ base: a, other: b });
      } else {
        setDiff(await compareTakeoffs(s, base, other));
      }
    } catch (e) {
      setError(describe(e));
    } finally {
      setBusy(false);
    }
  }

  createEffect(on(epoch, () => refreshList()));
  createEffect(on([baseId, otherId, mode], () => load(), { defer: true }));

  const select = (/** @type {() => string} */ value, /** @type {(v: string) => void} */ set, /** @type {string} */ label) =>
    h(
      "label",
      null,
      `${label} `,
      h(
        "select",
        { onChange: (/** @type {any} */ e) => set(e.currentTarget.value) },
        () =>
          takeoffs().map((t) => h("option", { value: t.id, selected: () => t.id === value() }, takeoffLabel(t))),
      ),
    );

  function modeButton(/** @type {"side" | "diff"} */ value, /** @type {string} */ text) {
    return h(
      "button",
      {
        type: "button",
        "aria-pressed": () => String(mode() === value),
        class: () => (mode() === value ? "active" : ""),
        onClick: () => setMode(value),
      },
      text,
    );
  }

  /** @param {any} takeoff @param {string} title */
  function quantityTable(takeoff, title) {
    return h(
      "div",
      { class: "compare-col" },
      h("h3", null, title),
      h(
        "table",
        null,
        h(
          "thead",
          null,
          h("tr", null, h("th", null, "Element"), h("th", { class: "num" }, "Quantity"), h("th", null, "Unit")),
        ),
        h(
          "tbody",
          null,
          sortQuantities(takeoff.quantities ?? []).map((/** @type {any} */ q) =>
            h("tr", null, h("td", null, q.element_id), h("td", { class: "num" }, formatQuantity(q.quantity)), h("td", null, q.unit)),
          ),
        ),
      ),
    );
  }

  /** Both takeoffs' quantities as stored, one column each. */
  function sideBySide(/** @type {{ base: any, other: any }} */ s) {
    return h(
      "div",
      { class: "compare-grid" },
      quantityTable(s.base, "Base"),
      quantityTable(s.other, "Other"),
    );
  }

  /** The server's diff: added, removed and changed quantities, keyed by element and unit. */
  function diffView(/** @type {any} */ d) {
    const line = (/** @type {any} */ q) => `${q.element_id} · ${formatQuantity(q.quantity)} ${q.unit}`;
    const none = d.added.length + d.removed.length + d.changed.length === 0;
    return h(
      "div",
      { class: "stack" },
      h(
        "p",
        null,
        `Added ${d.added.length} · Removed ${d.removed.length} · Changed ${d.changed.length} · Unchanged ${d.unchanged}`,
      ),
      d.added.length ? diffList("Added", d.added.map(line)) : null,
      d.removed.length ? diffList("Removed", d.removed.map(line)) : null,
      d.changed.length
        ? diffList(
            "Changed",
            d.changed.map(
              (/** @type {any} */ c) =>
                `${c.element_id} · ${formatQuantity(c.from.quantity)} → ${formatQuantity(c.to.quantity)} ${c.unit}`,
            ),
          )
        : null,
      none ? note("The two takeoffs have the same quantities.") : null,
    );
  }

  /** @param {string} title @param {string[]} lines */
  function diffList(title, lines) {
    return h("section", null, h("h3", null, title), h("ul", { class: "rules" }, lines.map((l) => h("li", null, l))));
  }

  return h(
    "section",
    { class: "panel" },
    h("h2", null, "Compare versions"),
    h(
      "div",
      { class: "row" },
      select(baseId, setBaseId, "Base"),
      select(otherId, setOtherId, "Other"),
      h("div", { class: "toggle", role: "group", "aria-label": "View" }, modeButton("side", "Side by side"), modeButton("diff", "Diff")),
    ),
    () =>
      takeoffs().length < 2
        ? note("Two completed takeoffs are needed to compare.")
        : baseId() === otherId() && baseId()
          ? note("Choose two different takeoffs.")
          : null,
    () => (busy() ? note("Loading…") : null),
    errorLine(error),
    () => {
      if (mode() === "side") {
        const s = sides();
        return s ? sideBySide(s) : null;
      }
      const d = diff();
      return d ? diffView(d) : null;
    },
  );
}
