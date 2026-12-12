import { invoke } from "@tauri-apps/api/core";

export type InstallKind = "native" | "proton" | "windows" | "custom";
export interface GameInstall {
  kind: InstallKind;
  gameDir: string | null;
  userFolder: string;
  modsFolder: string;
  modsFolderExists: boolean;
}
export type ModSource = "repo" | "manual" | "unpacked";
export interface ModInfo {
  name: string;
  path: string;
  fileName: string;
  source: ModSource;
  sizeBytes: number;
  active: boolean | null;
  repoId: string | null;
}
export interface Conflict {
  modA: string;
  modB: string;
  fileCount: number;
  files: string[];
}

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

// ---- Demo-Modus (npm run dev im Browser) ----
const demoInstalls: GameInstall[] = [
  { kind: "native", gameDir: null, userFolder: "/home/demo/.local/share/BeamNG/BeamNG.drive/current", modsFolder: "/home/demo/.local/share/BeamNG/BeamNG.drive/current/mods", modsFolderExists: true },
  { kind: "proton", gameDir: null, userFolder: "/home/demo/.local/share/Steam/steamapps/compatdata/284160/pfx/drive_c/users/steamuser/AppData/Local/BeamNG/BeamNG.drive/current", modsFolder: "/home/demo/.local/share/Steam/steamapps/compatdata/284160/pfx/drive_c/users/steamuser/AppData/Local/BeamNG/BeamNG.drive/current/mods", modsFolderExists: true },
];
let demoMods: ModInfo[] = [
  { name: "drift_park", path: "/mods/repo/drift_park.zip", fileName: "drift_park.zip", source: "repo", sizeBytes: 312_000_000, active: true, repoId: "M7XK2" },
  { name: "etk_k_series_tuning", path: "/mods/etk_k_series_tuning.zip", fileName: "etk_k_series_tuning.zip", source: "manual", sizeBytes: 48_500_000, active: false, repoId: null },
  { name: "etk_k_turbo_kit", path: "/mods/etk_k_turbo_kit.zip", fileName: "etk_k_turbo_kit.zip", source: "manual", sizeBytes: 12_100_000, active: true, repoId: null },
  { name: "highway_pack", path: "/mods/repo/highway_pack.zip", fileName: "highway_pack.zip", source: "repo", sizeBytes: 1_240_000_000, active: true, repoId: "Q3P9L" },
  { name: "my_wip_car", path: "/mods/unpacked/my_wip_car", fileName: "my_wip_car", source: "unpacked", sizeBytes: 9_800_000, active: null, repoId: null },
];
const demoConflicts: Conflict[] = [
  { modA: "etk_k_series_tuning", modB: "etk_k_turbo_kit", fileCount: 3, files: ["vehicles/etkc/etkc_engine.jbeam", "vehicles/etkc/etkc_turbo.jbeam", "vehicles/etkc/etkc_intake.jbeam"] },
];

export async function detectInstalls(): Promise<GameInstall[]> {
  return inTauri ? invoke("detect_installs") : demoInstalls;
}
export async function inspectFolder(path: string): Promise<GameInstall> {
  return invoke("inspect_folder", { path });
}
export async function listMods(modsFolder: string): Promise<ModInfo[]> {
  return inTauri ? invoke("list_mods", { modsFolder }) : structuredClone(demoMods);
}
export async function gameRunning(): Promise<boolean> {
  return inTauri ? invoke("game_running") : false;
}
export async function setModActive(modsFolder: string, mod: ModInfo, active: boolean): Promise<void> {
  if (!inTauri) {
    demoMods = demoMods.map((m) => (m.path === mod.path ? { ...m, active } : m));
    return;
  }
  return invoke("set_mod_active", { modsFolder, name: mod.name, path: mod.path, active });
}
export async function deleteMod(modsFolder: string, mod: ModInfo): Promise<void> {
  if (!inTauri) {
    demoMods = demoMods.filter((m) => m.path !== mod.path);
    return;
  }
  return invoke("delete_mod", { modsFolder, name: mod.name, path: mod.path });
}
export async function findConflicts(modsFolder: string): Promise<Conflict[]> {
  if (!inTauri) return demoConflicts.filter((c) => demoMods.some((m) => m.name === c.modA) && demoMods.some((m) => m.name === c.modB));
  return invoke("find_conflicts", { modsFolder });
}
export async function pickFolder(): Promise<string | null> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const r = await open({ directory: true, title: "BeamNG-User-Ordner oder mods-Ordner wählen" });
  return typeof r === "string" ? r : null;
}

// ---- Schritt 3: Online-Quellen ----
export type Origin = "beamng" | "modland" | "other";
export interface ModMeta {
  origin: Origin;
  pageUrl: string | null;
  resourceId: number | null;
  versionId: number | null;
  installedAt: number;
}
export interface UpdateInfo {
  fileName: string;
  resourceId: number;
  installed: number | null;
  latest: number;
}
export interface StoreEvent {
  ok: boolean;
  message: string;
  modsFolder: string;
  files: string[];
}

export async function getMeta(modsFolder: string): Promise<Record<string, ModMeta>> {
  if (!inTauri) return { "drift_park.zip": { origin: "beamng", pageUrl: null, resourceId: 1, versionId: 1, installedAt: 0 }, "etk_k_turbo_kit.zip": { origin: "modland", pageUrl: "https://www.modland.net/", resourceId: null, versionId: null, installedAt: 0 } };
  return invoke("get_meta", { modsFolder });
}
export async function openStore(site: "beamng" | "modland", modsFolder: string, url?: string): Promise<void> {
  if (!inTauri) return void window.open(url ?? (site === "modland" ? "https://www.modland.net/beamng.drive-mods" : "https://www.beamng.com/resources/"));
  return invoke("open_store", { site, modsFolder, url: url ?? null });
}
export async function checkUpdates(modsFolder: string): Promise<UpdateInfo[]> {
  if (!inTauri) return [{ fileName: "drift_park.zip", resourceId: 1, installed: 1, latest: 2 }];
  return invoke("check_updates", { modsFolder });
}
export async function updateMod(modsFolder: string, fileName: string): Promise<string[]> {
  if (!inTauri) return [fileName];
  return invoke("update_mod", { modsFolder, fileName });
}
export async function installFromFile(modsFolder: string): Promise<string[] | null> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const path = await open({ title: "Mod-Zip auswählen", filters: [{ name: "Zip", extensions: ["zip"] }] });
  if (typeof path !== "string") return null;
  return invoke("install_from_file", { modsFolder, path });
}
export async function onStoreEvents(installed: (e: StoreEvent) => void, progress: (msg: string) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  const a = await listen<StoreEvent>("store-installed", (e) => installed(e.payload));
  const b = await listen<string>("store-progress", (e) => progress(e.payload));
  return () => (a(), b());
}
