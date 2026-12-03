// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Pure helpers for the 3D viewer: map a picked glTF node to its element, and an element to its
 * quantity rows. No DOM and no three.js import, so these run under `node --test`.
 *
 * The glTF node index is the `index` from GET .../models/:mid/elements (tpt-app-bim ADR-0018).
 */

/**
 * @typedef {{ index: number, element: string, name: string, category: string }} ModelElement
 */

/**
 * @param {ModelElement[]} elements
 * @returns {Map<number, ModelElement>} keyed by glTF node index
 */
export function elementsByNode(elements) {
  return new Map(elements.map((e) => [e.index, e]));
}

/**
 * Walks up from a picked object until one has a glTF node association.
 * @param {{ parent: any }} hit the picked object
 * @param {(obj: any) => { nodes?: number } | undefined} lookup GLTFParser associations
 * @returns {number | null} the glTF node index, or null if none is found
 */
export function nodeIndexOf(hit, lookup) {
  for (let obj = hit; obj; obj = obj.parent) {
    const nodes = lookup(obj)?.nodes;
    if (typeof nodes === "number") return nodes;
  }
  return null;
}

/**
 * Quantity rows for one element, from a takeoff's quantities.
 * @param {{ element_id: string }[]} quantities
 * @param {string} elementId
 */
export function quantitiesForElement(quantities, elementId) {
  return quantities.filter((q) => q.element_id === elementId);
}
