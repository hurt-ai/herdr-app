import { test, expect } from "bun:test";
import { readFile } from "node:fs/promises";

// What a click on a space of the sidebar's Spaces list does for the lists beside it: it chooses the space's machine (`herd.machine`, which the
// farm's Herd list follows), and a click on the space already shown, of the machine already chosen, takes the choice back. The list's own file,
// with the host's functions stood in by plain stubs.
const source = (await readFile(new URL("../defaults/mods/sheet-side/spaces.js", import.meta.url), "utf8"))
  .replace(/^import .*;\n/gm, "").replace(/^export /gm, "");

type Space = { id: string; name: string; machine: string | null; active: boolean; status: string; tabs: unknown[] };

function host(options: { chosen?: unknown; alias?: unknown; machines?: { name: string; layout: string }[]; spaces?: Space[] } = {}) {
  const handlers: Record<string, (...args: any[]) => void> = {};
  const labels: string[] = [];
  const element: any = new Proxy({}, { get: (_, method) => (...args: any[]) => {
    const name = String(method);
    if (name.startsWith("on_")) handlers[typeof args[0] === "string" ? `${name}:${args[0]}` : name] = args.at(-1);
    if (name === "when" && args[0]) args[1](element);
    if (name === "child" && typeof args[0] === "string") labels.push(args[0]);
    return element;
  } });
  const shares: [string, unknown][] = [], runs: [string, unknown][] = [];
  const store = new Map<string, unknown>();
  if (options.chosen !== undefined) store.set("herd.machine", options.chosen);
  if (options.alias !== undefined) store.set("machine.alias", options.alias);
  const known = options.machines ?? [];
  const SpaceList = new Function("div", "svg", "v_flex", "h_flex", "spaces", "machines", "panes", "run", "openOverlay", "exec", "hc", "shared", "setShared",
    "watchFolder", "window", "checking", "layoutOptions", "localStorage", `${source}; return SpaceList;`)(
    () => element, () => element, () => element, () => element, () => options.spaces ?? [], () => known, () => [], (name: string, args: unknown) => runs.push([name, args]),
    () => {}, async () => ({ code: 0, stdout: "{}", stderr: "" }), async () => ({ code: 0, stdout: "{}", stderr: "" }),
    (key: string) => store.get(key) ?? null, (key: string, value: unknown) => { shares.push([key, value]); store.set(key, value); },
    async () => [], () => ({ visible: true }), () => true, () => ({}), { getItem: () => null, setItem() {} },
  );
  const list = new SpaceList({ timer: { every() {} }, notify() {}, spawn() {} }, false);
  const theme = new Proxy({}, { get: () => "#000000" });
  const cx = { notify() {}, stop_propagation() {} };
  return { list, theme, cx, handlers, labels, shares, runs };
}

function click(options: { chosen?: unknown; active: boolean; machine: string | null; narrow?: boolean }) {
  const { list, theme, cx, handlers, shares, runs } = host({ chosen: options.chosen });
  const w: Space = { id: "s1", name: "api", machine: options.machine, active: options.active, status: "idle", tabs: [] };
  if (options.narrow) {
    list.compact({ w }, theme, "#000000");
    handlers["on_click"]();
  } else {
    list.row({ w, i: 0, g: null, tree: false }, theme, "#000000", -1, [w]);
    handlers["on_mouse_down:left"]();
    handlers["on_mouse_up:left"]({}, cx);
  }
  return { shares, runs };
}

// The heads of the machines over the rows: they show once a machine other than this computer is known.
function heads(alias?: unknown) {
  const local: Space = { id: "s1", name: "api", machine: null, active: true, status: "idle", tabs: [] };
  const remote: Space = { id: "s2", name: "web", machine: "mini", active: false, status: "idle", tabs: [] };
  const { list, theme, labels } = host({ alias, machines: [{ name: "mini", layout: "ready" }], spaces: [local, remote] });
  list.rows(theme, false, [local, remote]);
  return labels;
}

for (const narrow of [false, true]) {
  const where = narrow ? "in the folded rail" : "in the list";

  test(`a click on a space of another machine ${where} chooses that machine and shows the space`, () => {
    const got = click({ active: false, machine: "mini", narrow });
    expect(got.shares).toEqual([["herd.machine", "mini"]]);
    expect(got.runs).toEqual([["space.select", { id: "s1" }]]);
  });

  test(`a click on a space of this computer ${where} chooses this computer, which is the empty name`, () => {
    expect(click({ active: false, machine: null, narrow }).shares).toEqual([["herd.machine", ""]]);
  });

  test(`a click on the space already shown, of the machine already chosen, ${where} takes the choice back`, () => {
    expect(click({ active: true, machine: "mini", chosen: "mini", narrow }).shares).toEqual([["herd.machine", null]]);
  });

  test(`a click on the space already shown ${where} with no machine chosen chooses it`, () => {
    // PAIRED: only a chosen machine is taken back.
    expect(click({ active: true, machine: "mini", narrow }).shares).toEqual([["herd.machine", "mini"]]);
  });

  test(`a click on another space of the chosen machine ${where} keeps the choice`, () => {
    // PAIRED: the second click that takes the choice back is on the shown space, not on its neighbour.
    expect(click({ active: false, machine: "mini", chosen: "mini", narrow }).shares).toEqual([["herd.machine", "mini"]]);
  });
}

test("the head of this computer wears the name the person gave it", () => {
  const labels = heads("Studio");
  expect(labels).toContain("Studio");
  expect(labels).not.toContain("This computer");
});

test("a blank name leaves the head of this computer as it was", () => {
  // PAIRED: no name, the placeholder stays.
  for (const alias of [undefined, "", "   ", 7]) expect(heads(alias)).toContain("This computer");
});

test("the head of another machine keeps that machine's own name", () => {
  expect(heads("Studio")).toContain("mini");
});
