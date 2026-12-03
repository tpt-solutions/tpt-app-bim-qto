// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Takeoffs for one project: start a job, track its progress, browse quantity results with their
 * audit trail, and compare two versions (spec §7, §9). The views hold no domain logic; the server
 * computes every quantity, status and diff.
 */
import h from "solid-js/h";
import { epoch, setEpoch, setSettings } from "../state.js";
import SubmitView from "../views/Submit.js";
import ResultsView from "../views/Results.js";
import CompareView from "../views/Compare.js";

/** @param {{ pid: string }} props */
export function TakeoffsScreen(props) {
  // Point the shared project signal at this route's project before the child views read it.
  // Bumping the epoch makes each view reload its data for that project.
  setSettings({ project: props.pid });
  setEpoch(epoch() + 1);

  return h(
    "div",
    { class: "stack" },
    h(SubmitView, {}),
    h(ResultsView, {}),
    h(CompareView, {}),
  );
}
