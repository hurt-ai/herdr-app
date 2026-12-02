// What the Windows 98 layout calls a machine; pure, so it runs under plain `bun`.
// A connected machine goes by its connection name; this computer by the name its person gave it (`machine.alias`), else "This computer".
export function machineName(machine, alias) {
  if (machine) return machine;
  return typeof alias === "string" && alias.trim() !== "" ? alias.trim() : "This computer";
}
