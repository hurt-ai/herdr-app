import { expect, test } from "bun:test";
import { readFile } from "node:fs/promises";

// What a click in the Settings window writes to settings.json, without a window or a core.
const source = await readFile(new URL("../defaults/frame/settings/main.js", import.meta.url), "utf8");
// settings.json as the mod sees it through readTextFile / writeTextFile.
const disk: { raw: string | null; writes: number; fail?: string; readFail?: string; toasts: any[] } = { raw: null, writes: 0, toasts: [] };
const store: Record<string, unknown> = {};
const values: Record<string, any> = {
  View: class {},
  appHome: () => "/home",
  notify: (n: any) => { disk.toasts.push(n); },
  readTextFile: async () => {
    if (disk.readFail) throw new Error(disk.readFail);
    return disk.raw;
  },
  setShared: (key: string, value: unknown) => { store[key] = value; },
  shared: (key: string) => store[key],
  writeTextFile: async (_path: string, text: string, expected: string | null) => {
    disk.writes++;
    if (disk.fail) throw new Error(disk.fail);
    if (expected !== disk.raw) throw new Error("changed since read");
    disk.raw = text;
  },
};
const names = [...source.matchAll(/^import \{([^}]*)\}/gm)].flatMap(m => m[1].split(",").map(n => n.trim()));
const args = names.map(name => values[name] ?? (() => undefined));
const Settings = new Function(...names, source.replace(/^import .*;\n/gm, "").replace("export default class Settings", "return class Settings"))(...args);

/** Runs `edit` through the Settings window's change() on `raw`; the toasts it posts. */
async function change(raw: string | null, edit: (q: Record<string, any>) => void, fail?: string, readFail?: string) {
  Object.assign(disk, { raw, writes: 0, fail, readFail, toasts: [] });
  const view = new Settings();
  let done: () => void;
  const finished = new Promise<void>((resolve) => (done = resolve));
  view.change(edit, { spawn: (f: (cx: any) => Promise<void>) => f({ notify: () => done() }) });
  await finished;
  return { view, toasts: disk.toasts };
}

test("a change writes settings.json, keeping what else it holds", async () => {
  const { view, toasts } = await change('{"font_size": 15}', (q) => (q.dock_bounce = true));
  expect(JSON.parse(disk.raw!)).toEqual({ font_size: 15, dock_bounce: true });
  expect(view.person).toEqual({ font_size: 15, dock_bounce: true });
  expect(toasts).toEqual([]);
});

test("a broken settings.json is never written over, and says so", async () => {
  const broken = '{"font_size": 15, "theme": "x",}';
  const { toasts } = await change(broken, (q) => (q.dock_bounce = true));
  expect(disk.raw).toBe(broken);
  expect(disk.writes).toBe(0);
  expect(toasts).toEqual([{ title: "settings.json has errors: fix it first", level: "error" }]);
});

test("settings.json that isn't an object counts as broken", async () => {
  for (const raw of ["null", "[]", "3"]) {
    const { toasts } = await change(raw, (q) => (q.dock_bounce = true));
    expect(disk.raw).toBe(raw);
    expect(disk.writes).toBe(0);
    expect(toasts).toEqual([{ title: "settings.json has errors: fix it first", level: "error" }]);
  }
});

test("a write that keeps failing is reported, not dropped", async () => {
  const { toasts } = await change("{}", (q) => (q.dock_bounce = true), "read-only file system");
  expect(disk.writes).toBe(3);
  expect(disk.raw).toBe("{}");
  expect(toasts).toEqual([{ title: "Not saved to settings.json", body: "read-only file system", level: "error" }]);
});

test("a settings.json that can't be read, or an edit that throws, says why", async () => {
  const unread = await change("{}", (q) => (q.dock_bounce = true), undefined, "permission denied");
  expect(disk.writes).toBe(0);
  expect(unread.toasts).toEqual([{ title: "Cannot read settings.json", body: "permission denied", level: "error" }]);
  const thrown = await change("{}", () => { throw new Error("no such section"); });
  expect(disk.writes).toBe(0);
  expect(thrown.toasts).toEqual([{ title: "Cannot read settings.json", body: "no such section", level: "error" }]);
});

test("farm: with the keys unset, an .md of this machine goes external and one of another stays in the window", () => {
  expect(Settings.farmOpening({})).toEqual({ own_md_open: "external", other_md_open: "herdr" });
});

test("farm: a saved value decides where the .md opens and survives writes of other settings", async () => {
  const { view, toasts } = await change('{"font_size": 15}', (q) => Settings.farmSet(q, "own_md_open", "herdr"));
  expect(JSON.parse(disk.raw!)).toEqual({ font_size: 15, own_md_open: "herdr" });
  expect(Settings.farmOpening(view.person)).toEqual({ own_md_open: "herdr", other_md_open: "herdr" });
  expect(toasts).toEqual([]);
});

test("farm: back to a default the key is removed; a value the fork doesn't know is refused", () => {
  expect(Settings.farmSet({ own_md_open: "herdr" }, "own_md_open", "external")).toEqual({});
  expect(() => Settings.farmSet({}, "other_md_open", "gedit")).toThrow();
});

test("farm: with the keys unset, Download is off and has no size limit", () => {
  expect(Settings.farmDownload({})).toEqual({ files_download: false, files_download_limit_mb: null });
});

test("farm: Download switched on and a limit in MB are saved and survive writes of other settings", async () => {
  const { view } = await change('{"font_size": 15}', (q) => Settings.farmLimitSet(Settings.farmDownloadSet(q, true), " 500 "));
  expect(JSON.parse(disk.raw!)).toEqual({ font_size: 15, files_download: true, files_download_limit_mb: 500 });
  expect(Settings.farmDownload(view.person)).toEqual({ files_download: true, files_download_limit_mb: 500 });
});

test("farm: Download off and an empty limit remove their keys; a limit that isn't a whole number of MB is refused", () => {
  expect(Settings.farmDownloadSet({ files_download: true }, false)).toEqual({});
  expect(Settings.farmLimitSet({ files_download_limit_mb: 500 }, "")).toEqual({});
  for (const bad of ["0", "-5", "1.5", "lots"]) expect(() => Settings.farmLimitSet({}, bad)).toThrow();
});


/** Presses Save in the name field of This computer with `typed` in it; what the window stored. */
function saveName(typed: string) {
  for (const key of Object.keys(store)) delete store[key];
  const view = new Settings();
  view.localEdit = { name: typed };
  let notified = 0;
  view.handle = { focus() {} };
  view.saveLocalName({ notify: () => notified++ });
  return { stored: store["machine.alias"], edit: view.localEdit, notified };
}

test("the name of this computer is stored under machine.alias and the field closes", () => {
  expect(saveName("  Studio ")).toEqual({ stored: "Studio", edit: null, notified: 1 });
});

test("a name is one line of at most forty characters", () => {
  expect(saveName("Studio\n  room  two").stored).toBe("Studio room two");
  expect(saveName("x".repeat(60)).stored).toBe("x".repeat(40));
});

test("a blank name clears the alias, so This computer is called what it was", () => {
  expect(saveName("   ").stored).toBe("");
  expect(saveName("").stored).toBe("");
});

test("saving the name of this computer writes nothing else", () => {
  saveName("Studio");
  expect(Object.keys(store)).toEqual(["machine.alias"]);
});

test("farm: with the keys unset, a head's row shows the account mark, hides the reasoning level and draws at full strength", () => {
  expect(Settings.farmHeadRow({})).toEqual({ herd_row_account: true, herd_row_effort: false, herd_row_opacity: 100 });
});

test("farm: the head row's switches and strength are saved and survive writes of other settings", async () => {
  const { view } = await change('{"font_size": 15}', (q) => Settings.farmHeadRowSet(Settings.farmHeadRowSet(Settings.farmHeadRowSet(q, "herd_row_account", false), "herd_row_effort", true), "herd_row_opacity", 60));
  expect(JSON.parse(disk.raw!)).toEqual({ font_size: 15, herd_row_account: false, herd_row_effort: true, herd_row_opacity: 60 });
  expect(Settings.farmHeadRow(view.person)).toEqual({ herd_row_account: false, herd_row_effort: true, herd_row_opacity: 60 });
});

test("farm: back to a default the head row's key is removed; a value outside the key's range is refused", () => {
  expect(Settings.farmHeadRowSet({ herd_row_account: false }, "herd_row_account", true)).toEqual({});
  expect(Settings.farmHeadRowSet({ herd_row_effort: true }, "herd_row_effort", false)).toEqual({});
  expect(Settings.farmHeadRowSet({ herd_row_opacity: 60 }, "herd_row_opacity", 100)).toEqual({});
  for (const bad of [0, 29, 101, 55.5, "60", null]) expect(() => Settings.farmHeadRowSet({}, "herd_row_opacity", bad)).toThrow();
  expect(() => Settings.farmHeadRowSet({}, "herd_row_account", "yes")).toThrow();
  expect(() => Settings.farmHeadRowSet({}, "herd_row_color", "red")).toThrow();
});

test("farm: the strength steps by ten and stops at the ends of its range", () => {
  expect(Settings.farmOpacityStep(100, -1)).toBe(90);
  expect(Settings.farmOpacityStep(40, -1)).toBe(30);
  expect(Settings.farmOpacityStep(30, -1)).toBe(30);
  expect(Settings.farmOpacityStep(90, 1)).toBe(100);
  expect(Settings.farmOpacityStep(100, 1)).toBe(100);
});

test("farm: a saved head row value outside its range or of a wrong type shows as the default, as the mod applies it", () => {
  for (const bad of [5, 29, 101, 400, 55.5, "60", null]) expect(Settings.farmHeadRow({ herd_row_opacity: bad }).herd_row_opacity).toBe(100);
  expect(Settings.farmHeadRow({ herd_row_account: "no", herd_row_effort: 1 })).toEqual({ herd_row_account: true, herd_row_effort: false, herd_row_opacity: 100 });
  expect(Settings.farmHeadRow({ herd_row_opacity: 30 }).herd_row_opacity).toBe(30);
});
