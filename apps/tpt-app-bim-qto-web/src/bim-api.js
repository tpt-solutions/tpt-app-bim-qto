// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Client for the tpt-app-bim model routes that the 3D viewer reads (docs/api in tpt-app-bim):
 *   GET /api/v1/projects/:pid/models/:mid/gltf      glTF 2.0 JSON, one node per element
 *   GET /api/v1/projects/:pid/models/:mid/elements  [{index, element, name, category}]
 *
 * `base` is the tpt-app-bim origin, or "" for same origin. The bearer token is the one this app
 * holds, because both services take the same JWT (ADR 0003).
 */
import { currentToken } from "./takeoff-api.js";

/**
 * @param {string} base
 * @param {string} pid
 * @param {string} mid
 * @param {string} rest
 */
function modelUrl(base, pid, mid, rest) {
  return `${base}/api/v1/projects/${encodeURIComponent(pid)}/models/${encodeURIComponent(mid)}${rest}`;
}

/**
 * @param {string} url
 * @returns {Promise<Response>}
 */
async function get(url) {
  const token = currentToken();
  const res = await fetch(url, {
    headers: token ? { Authorization: `Bearer ${token}`, Accept: "model/gltf+json, application/json" } : { Accept: "model/gltf+json, application/json" },
  });
  if (!res.ok) {
    throw new Error(`The model could not be loaded (HTTP ${res.status}).`);
  }
  return res;
}

/** @param {string} base @param {string} pid @param {string} mid @returns {Promise<string>} glTF JSON text */
export async function getGltfText(base, pid, mid) {
  return (await get(modelUrl(base, pid, mid, "/gltf"))).text();
}

/**
 * @param {string} base @param {string} pid @param {string} mid
 * @returns {Promise<{ index: number, element: string, name: string, category: string }[]>}
 */
export async function getModelElements(base, pid, mid) {
  const body = await (await get(modelUrl(base, pid, mid, "/elements"))).json();
  return body.items ?? body;
}
