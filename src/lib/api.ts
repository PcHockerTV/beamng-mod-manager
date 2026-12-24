import { invoke } from "@tauri-apps/api/core";
import { t } from "$lib/i18n.svelte";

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
  const r = await open({ directory: true, title: t("pickFolderTitle") });
  return typeof r === "string" ? r : null;
}

// ---- Schritt 3: Online-Quellen ----
export type Origin = "beamng" | "other";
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
  if (!inTauri) return { "drift_park.zip": { origin: "beamng", pageUrl: null, resourceId: 1, versionId: 1, installedAt: 0 }, "etk_k_turbo_kit.zip": { origin: "other", pageUrl: "https://example.com/", resourceId: null, versionId: null, installedAt: 0 } };
  return invoke("get_meta", { modsFolder });
}
/** Browserfenster öffnen: ohne Adresse beamng.com, sonst die angegebene Seite. */
export async function openStore(modsFolders: string[], url?: string): Promise<void> {
  if (!inTauri) return void window.open(url ? (/^https?:\/\//i.test(url) ? url : "https://" + url) : "https://www.beamng.com/resources/");
  return invoke("open_store", { modsFolders, url: url ?? null });
}
export interface Bookmark { title: string; url: string }
let demoBookmarks: Bookmark[] = [{ title: "BeamNG Forum", url: "https://www.beamng.com/forums/" }];
export async function getBookmarks(): Promise<Bookmark[]> {
  return inTauri ? invoke("get_bookmarks") : [...demoBookmarks];
}
export async function addBookmark(url: string, title?: string): Promise<Bookmark[]> {
  if (!inTauri) return (demoBookmarks = [...demoBookmarks.filter((b) => b.url !== url), { title: title || url, url }]);
  return invoke("add_bookmark", { url, title: title ?? null });
}
export async function removeBookmark(url: string): Promise<Bookmark[]> {
  if (!inTauri) return (demoBookmarks = demoBookmarks.filter((b) => b.url !== url));
  return invoke("remove_bookmark", { url });
}
export async function onBookmarksChanged(cb: () => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen("bookmarks-changed", () => cb());
}
export interface DownloadEntry { id: number; name: string; status: "running" | "ok" | "error" | "blocked"; message: string; startedAt: number; resourceId?: number | null }
export async function getDownloads(): Promise<DownloadEntry[]> {
  if (!inTauri) return [
    { id: 1, name: "drift_park.zip", status: "ok", message: "drift_park.zip", startedAt: 0 },
    { id: 2, name: "big_map.rar", status: "error", message: "„big_map.rar“ ist keine Zip-Datei. BeamNG lädt nur .zip-Mods.", startedAt: 0 },
    { id: 3, name: "new_car.zip", status: "running", message: "", startedAt: 0 },
  ];
  return invoke("get_downloads");
}
export async function clearDownloads(): Promise<void> {
  if (inTauri) await invoke("clear_downloads");
}
export async function onDownloadsChanged(cb: () => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen("downloads-changed", () => cb());
}
export async function setLanguage(lang: string): Promise<void> {
  if (inTauri) await invoke("set_language", { lang });
}
export async function setStoreTargets(modsFolders: string[]): Promise<void> {
  if (inTauri) await invoke("set_store_targets", { modsFolders });
}
export async function copyMod(fromFolder: string, mod: ModInfo, toFolder: string): Promise<string> {
  if (!inTauri) return mod.fileName;
  return invoke("copy_mod", { fromFolder, path: mod.path, toFolder });
}
export interface Progress { done: number; total: number; label: string }
export async function exportBackup(modsFolder: string): Promise<number | null> {
  const { save } = await import("@tauri-apps/plugin-dialog");
  const d = new Date().toISOString().slice(0, 10);
  const dest = await save({ title: t("saveBackup"), defaultPath: `beamng-mods-backup-${d}.zip`, filters: [{ name: "Backup", extensions: ["zip"] }] });
  if (!dest) return null;
  return invoke("export_backup", { modsFolder, dest });
}
export async function importBackup(modsFolder: string): Promise<number | null> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const src = await open({ title: t("chooseBackup"), filters: [{ name: "Backup", extensions: ["zip"] }] });
  if (typeof src !== "string") return null;
  return invoke("import_backup", { modsFolder, src });
}
export async function onProgress(cb: (p: Progress) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen<Progress>("backup-progress", (e) => cb(e.payload));
}
export async function checkUpdates(modsFolder: string): Promise<UpdateInfo[]> {
  if (!inTauri) return [{ fileName: "drift_park.zip", resourceId: 1, installed: 1, latest: 2 }];
  return invoke("check_updates", { modsFolder });
}
export async function updateMod(modsFolder: string, fileName: string): Promise<string[]> {
  if (!inTauri) return [fileName];
  return invoke("update_mod", { modsFolder, fileName });
}
export interface InstallResult { files: string[]; blocked: string[]; path: string }
export async function installFromFile(modsFolders: string[], path?: string, force = false): Promise<InstallResult | null> {
  if (!path) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const p = await open({ title: t("chooseZip"), filters: [{ name: "Zip", extensions: ["zip"] }] });
    if (typeof p !== "string") return null;
    path = p;
  }
  const r: Omit<InstallResult, "path"> = await invoke("install_from_file", { modsFolders, path, force });
  return { ...r, path };
}
export async function onStoreEvents(installed: (e: StoreEvent) => void, progress: (msg: string) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  const a = await listen<StoreEvent>("store-installed", (e) => installed(e.payload));
  const b = await listen<string>("store-progress", (e) => progress(e.payload));
  return () => (a(), b());
}

// ---- Ordner, Anzeigenamen, Vorschaubilder ----
export async function openFolder(path: string): Promise<void> {
  if (inTauri) await invoke("open_folder", { path });
}
export async function revealMod(path: string): Promise<void> {
  if (inTauri) await invoke("reveal_mod", { path });
}
export async function getAliases(modsFolder: string): Promise<Record<string, string>> {
  if (!inTauri) return { ...demoAliases };
  return invoke("get_aliases", { modsFolder });
}
const demoAliases: Record<string, string> = { "etk_k_turbo_kit.zip": "ETK K Turbo (Kumpel-Version)" };
export async function setAlias(modsFolder: string, fileName: string, alias: string | null): Promise<void> {
  if (!inTauri) {
    if (alias) demoAliases[fileName] = alias;
    else delete demoAliases[fileName];
    return;
  }
  return invoke("set_alias", { modsFolder, fileName, alias });
}
/** Dateiname -> anzeigbare Bild-URL */
export async function getThumbs(modsFolder: string): Promise<Record<string, string>> {
  if (!inTauri) {
    const svg = (a: string, b: string) =>
      "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 100"><defs><linearGradient id="g" x2="1" y2="1"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="160" height="100" fill="url(#g)"/><path d="M20 70h120l-12-18H52z" fill="#0008"/><circle cx="50" cy="72" r="9" fill="#111"/><circle cx="112" cy="72" r="9" fill="#111"/></svg>`);
    return { "highway_pack.zip": svg("#2c5364", "#a8c0ff"), "etk_k_series_tuning.zip": svg("#8e2de2", "#ff6a00"), "etk_k_turbo_kit.zip": svg("#11998e", "#38ef7d") };
  }
  const { convertFileSrc } = await import("@tauri-apps/api/core");
  const raw: Record<string, string> = await invoke("get_thumbs", { modsFolder });
  return Object.fromEntries(Object.entries(raw).map(([k, v]) => [k, convertFileSrc(v)]));
}
// ---- Infos zu installierten Mods (aus den Mod-Dateien, ohne Netz) ----
export interface ModDetails {
  /** Namen wie im Mod-Index (vehicles, maps …), null = nicht erkennbar */
  category: string | null;
  categoryGuessed: boolean;
  /** Kennzeichnung des Autors: Alpha, Beta, Experimental, Outdated … */
  status: string | null;
  fromRepo: boolean;
  title: string | null;
  author: string | null;
  version: string | null;
  tagLine: string | null;
  resourceId: number | null;
  firstRelease: number | null;
  lastUpdate: number | null;
  rating: number | null;
  ratingCount: number;
  vehicles: { name: string; kind: string | null; years: string | null }[];
  maps: string[];
  configs: number;
}
function demoDetails(): Record<string, ModDetails> {
  const none: ModDetails = {
    category: null, categoryGuessed: false, status: null, fromRepo: false, title: null, author: null, version: null, tagLine: null, resourceId: null,
    firstRelease: null, lastUpdate: null, rating: null, ratingCount: 0, vehicles: [], maps: [], configs: 0,
  };
  const at = (d: string) => Date.parse(d) / 1000;
  return {
    "/mods/repo/drift_park.zip": { ...none, category: "maps", status: "Beta", fromRepo: true, title: "Coastal Drift Park", author: "demo_author", version: "0.9.2", tagLine: "Drift track right at the harbour", resourceId: 1, firstRelease: at("2026-03-01"), lastUpdate: at("2026-11-20"), rating: 4.6, ratingCount: 31, maps: ["Coastal Drift Park"] },
    "/mods/repo/highway_pack.zip": { ...none, category: "maps", fromRepo: true, title: "Highway Pack", author: "demo_roads", version: "2.1", tagLine: "Three long highways", resourceId: 2, firstRelease: at("2025-06-12"), lastUpdate: at("2026-08-02"), rating: 4.9, ratingCount: 112, maps: ["Highway North", "Highway South", "Desert Loop"] },
    "/mods/etk_k_series_tuning.zip": { ...none, category: "mods_of_mods", status: "Alpha", fromRepo: true, title: "ETK K-Series Tuning", author: "demo_tuner", version: "0.3", tagLine: "Engine and suspension parts", resourceId: 3, firstRelease: at("2026-10-05"), lastUpdate: at("2026-12-01"), configs: 6 },
    "/mods/etk_k_turbo_kit.zip": { ...none, category: "mods_of_mods", categoryGuessed: true, configs: 2 },
    "/mods/unpacked/my_wip_car": { ...none, category: "vehicles", categoryGuessed: true, author: "Demo", vehicles: [{ name: "Demo WIP Car", kind: "Car", years: "1988–1994" }], configs: 4 },
  };
}
/** Mod-Pfad -> Infos */
export async function getDetails(modsFolder: string): Promise<Record<string, ModDetails>> {
  return inTauri ? invoke("get_details", { modsFolder }) : demoDetails();
}
export function beamngIcon(resourceId: number): string {
  return `https://www.beamng.com/data/resource_icons/${Math.floor(resourceId / 1000)}/${resourceId}.jpg`;
}

// ---- Mod-Übersicht in der App (inoffizielle BeamNG Mod Index API) ----
export type IndexSort = "newest" | "downloads" | "title";
export interface IndexMod { id: number; title: string; author: string; category: string; imageUrl: string | null; downloads: number }
export interface IndexPage { page: number; pageSize: number; total: number; mods: IndexMod[] }
export interface IndexDetail {
  id: number;
  repoId: string | null;
  version: string | null;
  firstRelease: string | null;
  lastUpdate: string | null;
  rating: number | null;
  ratingCount: number;
  screenshots: string[];
  tags: string[];
}
const demoIndex: IndexMod[] = (
  [
    ["Coastal Drift Park", "maps"], ["Rally Kit for the Covet", "mods_of_mods"], ["Old Town Delivery", "scenarios"], ["Workshop Van", "vehicles"],
    ["Racing Stripes Pack", "skins"], ["Lap Timer", "ui_apps"], ["Mountain Pass", "maps"], ["Six-Wheel Hauler", "vehicles"], ["Straight-Six Sounds", "sounds"],
  ] as const
).map(([title, category], i) => ({ id: i + 1, title, category, author: "demo_author", imageUrl: null, downloads: 48_000 - i * 5_100 }));
/** Eine Seite aus dem Mod-Index; `category: null` = alle außer Automation-Exporten. */
export async function indexList(query: string, category: string | null, sort: IndexSort, page: number): Promise<IndexPage> {
  if (!inTauri) {
    const mods = demoIndex
      .filter((m) => m.title.toLowerCase().includes(query.toLowerCase()) && (!category || m.category === category))
      .sort((a, b) => (sort === "title" ? a.title.localeCompare(b.title) : sort === "downloads" ? b.downloads - a.downloads : b.id - a.id));
    return { page, pageSize: 50, total: mods.length, mods };
  }
  return invoke("index_list", { query, category, sort, page });
}
export async function indexDetail(id: number): Promise<IndexDetail> {
  if (!inTauri) return { id, repoId: null, version: "1.2", firstRelease: "2026-03-01T10:00:00+00:00", lastUpdate: "2026-11-20T10:00:00+00:00", rating: 4.6, ratingCount: 31, screenshots: [], tags: ["demo"] };
  return invoke("index_detail", { id });
}
/** Der Schlüssel selbst kommt nie zurück, `own` sind nur die letzten vier Zeichen. */
export interface IndexKeyStatus { own: string | null; ownRejected: boolean; shared: boolean }
let demoKey: IndexKeyStatus = { own: null, ownRejected: false, shared: false };
export async function indexKeyStatus(): Promise<IndexKeyStatus> {
  return inTauri ? invoke("index_key_status") : demoKey;
}
export async function setIndexKey(key: string | null): Promise<IndexKeyStatus> {
  if (!inTauri) return (demoKey = { ...demoKey, own: key ? key.slice(-4) : null });
  return invoke("set_index_key", { key });
}
/** Seite im normalen Browser öffnen; die Adressen stehen im Backend. */
export async function openIndexLink(link: "keys" | "author" | "project"): Promise<void> {
  if (inTauri) await invoke("open_index_link", { link });
}
export async function installResource(id: number, title: string, modsFolders: string[]): Promise<void> {
  if (inTauri) await invoke("install_resource", { id, title, modsFolders });
}

// ---- Profile ----
export interface Profile { id: string; name: string; mods: string[]; states: Record<string, boolean> }
export interface InstallProfiles { active: string; profiles: Profile[] }
let demoProfiles: InstallProfiles = {
  active: "main",
  profiles: [
    { id: "main", name: "", mods: ["etk_k_series_tuning.zip", "etk_k_turbo_kit.zip", "unpacked/my_wip_car"], states: {} },
    { id: "test-1", name: "Test", mods: ["etk_k_turbo_kit.zip", "new_test_car.zip"], states: {} },
  ],
};
const demoP = () => structuredClone(demoProfiles);
export async function getProfiles(modsFolder: string): Promise<InstallProfiles> {
  return inTauri ? invoke("get_profiles", { modsFolder }) : demoP();
}
export async function switchProfile(modsFolder: string, id: string): Promise<InstallProfiles> {
  if (!inTauri) return ((demoProfiles.active = id), demoP());
  return invoke("switch_profile", { modsFolder, id });
}
export async function createProfile(modsFolder: string, name: string, copyCurrent: boolean, switchTo: boolean): Promise<InstallProfiles> {
  if (!inTauri) {
    const id = "p-" + Date.now();
    const cur = demoProfiles.profiles.find((p) => p.id === demoProfiles.active)!;
    demoProfiles.profiles.push({ id, name, mods: copyCurrent ? [...cur.mods] : [], states: {} });
    if (switchTo) demoProfiles.active = id;
    return demoP();
  }
  return invoke("create_profile", { modsFolder, name, copyCurrent, switchTo });
}
export async function renameProfile(modsFolder: string, id: string, name: string): Promise<InstallProfiles> {
  if (!inTauri) return (demoProfiles.profiles.find((p) => p.id === id)!.name = name), demoP();
  return invoke("rename_profile", { modsFolder, id, name });
}
export async function deleteProfile(modsFolder: string, id: string): Promise<number> {
  if (!inTauri) return (demoProfiles.profiles = demoProfiles.profiles.filter((p) => p.id !== id)), 0;
  return invoke("delete_profile", { modsFolder, id });
}
export async function assignProfile(modsFolder: string, path: string, id: string, member: boolean): Promise<InstallProfiles> {
  if (!inTauri) {
    const rel = relPath(modsFolder, path)!;
    const p = demoProfiles.profiles.find((x) => x.id === id)!;
    p.mods = member ? [...new Set([...p.mods, rel])] : p.mods.filter((r) => r !== rel);
    return demoP();
  }
  return invoke("assign_profile", { modsFolder, path, id, member });
}
/** Pfad relativ zum Mod-Ordner wie in den Profilen (`x.zip`, `unpacked/ordner`); `null` für Repo-Abos. */
export function relPath(modsFolder: string, path: string): string | null {
  const norm = (s: string) => s.replace(/\\/g, "/");
  const base = norm(modsFolder).replace(/\/$/, "");
  let p = norm(path);
  if (p.startsWith(base + "/")) p = p.slice(base.length + 1);
  else p = p.replace(/^\/mods\//, "");
  return p.startsWith("repo/") ? null : p;
}

// ---- Probleme und Ignorieren ----
export interface Problem { key: string; modName: string; fileName: string; kind: string; items: string[] }
let demoIgnored: string[] = [];
export async function findProblems(modsFolder: string): Promise<Problem[]> {
  if (!inTauri) return [
    { key: "vehicle_missing_info:my_wip_car:my_wip_car", modName: "my_wip_car", fileName: "my_wip_car", kind: "vehicle_missing_info", items: ["my_wip_car"] },
    { key: "extra_folder:old_pack.zip:old_pack", modName: "old_pack", fileName: "old_pack.zip", kind: "extra_folder", items: ["old_pack"] },
    { key: "lua_suspicious:etk_k_turbo_kit.zip:x", modName: "etk_k_turbo_kit", fileName: "etk_k_turbo_kit.zip", kind: "lua_suspicious", items: ["lua/ge/extensions/turbo.lua:12 (URL)"] },
  ];
  return invoke("find_problems", { modsFolder });
}
export async function getIgnored(modsFolder: string): Promise<string[]> {
  return inTauri ? invoke("get_ignored", { modsFolder }) : [...demoIgnored];
}
export async function setIgnored(modsFolder: string, key: string, ignored: boolean): Promise<string[]> {
  if (!inTauri) return (demoIgnored = ignored ? [...demoIgnored.filter((k) => k !== key), key] : demoIgnored.filter((k) => k !== key));
  return invoke("set_ignored", { modsFolder, key, ignored });
}

// ---- Log ----
export function logMessage(level: "info" | "warn" | "error", message: string): void {
  if (inTauri) invoke("log_message", { level, message }).catch(() => {});
  else if (level !== "info") console.warn(message);
}
export async function openLogFolder(): Promise<void> {
  if (inTauri) await invoke("open_log_folder");
}

// ---- Sicherheit ----
/** `source`: nur Nachfrage zur Herkunft (Server der Datei), sonst Warnung wegen enthaltener Programme. */
export interface Quarantined { id: number; name: string; source: string | null; executables: string[]; sha256: string }
let demoQuarantine: Quarantined[] = [{ id: 4, name: "free_paid_car_pack.zip", source: null, executables: ["setup.exe", "tools/patch.bat"], sha256: "0".repeat(64) }, { id: 5, name: "drift_coupe.zip", source: "mods.example.com", executables: [], sha256: "" }];
export async function getQuarantine(): Promise<Quarantined[]> {
  return inTauri ? invoke("get_quarantine") : [...demoQuarantine];
}
export async function resolveQuarantine(id: number, install: boolean, remember = false): Promise<void> {
  if (!inTauri) {
    if (install && remember) demoAsk = false;
    return void (demoQuarantine = demoQuarantine.filter((q) => q.id !== id));
  }
  return invoke("resolve_quarantine", { id, install, remember });
}
let demoAsk = true;
/** Vor dem Installieren nachfragen, wenn ein Download nicht von beamng.com kommt? */
export async function getAskOtherSites(): Promise<boolean> {
  return inTauri ? invoke("get_ask_other_sites") : demoAsk;
}
export async function setAskOtherSites(ask: boolean): Promise<void> {
  if (!inTauri) return void (demoAsk = ask);
  return invoke("set_ask_other_sites", { ask });
}
export async function onQuarantineChanged(cb: () => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen("quarantine-changed", () => cb());
}
export async function virusTotal(path: string): Promise<void> {
  if (inTauri) await invoke("virustotal", { path });
}
export async function virusTotalHash(hash: string): Promise<void> {
  if (inTauri) await invoke("virustotal_hash", { hash });
  else window.open(`https://www.virustotal.com/gui/file/${hash}`);
}

// ---- Aufräumen ----
export type CleanupCategory = "cache" | "shaderCache" | "oldVersion" | "backup" | "logs" | "mods" | "profilePool";
export interface CleanupItem {
  id: string;
  userFolder: string;
  category: CleanupCategory;
  label: string;
  paths: string[];
  sizeBytes: number;
  files: number;
  preselect: boolean;
}
export interface CleanupResult {
  deleted: number;
  freedBytes: number;
  errors: string[];
  poolsRemoved: string[];
}
function demoCleanup(userFolders: string[]): CleanupItem[] {
  const out: CleanupItem[] = [];
  for (const uf of userFolders) {
    const base = uf.replace(/\/current$/, "");
    const it = (category: CleanupCategory, label: string, path: string, sizeBytes: number, files: number, preselect: boolean) =>
      out.push({ id: path, userFolder: uf, category, label, paths: [path], sizeBytes, files, preselect });
    it("cache", "temp", `${uf}/temp`, 3_400_000_000, 18_200, true);
    it("logs", "3 ×", `${uf}#logs`, 4_200_000, 3, true);
    it("mods", "mods", `${uf}/mods`, 1_620_000_000, 5, false);
    it("oldVersion", "0.33", `${base}/0.33`, 2_100_000_000, 9_100, true);
    it("oldVersion", "0.32", `${base}/0.32`, 1_800_000_000, 8_400, true);
    it("backup", "backup_2025-02-03_0.34", `${base}/backup_2025-02-03_0.34`, 230_000_000, 41, false);
    if (uf.includes("compatdata")) it("shaderCache", "284160", uf.replace(/compatdata\/.*/, "shadercache/284160"), 900_000_000, 12, false);
  }
  return out;
}
export async function scanCleanup(userFolders: string[], allUserFolders: string[]): Promise<CleanupItem[]> {
  if (!inTauri) return demoCleanup(userFolders);
  return invoke("scan_cleanup", { userFolders, allUserFolders });
}
export async function runCleanup(ids: string[], userFolders: string[], allUserFolders: string[], toTrash: boolean): Promise<CleanupResult> {
  if (!inTauri) {
    const items = demoCleanup(userFolders).filter((i) => ids.includes(i.id));
    return { deleted: items.length, freedBytes: items.reduce((a, i) => a + i.sizeBytes, 0), errors: [], poolsRemoved: [] };
  }
  return invoke("run_cleanup", { ids, userFolders, allUserFolders, toTrash });
}
