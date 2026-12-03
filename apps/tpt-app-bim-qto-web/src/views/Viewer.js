// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * 3D model viewer (spec §9). WebGL through three.js (MIT). It loads the glTF that tpt-app-bim
 * serves for a model, and a click on an element shows that element's quantity rows from the latest
 * completed takeoff. The server computes geometry and quantities; this view only renders and
 * selects.
 */
import * as THREE from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { createEffect, createSignal, on, onCleanup, onMount } from "solid-js";
import h from "solid-js/h";
import { getGltfText, getModelElements } from "../bim-api.js";
import { formatQuantity, formatTime, statusLabel } from "../format.js";
import { elementsByNode, nodeIndexOf, quantitiesForElement } from "../lib/viewer.js";
import { getTakeoff, listTakeoffs } from "../takeoff-api.js";
import { saveBimBase, loadBimBase } from "../settings.js";
import { epoch, setEpoch, setSettings, settings } from "../state.js";
import { describe, errorLine, note } from "./common.js";

const HIGHLIGHT = new THREE.Color(0x3a3a00);

/** @param {{ pid: string, mid: string }} props */
export default function ModelViewerView(props) {
  setSettings({ project: props.pid });
  setEpoch(epoch() + 1);

  const [base, setBase] = createSignal(loadBimBase());
  const [elements, setElements] = createSignal(/** @type {any[]} */ ([]));
  const [selected, setSelected] = createSignal(/** @type {any} */ (null));
  const [takeoff, setTakeoff] = createSignal(/** @type {any} */ (null));
  const [status, setStatus] = createSignal("");
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);

  let container = /** @type {HTMLElement | null} */ (null);
  let renderer = /** @type {THREE.WebGLRenderer | null} */ (null);
  let controls = /** @type {OrbitControls | null} */ (null);
  let scene = /** @type {THREE.Scene | null} */ (null);
  let camera = /** @type {THREE.PerspectiveCamera | null} */ (null);
  let parser = /** @type {any} */ (null);
  let frame = 0;
  let loaded = /** @type {THREE.Object3D | null} */ (null);
  let meshesByNode = /** @type {Map<number, THREE.Mesh[]>} */ (new Map());

  function resize() {
    if (!renderer || !camera || !container) return;
    const w = Math.max(container.clientWidth, 1);
    const hgt = Math.max(container.clientHeight, 1);
    renderer.setSize(w, hgt, false);
    camera.aspect = w / hgt;
    camera.updateProjectionMatrix();
  }

  function initScene() {
    if (!container) return;
    scene = new THREE.Scene();
    scene.background = new THREE.Color(0xf4f4f2);
    camera = new THREE.PerspectiveCamera(45, 1, 0.01, 10000);
    camera.position.set(10, 10, 10);
    scene.add(new THREE.HemisphereLight(0xffffff, 0x444444, 2.2));
    const sun = new THREE.DirectionalLight(0xffffff, 1.2);
    sun.position.set(5, 10, 7);
    scene.add(sun);
    renderer = new THREE.WebGLRenderer({ antialias: true });
    container.appendChild(renderer.domElement);
    controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    renderer.domElement.addEventListener("click", onPick);
    window.addEventListener("resize", resize);
    resize();

    const tick = () => {
      frame = requestAnimationFrame(tick);
      controls?.update();
      if (renderer && scene && camera) renderer.render(scene, camera);
    };
    tick();
  }

  /** Removes the previous model so a reload never stacks two copies. */
  function clearModel() {
    if (!scene || !loaded) return;
    scene.remove(loaded);
    loaded.traverse((o) => {
      if (o instanceof THREE.Mesh) {
        o.geometry.dispose();
        (Array.isArray(o.material) ? o.material : [o.material]).forEach((m) => m.dispose());
      }
    });
    loaded = null;
    meshesByNode = new Map();
  }

  /** Loads the model's glTF and element index, then places the model in the scene. */
  async function load() {
    setError("");
    setSelected(null);
    setBusy(true);
    setStatus("Loading model…");
    try {
      const s = settings();
      const [text, items] = await Promise.all([
        getGltfText(base(), s.project, props.mid),
        getModelElements(base(), s.project, props.mid),
      ]);
      setElements(items);
      await placeGltf(text);
      setStatus(`${items.length} elements`);
    } catch (e) {
      setError(describe(e));
      setStatus("");
    } finally {
      setBusy(false);
    }
  }

  /** @param {string} text */
  function placeGltf(text) {
    return new Promise((resolve, reject) => {
      new GLTFLoader().parse(
        text,
        "",
        (gltf) => {
          if (!scene || !camera || !controls) return resolve(undefined);
          clearModel();
          parser = gltf.parser;
          loaded = gltf.scene;
          scene.add(loaded);
          indexMeshes(loaded);
          frameModel(loaded);
          resolve(undefined);
        },
        (err) => reject(err),
      );
    });
  }

  /** Maps each glTF node index to the meshes under it, so a highlight can reach them. */
  function indexMeshes(root) {
    meshesByNode = new Map();
    root.traverse((o) => {
      if (!(o instanceof THREE.Mesh)) return;
      const idx = nodeIndexOf(o, (x) => parser?.associations.get(x));
      if (idx === null) return;
      const list = meshesByNode.get(idx) ?? [];
      list.push(o);
      meshesByNode.set(idx, list);
    });
  }

  /** Fits the camera to the model's bounds. */
  function frameModel(root) {
    if (!camera || !controls) return;
    const box = new THREE.Box3().setFromObject(root);
    if (box.isEmpty()) return;
    const center = box.getCenter(new THREE.Vector3());
    const size = box.getSize(new THREE.Vector3()).length() || 1;
    controls.target.copy(center);
    camera.position.copy(center).add(new THREE.Vector3(size, size * 0.8, size));
    camera.near = size / 1000;
    camera.far = size * 100;
    camera.updateProjectionMatrix();
    controls.update();
  }

  /** @param {MouseEvent} event */
  function onPick(event) {
    if (!renderer || !camera || !scene || !parser) return;
    const rect = renderer.domElement.getBoundingClientRect();
    const ndc = new THREE.Vector2(
      ((event.clientX - rect.left) / rect.width) * 2 - 1,
      -((event.clientY - rect.top) / rect.height) * 2 + 1,
    );
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, camera);
    const hit = ray.intersectObject(scene, true)[0];
    if (!hit) {
      choose(null);
      return;
    }
    const idx = nodeIndexOf(hit.object, (x) => parser.associations.get(x));
    const element = idx === null ? null : elementsByNode(elements()).get(idx) ?? null;
    choose(element);
  }

  /** @param {any} element */
  function choose(element) {
    for (const meshes of meshesByNode.values()) {
      for (const m of meshes) {
        const mats = Array.isArray(m.material) ? m.material : [m.material];
        mats.forEach((mat) => mat.emissive?.set(0x000000));
      }
    }
    setSelected(element);
    if (element) {
      for (const m of meshesByNode.get(element.index) ?? []) {
        const mats = Array.isArray(m.material) ? m.material : [m.material];
        mats.forEach((mat) => mat.emissive?.copy(HIGHLIGHT));
      }
    }
  }

  /** Loads the latest completed takeoff so selected elements can show their quantities. */
  async function loadTakeoff() {
    try {
      const items = await listTakeoffs(settings());
      const done = items.filter((t) => t.status === "completed");
      if (done.length === 0) {
        setTakeoff(null);
        return;
      }
      setTakeoff(await getTakeoff(settings(), done[done.length - 1].id));
    } catch (e) {
      setError(describe(e));
    }
  }

  function saveBase(/** @type {string} */ value) {
    saveBimBase(value);
    setBase(value.trim().replace(/\/+$/, ""));
  }

  onMount(() => {
    if (container) initScene();
    load();
    loadTakeoff();
  });

  createEffect(on(epoch, () => loadTakeoff(), { defer: true }));

  onCleanup(() => {
    cancelAnimationFrame(frame);
    window.removeEventListener("resize", resize);
    renderer?.domElement.removeEventListener("click", onPick);
    controls?.dispose();
    clearModel();
    renderer?.dispose();
  });

  function quantityRows(/** @type {any} */ el) {
    const t = takeoff();
    if (!t) return note("No completed takeoff yet. Run one from the Takeoffs page.");
    const rows = quantitiesForElement(t.quantities ?? [], el.element);
    if (rows.length === 0) return note("This element has no quantities in the latest takeoff.");
    return h(
      "table",
      null,
      h(
        "tbody",
        null,
        rows.map((/** @type {any} */ q) =>
          h("tr", null, h("td", null, q.classification), h("td", { class: "num" }, `${formatQuantity(q.quantity)} ${q.unit}`)),
        ),
      ),
    );
  }

  function sidePanel() {
    return () => {
      const el = selected();
      if (!el) return note("Click an element in the model to see its quantities.");
      return h(
        "aside",
        { class: "side", "aria-label": "Selected element" },
        h("h3", null, el.name),
        h("p", { class: "muted" }, `${el.category} · ${el.element}`),
        h("h4", null, "Quantities"),
        quantityRows(el),
        takeoff() ? h("p", { class: "muted" }, `From takeoff ${statusLabel(takeoff().status)}, ${formatTime(takeoff().created_at)}`) : null,
      );
    };
  }

  return h(
    "section",
    { class: "panel" },
    h("h2", null, "3D model"),
    h(
      "form",
      {
        class: "row",
        onSubmit: (/** @type {Event} */ e) => {
          e.preventDefault();
          load();
        },
      },
      h(
        "label",
        null,
        "tpt-app-bim base URL ",
        h("input", {
          type: "url",
          placeholder: "empty = same origin",
          value: base(),
          onChange: (/** @type {any} */ e) => saveBase(e.currentTarget.value),
        }),
      ),
      h("button", { type: "submit", disabled: () => busy() }, "Reload model"),
    ),
    () => (status() ? note(status()) : null),
    errorLine(error),
    h(
      "div",
      { class: "viewer-layout" },
      h("div", {
        class: "viewer",
        "aria-label": "3D model viewer",
        ref: (/** @type {HTMLElement} */ el) => (container = el),
        style: "width:100%;height:480px;position:relative;",
      }),
      sidePanel(),
    ),
  );
}
