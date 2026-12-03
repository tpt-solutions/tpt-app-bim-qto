// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Projects created from this browser, remembered in localStorage. The server has
 * no project list yet, so this list is the fallback. Storage is injected for tests.
 */

/** @typedef {import('./types.js').Project} Project */
/** @typedef {import('./session.js').KeyValueStorage} KeyValueStorage */

export const PROJECTS_KEY = "tpt-bim-qto.projects";

/**
 * Read the remembered projects. Malformed entries are dropped, not thrown.
 * @param {KeyValueStorage} storage
 * @returns {Project[]}
 */
export function readLocalProjects(storage) {
  const raw = storage.getItem(PROJECTS_KEY);
  if (!raw) return [];
  let parsed;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return [];
  }
  if (!Array.isArray(parsed)) return [];
  return parsed.filter(
    (p) => p && typeof p.id === "string" && typeof p.name === "string",
  );
}

/**
 * Add a project to the front of the remembered list, replacing any entry with the same id.
 * @param {KeyValueStorage} storage
 * @param {Project} project
 * @returns {Project[]} The updated list.
 */
export function rememberProject(storage, project) {
  const next = [
    { id: project.id, name: project.name },
    ...readLocalProjects(storage).filter((p) => p.id !== project.id),
  ];
  storage.setItem(PROJECTS_KEY, JSON.stringify(next));
  return next;
}

/**
 * Show server projects first, then any local-only projects. When the server has no
 * list (null), the local list is shown alone.
 * @param {Project[] | null} remote
 * @param {Project[]} local
 * @returns {Project[]}
 */
export function mergeProjects(remote, local) {
  if (remote === null) return local;
  const known = new Set(remote.map((p) => p.id));
  return [...remote, ...local.filter((p) => !known.has(p.id))];
}
