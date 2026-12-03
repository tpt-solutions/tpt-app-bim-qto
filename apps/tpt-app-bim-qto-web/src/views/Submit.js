// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Takeoff submission form and progress tracker (spec §7, §9; ADR 0015 for polling).
 */
import { createEffect, createSignal, on, onCleanup } from "solid-js";
import h from "solid-js/h";
import { createTakeoff, getTakeoff, listModels, listRuleSets, listTakeoffs } from "../takeoff-api.js";
import { epoch, settings } from "../state.js";
import { formatTime, isInFlight, statusLabel, takeoffLabel } from "../format.js";
import { describe, errorLine, note } from "./common.js";

/** Progress is polled at this interval while a takeoff is pending or running (ADR 0015). */
export const POLL_INTERVAL_MS = 2000;

/** @returns {any} */
export default function SubmitView() {
  const [models, setModels] = createSignal(/** @type {any[]} */ ([]));
  const [ruleSets, setRuleSets] = createSignal(/** @type {any[]} */ ([]));
  const [takeoffs, setTakeoffs] = createSignal(/** @type {any[]} */ ([]));
  const [modelId, setModelId] = createSignal("");
  const [ruleSetId, setRuleSetId] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal("");
  const [trackId, setTrackId] = createSignal("");
  const [tracked, setTracked] = createSignal(/** @type {any} */ (null));

  /** Loads the models, rule sets and takeoffs the form and tracker choose from. */
  async function loadOptions() {
    setError("");
    try {
      const s = settings();
      const [m, r, t] = await Promise.all([listModels(s), listRuleSets(s), listTakeoffs(s)]);
      setModels(m);
      setRuleSets(r);
      setTakeoffs(t);
      if (!m.some((x) => x.id === modelId())) setModelId(m.length ? m[m.length - 1].id : "");
      if (!r.some((x) => x.id === ruleSetId())) setRuleSetId(r.length ? r[0].id : "");
    } catch (e) {
      setError(describe(e));
    }
  }

  /** @param {Event} event */
  async function submit(event) {
    event.preventDefault();
    if (!modelId() || !ruleSetId()) {
      setError("Choose a model and a rule set first.");
      return;
    }
    setBusy(true);
    setError("");
    try {
      // The server runs the job inside the request and returns its final state (ADR 0014).
      const t = await createTakeoff(settings(), { model_id: modelId(), rule_set_id: ruleSetId() });
      setTrackId(t.id);
      setTracked(t);
      setTakeoffs(await listTakeoffs(settings()));
    } catch (e) {
      setError(describe(e));
    } finally {
      setBusy(false);
    }
  }

  createEffect(on(epoch, () => loadOptions()));

  // Poll the tracked takeoff until it leaves pending or running. Stops on cleanup or a new choice.
  createEffect(() => {
    const id = trackId();
    epoch();
    if (!id) return;
    let stopped = false;
    /** @type {ReturnType<typeof setTimeout> | undefined} */
    let timer;

    const tick = async () => {
      try {
        const t = await getTakeoff(settings(), id);
        if (stopped) return;
        setTracked(t);
        if (!isInFlight(t.status)) {
          setTakeoffs(await listTakeoffs(settings()));
          return;
        }
      } catch (e) {
        if (!stopped) setError(describe(e));
        return;
      }
      timer = setTimeout(tick, POLL_INTERVAL_MS);
    };
    tick();

    onCleanup(() => {
      stopped = true;
      if (timer !== undefined) clearTimeout(timer);
    });
  });

  function form() {
    return h(
      "form",
      { class: "stack", onSubmit: submit },
      h(
        "label",
        null,
        "Model ",
        h(
          "select",
          { required: true, onChange: (/** @type {any} */ e) => setModelId(e.currentTarget.value) },
          () =>
            models().map((m) =>
              h("option", { value: m.id, selected: () => m.id === modelId() }, `v${m.version} · ${m.name}`),
            ),
        ),
      ),
      h(
        "label",
        null,
        "Rule set ",
        h(
          "select",
          { required: true, onChange: (/** @type {any} */ e) => setRuleSetId(e.currentTarget.value) },
          () =>
            ruleSets().map((r) =>
              h("option", { value: r.id, selected: () => r.id === ruleSetId() }, `${r.name} (${r.standard})`),
            ),
        ),
      ),
      h("button", { type: "submit", disabled: () => busy() || !modelId() || !ruleSetId() }, () =>
        busy() ? "Running takeoff…" : "Start takeoff",
      ),
      () => (models().length === 0 ? note("No models yet. Register a neutral model first.") : null),
      () => (ruleSets().length === 0 ? note("No rule sets yet. Create one in the rule builder.") : null),
    );
  }

  function progress() {
    return h(
      "section",
      { class: "stack" },
      h("h3", null, "Progress"),
      h(
        "label",
        null,
        "Track takeoff ",
        h(
          "select",
          { onChange: (/** @type {any} */ e) => setTrackId(e.currentTarget.value) },
          h("option", { value: "" }, "Choose a takeoff"),
          () =>
            takeoffs().map((t) =>
              h("option", { value: t.id, selected: () => t.id === trackId() }, takeoffLabel(t)),
            ),
        ),
      ),
      () => {
        const t = tracked();
        if (!t) return note("No takeoff selected.");
        return h(
          "div",
          { class: "status", "data-status": t.status },
          h("p", null, `Status: ${statusLabel(t.status)}`),
          t.failure_reason ? h("p", { class: "error" }, `Reason: ${t.failure_reason}`) : null,
          h("p", { class: "muted" }, `Created ${formatTime(t.created_at)}`),
          isInFlight(t.status)
            ? note(`Checking every ${POLL_INTERVAL_MS / 1000} s until the takeoff finishes.`)
            : null,
        );
      },
    );
  }

  return h(
    "section",
    { class: "panel" },
    h("h2", null, "Start a takeoff"),
    form(),
    errorLine(error),
    progress(),
  );
}
