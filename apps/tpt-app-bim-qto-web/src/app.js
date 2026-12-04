// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * App shell: the header, the hash router, and the route guard. Holds no domain logic.
 */
import { createEffect, createSignal, onCleanup, Show } from "solid-js";
import h from "solid-js/h";
import { Login } from "./screens/login.js";
import { Projects } from "./screens/projects.js";
import { ProjectHome } from "./screens/project.js";
import { RuleSetList } from "./screens/rule-sets.js";
import { RuleBuilder } from "./screens/rule-builder.js";
import { TakeoffsScreen } from "./screens/takeoffs.js";
import ModelViewerView from "./views/Viewer.js";
import { guard, matchRoute, pathFor, pathFromHash } from "./router.js";

/**
 * @param {{
 *   api: ReturnType<typeof import("./api.js").createApi>,
 *   auth: ReturnType<typeof import("./auth.js").createAuth>,
 *   validator: () => ReturnType<typeof import("./validator.js").createValidator> | null,
 *   win?: Window,
 * }} props
 */
export function App(props) {
  const win = props.win ?? window;
  const [path, setPath] = createSignal(pathFromHash(win.location.hash));

  /** @param {string} to */
  const navigate = (to) => {
    win.location.hash = `#${to}`;
  };

  const onHashChange = () => setPath(pathFromHash(win.location.hash));
  win.addEventListener("hashchange", onHashChange);
  onCleanup(() => win.removeEventListener("hashchange", onHashChange));

  const route = () => matchRoute(path());

  // Route guard: a redirect replaces the current location, so Back does not return to a blocked page.
  createEffect(() => {
    const to = guard(route(), props.auth.signedIn());
    if (to !== null && to !== path()) {
      win.location.replace(`${win.location.pathname}${win.location.search}#${to}`);
      setPath(to);
    }
  });

  function signOut() {
    props.auth.signOut();
    navigate(pathFor("login"));
  }

  /** @param {ReturnType<typeof route>} r */
  function screen(r) {
    const common = { api: props.api, navigate };
    switch (r.name) {
      case "login":
        return h(Login, { api: props.api, auth: props.auth, navigate });
      case "projects":
        return h(Projects, common);
      case "project":
        return h(ProjectHome, { api: props.api, pid: r.params.pid });
      case "ruleSets":
        return h(RuleSetList, { api: props.api, pid: r.params.pid });
      case "ruleNew":
        return h(RuleBuilder, { ...common, pid: r.params.pid, validator: props.validator });
      case "ruleEdit":
        return h(RuleBuilder, {
          ...common,
          pid: r.params.pid,
          rid: r.params.rid,
          validator: props.validator,
        });
      case "takeoffs":
        return h(TakeoffsScreen, { pid: r.params.pid });
      case "model":
        return h(ModelViewerView, { pid: r.params.pid, mid: r.params.mid });
      default:
        return h(
          "section",
          { class: "panel" },
          h("h2", null, "Page not found"),
          h("a", { href: `#${pathFor("projects")}` }, "Back to projects"),
        );
    }
  }

  return h(
    "div",
    { class: "app" },
    h(
      "header",
      { class: "app-header" },
      h("span", { class: "brand" }, "tpt-app-bim-qto"),
      h(
        Show,
        { when: () => props.auth.signedIn() },
        () =>
          h(
            "nav",
            { "aria-label": "Main" },
            h("a", { href: `#${pathFor("projects")}` }, "Projects"),
            // Local mode has no session to end, so the button is not shown (ADR 0019).
            () => !props.auth.isLocal() && h("button", { type: "button", class: "link", onclick: signOut }, "Sign out"),
          ),
      ),
    ),
    h("main", null, () => screen(route())),
  );
}
