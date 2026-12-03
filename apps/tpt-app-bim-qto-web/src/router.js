// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Hash routes and route guards. Pure functions, so they are unit-tested without a DOM.
 *
 *   #/login
 *   #/projects
 *   #/projects/:pid
 *   #/projects/:pid/rules
 *   #/projects/:pid/rules/new
 *   #/projects/:pid/rules/:rid
 *   #/projects/:pid/takeoffs
 *   #/projects/:pid/models/:mid
 */

/**
 * @typedef {{ name: "login" | "projects" | "project" | "ruleSets" | "ruleNew" | "ruleEdit" | "takeoffs" | "model" | "notFound",
 *             params: Record<string, string> }} Route
 */

/**
 * The path part of a location hash: "#/projects/p1" -> "/projects/p1". Empty hash -> "/".
 * @param {string} hash
 */
export function pathFromHash(hash) {
  const raw = hash.startsWith("#") ? hash.slice(1) : hash;
  const path = raw.split("?")[0] || "/";
  return path.startsWith("/") ? path : `/${path}`;
}

/**
 * @param {string} path
 * @returns {Route}
 */
export function matchRoute(path) {
  // Segments arrive percent-encoded (as `pathFor` builds them); ids are matched decoded.
  const parts = path
    .split("/")
    .filter((p) => p.length > 0)
    .map(decodeSegment);
  const [a, b, c, d] = parts;

  if (parts.length === 0) return { name: "projects", params: {} };
  if (a === "login" && parts.length === 1) return { name: "login", params: {} };
  if (a !== "projects") return { name: "notFound", params: {} };
  if (parts.length === 1) return { name: "projects", params: {} };
  if (parts.length === 2) return { name: "project", params: { pid: b } };
  if (c === "takeoffs" && parts.length === 3) return { name: "takeoffs", params: { pid: b } };
  if (c === "models" && parts.length === 4) return { name: "model", params: { pid: b, mid: d } };
  if (c !== "rules") return { name: "notFound", params: {} };
  if (parts.length === 3) return { name: "ruleSets", params: { pid: b } };
  if (parts.length === 4 && d === "new") return { name: "ruleNew", params: { pid: b } };
  if (parts.length === 4) return { name: "ruleEdit", params: { pid: b, rid: d } };
  return { name: "notFound", params: {} };
}

/** @param {string} segment A path segment; malformed escapes are kept as written. */
function decodeSegment(segment) {
  try {
    return decodeURIComponent(segment);
  } catch {
    return segment;
  }
}

/**
 * Where to send the user instead of showing `route`, or null to show it.
 * Signed-out users reach only the login screen; signed-in users are kept off it.
 * @param {Route} route
 * @param {boolean} signedIn
 * @returns {string | null}
 */
export function guard(route, signedIn) {
  if (route.name === "login") return signedIn ? "/projects" : null;
  if (!signedIn) return "/login";
  if (route.name === "notFound") return "/projects";
  return null;
}

/**
 * Build a path for a named route.
 * @param {"login" | "projects" | "project" | "ruleSets" | "ruleNew" | "ruleEdit" | "takeoffs" | "model"} name
 * @param {Record<string, string>} [params]
 */
export function pathFor(name, params = {}) {
  const pid = encodeURIComponent(params.pid ?? "");
  switch (name) {
    case "login":
      return "/login";
    case "projects":
      return "/projects";
    case "project":
      return `/projects/${pid}`;
    case "ruleSets":
      return `/projects/${pid}/rules`;
    case "ruleNew":
      return `/projects/${pid}/rules/new`;
    case "takeoffs":
      return `/projects/${pid}/takeoffs`;
    case "model":
      return `/projects/${pid}/models/${encodeURIComponent(params.mid ?? "")}`;
    case "ruleEdit":
      return `/projects/${pid}/rules/${encodeURIComponent(params.rid ?? "")}`;
    default:
      throw new Error(`unknown route ${name}`);
  }
}
