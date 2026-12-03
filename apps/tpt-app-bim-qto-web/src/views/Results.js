// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Quantity results table for one takeoff. Clicking a quantity opens a side panel with the
 * measurement it came from, the rule set it used, and its audit events (spec §9, §8).
 */
import { createEffect, createResource, createSignal, For, on } from "solid-js";
import h from "solid-js/h";
import { auditFor, formatQuantity, formatTime, shortId, sortQuantities, statusLabel, takeoffLabel } from "../format.js";
import { getAudit, getRuleSet, getTakeoff, listTakeoffs } from "../takeoff-api.js";
import { epoch, settings } from "../state.js";
import { describe, errorLine, note } from "./common.js";

/** @returns {any} */
export default function ResultsView() {
  const [takeoffs, setTakeoffs] = createSignal(/** @type {any[]} */ ([]));
  const [takeoffId, setTakeoffId] = createSignal("");
  const [detail, setDetail] = createSignal(/** @type {any} */ (null));
  const [audit, setAudit] = createSignal(/** @type {any[]} */ ([]));
  const [selected, setSelected] = createSignal(/** @type {any} */ (null));
  const [error, setError] = createSignal("");
  const [loading, setLoading] = createSignal(false);

  // The rule set is fetched only when a quantity is selected. Solid caches it per id.
  const [ruleSet] = createResource(
    () => selected()?.provenance?.rule_id || null,
    (ruleId) => getRuleSet(settings(), ruleId),
  );

  /** Reloads the takeoff list and keeps the current choice if it still exists. */
  async function refreshList() {
    setError("");
    try {
      const items = await listTakeoffs(settings());
      setTakeoffs(items);
      if (!items.some((t) => t.id === takeoffId())) {
        setTakeoffId(items.length ? items[0].id : "");
      }
    } catch (e) {
      setError(describe(e));
    }
  }

  /** @param {string} id */
  async function loadDetail(id) {
    setDetail(null);
    setAudit([]);
    setSelected(null);
    if (!id) return;
    setLoading(true);
    setError("");
    try {
      const [d, a] = await Promise.all([getTakeoff(settings(), id), getAudit(settings(), id)]);
      setDetail(d);
      setAudit(a);
    } catch (e) {
      setError(describe(e));
    } finally {
      setLoading(false);
    }
  }

  // Reload when the project or token changes, and when the takeoff choice changes.
  createEffect(on(epoch, () => refreshList()));
  createEffect(on(takeoffId, (id) => loadDetail(id)));

  const measurementFor = (/** @type {any} */ q) =>
    detail()?.measurements?.find((m) => m.id === q.provenance?.measurement_id) ?? null;

  function picker() {
    return h(
      "label",
      null,
      "Takeoff ",
      h(
        "select",
        { onChange: (/** @type {any} */ e) => setTakeoffId(e.currentTarget.value) },
        () =>
          takeoffs().map((t) =>
            h("option", { value: t.id, selected: () => t.id === takeoffId() }, takeoffLabel(t)),
          ),
      ),
    );
  }

  function table(/** @type {any} */ d) {
    return h(
      "div",
      { class: "table-wrap" },
      h(
        "table",
        null,
        h(
          "thead",
          null,
          h(
            "tr",
            null,
            h("th", null, "Element"),
            h("th", null, "Classification"),
            h("th", { class: "num" }, "Quantity"),
            h("th", null, "Unit"),
          ),
        ),
        h(
          "tbody",
          null,
          h(For, { each: () => sortQuantities(d.quantities ?? []) }, (/** @type {any} */ q) =>
            h(
              "tr",
              { class: () => (selected()?.id === q.id ? "selected" : "") },
              h(
                "td",
                null,
                h(
                  "button",
                  { type: "button", class: "link", onClick: () => setSelected(q) },
                  q.element_id,
                ),
              ),
              h("td", null, q.classification),
              h("td", { class: "num" }, formatQuantity(q.quantity)),
              h("td", null, q.unit),
            ),
          ),
        ),
      ),
      (d.quantities ?? []).length === 0 ? note("This takeoff produced no quantities.") : null,
    );
  }

  /** Side panel for the selected quantity: value, measurement, rule set, audit trail. */
  function sidePanel() {
    return () => {
      const q = selected();
      if (!q) return null;
      const m = measurementFor(q);
      return h(
        "aside",
        { class: "side", "aria-label": "Quantity details" },
        h(
          "div",
          { class: "row" },
          h("h3", null, `Element ${q.element_id}`),
          h("button", { type: "button", onClick: () => setSelected(null) }, "Close"),
        ),
        h("h4", null, "Quantity"),
        h(
          "dl",
          null,
          h("dt", null, "Value"),
          h("dd", null, `${formatQuantity(q.quantity)} ${q.unit}`),
          h("dt", null, "Classification"),
          h("dd", null, q.classification),
          h("dt", null, "Computed"),
          h("dd", null, formatTime(q.provenance?.computed_at)),
        ),
        h("h4", null, "Measurement"),
        m
          ? h(
              "dl",
              null,
              h("dt", null, "Measured value"),
              h("dd", null, `${formatQuantity(m.value)} ${m.unit}`),
              h("dt", null, "Measurement id"),
              h("dd", { title: m.id }, shortId(m.id)),
              h("dt", null, "Measured at"),
              h("dd", null, formatTime(m.measured_at)),
            )
          : note("No measurement stored for this quantity."),
        h("h4", null, "Rule set"),
        () => {
          if (ruleSet.error) return errorLine(() => describe(ruleSet.error))();
          const r = ruleSet();
          if (!r) return note("Loading rule set…");
          return h(
            "div",
            null,
            h("p", null, `${r.name} (${r.standard})`),
            h(
              "ul",
              { class: "rules" },
              (r.rules ?? []).map((/** @type {any} */ rule) =>
                h("li", null, `${rule.target} · ${rule.category} · waste ${rule.waste}`),
              ),
            ),
          );
        },
        h("h4", null, "Audit trail"),
        auditFor(audit(), q.id).length === 0
          ? note("No audit events.")
          : h(
              "ol",
              { class: "audit" },
              auditFor(audit(), q.id).map((/** @type {any} */ e) =>
                h(
                  "li",
                  null,
                  `${e.kind} · ${formatQuantity(e.new_value)} · ${e.changed_by} · ${formatTime(e.changed_at)}`,
                ),
              ),
            ),
      );
    };
  }

  return h(
    "section",
    { class: "panel" },
    h("h2", null, "Quantity results"),
    h(
      "div",
      { class: "row" },
      picker(),
      h("button", { type: "button", onClick: () => refreshList() }, "Refresh"),
    ),
    errorLine(error),
    () => (loading() ? note("Loading…") : null),
    () => {
      const d = detail();
      if (!d) {
        return takeoffs().length === 0
          ? note("No takeoffs yet. Start one from the Submit tab.")
          : null;
      }
      if (d.status !== "completed") {
        return note(
          `This takeoff is ${statusLabel(d.status)}.${d.failure_reason ? ` Reason: ${d.failure_reason}` : ""}`,
        );
      }
      return h("div", { class: "results" }, table(d), sidePanel());
    },
  );
}
