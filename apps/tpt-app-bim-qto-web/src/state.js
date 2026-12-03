// SPDX-License-Identifier: MIT OR Apache-2.0
/** Signals shared by the views. Kept small: each view loads its own data. */
import { createSignal } from "solid-js";
import { loadSettings } from "./settings.js";

/** @type {[() => { project: string }, (v: { project: string }) => void]} */
export const [settings, setSettings] = createSignal(loadSettings());

/** @type {[() => string, (v: string) => void]} */
export const [view, setView] = createSignal("results");

/** Bumped when the project or sign-in changes, so views reload. */
/** @type {[() => number, (v: number) => void]} */
export const [epoch, setEpoch] = createSignal(0);
