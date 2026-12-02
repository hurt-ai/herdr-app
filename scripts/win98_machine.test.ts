import { expect, test } from "bun:test";
import { machineName } from "../defaults/mods/win98/machine.js";

// What the Windows 98 layout calls a machine: a connected one by its name, this computer by the name its person gave it.
test("a connected machine is called by its connection name, whatever this computer is called", () => {
  expect(machineName("mini", "Studio")).toBe("mini");
  expect(machineName("mini", undefined)).toBe("mini");
});

test("this computer is called by the name the person gave it", () => {
  expect(machineName(null, "Studio")).toBe("Studio");
  expect(machineName(undefined, "  Studio  ")).toBe("Studio");
});

test("this computer without a usable name keeps the placeholder", () => {
  for (const none of [undefined, null, "", "   ", 5, {}]) expect(machineName(null, none)).toBe("This computer");
});
