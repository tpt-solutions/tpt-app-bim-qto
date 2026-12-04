// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Measurement rule builder (spec §9). Create or edit one rule set.
 *
 * Parts are dragged from the palette into the ordered list, and rows are dragged to reorder.
 * Every part also has a button (Add, Up, Down, Remove), so the builder works without a pointer.
 * Validation runs in WASM on every change, using the same rules as the server.
 */
import { createMemo, createSignal, Index, onMount } from "solid-js";
import h from "solid-js/h";
import { ApiError } from "../api.js";
import { messageFor } from "../messages.js";
import { pathFor } from "../router.js";
import {
  fromDocument,
  insertRule,
  localProblems,
  moveRule,
  newRule,
  removeRule,
  setProblems,
  toDocument,
  updateRule,
  violationsForRule,
} from "../rule-model.js";

/** Used until the WASM bindings load, so the standard selector is never empty. */
const FALLBACK_STANDARDS = ["NRM2", "CESMM4", "MasterFormat", "Custom"];
const FALLBACK_TARGETS = ["concrete", "formwork", "rebar", "paint", "flooring"];

const TARGET_LABELS = {
  concrete: "Concrete",
  formwork: "Formwork",
  rebar: "Rebar",
  paint: "Paint",
  flooring: "Flooring",
};

/** @param {string} target */
const labelFor = (target) => TARGET_LABELS[target] ?? target;

/**
 * Drag payloads travel as text/plain JSON, so a drop from another page is ignored.
 * @param {DragEvent} event
 * @param {{ kind: "target", target: string } | { kind: "rule", index: number }} payload
 */
function writePayload(event, payload) {
  event.dataTransfer?.setData("text/plain", JSON.stringify(payload));
  if (event.dataTransfer) event.dataTransfer.effectAllowed = "copyMove";
}

/** @param {DragEvent} event */
function readPayload(event) {
  try {
    const parsed = JSON.parse(event.dataTransfer?.getData("text/plain") ?? "");
    if (parsed?.kind === "target" && typeof parsed.target === "string") return parsed;
    if (parsed?.kind === "rule" && Number.isInteger(parsed.index)) return parsed;
  } catch {
    // Not one of ours.
  }
  return null;
}

/**
 * @param {{
 *   api: ReturnType<typeof import("../api.js").createApi>,
 *   validator: () => ReturnType<typeof import("../validator.js").createValidator> | null,
 *   pid: string,
 *   rid?: string,
 *   navigate: (path: string) => void,
 * }} props
 */
export function RuleBuilder(props) {
  const [name, setName] = createSignal("");
  const [standard, setStandard] = createSignal("NRM2");
  const [rules, setRules] = createSignal(/** @type {any[]} */ ([]));
  const [loading, setLoading] = createSignal(Boolean(props.rid));
  const [loadError, setLoadError] = createSignal(/** @type {string | null} */ (null));
  const [saving, setSaving] = createSignal(false);
  const [saveError, setSaveError] = createSignal(/** @type {string | null} */ (null));
  const [serverProblems, setServerProblems] = createSignal(
    /** @type {{ path: string, message: string }[]} */ ([]),
  );
  const [dropAt, setDropAt] = createSignal(/** @type {number | null} */ (null));

  const standards = () => props.validator()?.standards ?? FALLBACK_STANDARDS;
  const targets = () => props.validator()?.targets.map((t) => t.target) ?? FALLBACK_TARGETS;

  /**
   * What the builder shows about the current state.
   * status: "valid" | "invalid" | "unavailable" (no WASM; the server still checks on save).
   */
  const report = createMemo(() => {
    const state = { name: name(), standard: standard(), rules: rules() };
    const local = localProblems(state.rules);
    if (local.length > 0) return { status: "invalid", count: 0, violations: local };
    const validator = props.validator();
    if (!validator) return { status: "unavailable", count: 0, violations: [] };
    const result = validator.validate(toDocument(state));
    if (result.ok) return { status: "valid", count: result.rules, violations: [] };
    if (result.error === "malformed") {
      return { status: "invalid", count: 0, violations: [{ path: "", message: result.message }] };
    }
    return { status: "invalid", count: 0, violations: result.violations };
  });

  onMount(async () => {
    if (!props.rid) {
      setStandard(standards()[0]);
      return;
    }
    try {
      const fresh = fromDocument((await props.api.getRuleSet(props.pid, props.rid)).document);
      setName(fresh.name);
      setStandard(fresh.standard);
      setRules(fresh.rules);
    } catch (err) {
      setLoadError(messageFor(err));
    } finally {
      setLoading(false);
    }
  });

  const addRule = (/** @type {string} */ target) =>
    setRules(insertRule(rules(), rules().length, newRule(target)));
  const removeAt = (/** @type {number} */ index) => setRules(removeRule(rules(), index));
  const moveTo = (/** @type {number} */ from, /** @type {number} */ to) =>
    setRules(moveRule(rules(), from, to));
  const patch = (/** @type {number} */ index, /** @type {Record<string, string>} */ change) =>
    setRules(updateRule(rules(), index, change));

  /**
   * Handle a drop before row `index` (or at the end, when index is the row count).
   * @param {DragEvent} event
   * @param {number} index
   */
  function dropBefore(event, index) {
    event.preventDefault();
    event.stopPropagation();
    setDropAt(null);
    const payload = readPayload(event);
    if (!payload) return;
    if (payload.kind === "target") {
      setRules(insertRule(rules(), index, newRule(payload.target)));
    } else {
      // Removing the dragged row shifts later rows up by one, so the insert point moves too.
      const to = payload.index < index ? index - 1 : index;
      moveTo(payload.index, to);
    }
  }

  async function save(event) {
    event.preventDefault();
    setSaveError(null);
    setServerProblems([]);
    if (report().status === "invalid") return;
    setSaving(true);
    try {
      const document = toDocument({ name: name(), standard: standard(), rules: rules() });
      if (props.rid) {
        await props.api.updateRuleSet(props.pid, props.rid, document);
      } else {
        await props.api.createRuleSet(props.pid, document);
      }
      props.navigate(pathFor("ruleSets", { pid: props.pid }));
    } catch (err) {
      if (err instanceof ApiError && err.status === 422) {
        setServerProblems(err.violations);
      } else {
        setSaveError(messageFor(err));
      }
    } finally {
      setSaving(false);
    }
  }

  const statusText = () => {
    const r = report();
    if (r.status === "valid") return `Valid: ${r.count} rule${r.count === 1 ? "" : "s"}.`;
    if (r.status === "unavailable") {
      return "Live validation is unavailable. The server checks the rule set on save.";
    }
    return `${r.violations.length} problem${r.violations.length === 1 ? "" : "s"} to fix before saving.`;
  };

  /** @param {{ path: string, message: string }} v */
  const problemText = (v) => (v.path ? `${v.path}: ${v.message}` : v.message);

  /**
   * One row of the ordered list. `item` is reactive; `i` is fixed for the row's lifetime.
   * @param {() => any} item
   * @param {number} i
   */
  function ruleRow(item, i) {
    return h(
      "li",
      {
        class: () => (dropAt() === i ? "rule drop-before" : "rule"),
        draggable: true,
        ondragstart: (e) => writePayload(e, { kind: "rule", index: i }),
        ondragover: (e) => {
          e.preventDefault();
          e.stopPropagation();
          setDropAt(i);
        },
        ondragleave: () => {
          if (dropAt() === i) setDropAt(null);
        },
        ondrop: (e) => dropBefore(e, i),
        ondragend: () => setDropAt(null),
      },
      h("span", { class: "handle", "aria-hidden": "true" }, "⋮⋮"),
      h(
        "select",
        {
          "aria-label": `Target for rule ${i + 1}`,
          onchange: (e) => patch(i, { target: e.currentTarget.value }),
        },
        () =>
          targets().map((t) =>
            h("option", { value: t, selected: () => item().target === t }, labelFor(t)),
          ),
      ),
      h("input", {
        type: "text",
        "aria-label": `Category for rule ${i + 1}`,
        placeholder: "e.g. wall",
        maxlength: 100,
        value: () => item().category,
        oninput: (e) => patch(i, { category: e.currentTarget.value }),
      }),
      h("input", {
        type: "number",
        "aria-label": `Waste ratio for rule ${i + 1}`,
        min: 0,
        max: 1,
        step: 0.01,
        value: () => String(item().waste),
        oninput: (e) => patch(i, { waste: e.currentTarget.value }),
      }),
      h("input", {
        type: "text",
        "aria-label": `Your code for rule ${i + 1}`,
        placeholder: "your code, e.g. C25/30",
        maxlength: 50,
        value: () => item().code ?? "",
        oninput: (e) => patch(i, { code: e.currentTarget.value }),
      }),
      h("input", {
        type: "text",
        "aria-label": `Note for rule ${i + 1}`,
        placeholder: "why this waste (optional)",
        maxlength: 500,
        value: () => item().note ?? "",
        oninput: (e) => patch(i, { note: e.currentTarget.value }),
      }),
      h(
        "button",
        {
          type: "button",
          "aria-label": `Move rule ${i + 1} up`,
          disabled: () => i === 0,
          onclick: () => moveTo(i, i - 1),
        },
        "↑",
      ),
      h(
        "button",
        {
          type: "button",
          "aria-label": `Move rule ${i + 1} down`,
          disabled: () => i >= rules().length - 1,
          onclick: () => moveTo(i, i + 1),
        },
        "↓",
      ),
      h(
        "button",
        {
          type: "button",
          "aria-label": `Remove rule ${i + 1}`,
          onclick: () => removeAt(i),
        },
        "Remove",
      ),
      h(
        "ul",
        { class: "problems" },
        () =>
          violationsForRule(report().violations, i).map((v) =>
            h("li", { class: "error" }, v.message),
          ),
      ),
    );
  }

  return h(
    "section",
    { class: "panel" },
    h("h2", null, () => (props.rid ? "Edit rule set" : "New rule set")),
    () => (loadError() ? h("p", { class: "error", role: "alert" }, loadError()) : null),
    () => (loading() ? h("p", { class: "muted" }, "Loading…") : null),
    h(
      "form",
      { class: "builder", onsubmit: save },
      h(
        "div",
        { class: "stack" },
        h(
          "label",
          null,
          "Name",
          h("input", {
            type: "text",
            required: true,
            maxlength: 200,
            value: () => name(),
            oninput: (e) => setName(e.currentTarget.value),
          }),
        ),
        h(
          "label",
          null,
          "Standard",
          h(
            "select",
            { onchange: (e) => setStandard(e.currentTarget.value) },
            () =>
              standards().map((s) =>
                h("option", { value: s, selected: () => standard() === s }, s),
              ),
          ),
        ),
      ),
      h(
        "div",
        { class: "palette", "aria-label": "Rule parts" },
        h("p", { class: "muted" }, "Drag a part into the list, or select Add."),
        () =>
          targets().map((t) =>
            h(
              "button",
              {
                type: "button",
                class: "chip",
                draggable: true,
                ondragstart: (e) => writePayload(e, { kind: "target", target: t }),
                onclick: () => addRule(t),
              },
              `Add ${labelFor(t)}`,
            ),
          ),
      ),
      h(
        "ol",
        {
          class: "rule-list",
          "aria-label": "Rules, in order",
          ondragover: (e) => {
            e.preventDefault();
            setDropAt(rules().length);
          },
          ondragleave: () => setDropAt(null),
          ondrop: (e) => dropBefore(e, rules().length),
        },
        h(Index, { each: rules }, (item, i) => ruleRow(item, i)),
        () =>
          rules().length === 0
            ? h("li", { class: "muted" }, "No rules yet. Add a part to start.")
            : null,
      ),
      h(
        "div",
        { class: "status", role: "status", "aria-live": "polite" },
        () => statusText(),
        () =>
          setProblems(report().violations).length > 0
            ? h(
                "ul",
                { class: "problems" },
                setProblems(report().violations).map((v) =>
                  h("li", { class: "error" }, problemText(v)),
                ),
              )
            : null,
      ),
      () =>
        serverProblems().length > 0
          ? h(
              "div",
              { class: "error", role: "alert" },
              h("p", null, "The server rejected the rule set:"),
              h(
                "ul",
                null,
                serverProblems().map((v) => h("li", null, problemText(v))),
              ),
            )
          : null,
      () => (saveError() ? h("p", { class: "error", role: "alert" }, saveError()) : null),
      h(
        "div",
        { class: "row" },
        h(
          "button",
          {
            type: "submit",
            disabled: () => saving() || loading() || report().status === "invalid",
          },
          () => (saving() ? "Saving…" : props.rid ? "Save changes" : "Create rule set"),
        ),
        h("a", { href: `#${pathFor("ruleSets", { pid: props.pid })}` }, "Cancel"),
      ),
    ),
  );
}
