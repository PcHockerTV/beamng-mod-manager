import { invoke } from "@tauri-apps/api/core";

export type InstallKind = "native" | "proton" | "windows";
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
  fileName: string;
  source: ModSource;
  sizeBytes: number;
  active: boolean | null;
  repoId: string | null;
}

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

// Beispieldaten, damit die Oberfläche auch im normalen Browser (npm run dev) etwas zeigt.
const demoInstalls: GameInstall[] = [
  { kind: "native", gameDir: "~/.local/share/Steam/steamapps/common/BeamNG.drive", userFolder: "~/.local/share/BeamNG/BeamNG.drive/current", modsFolder: "~/.local/share/BeamNG/BeamNG.drive/current/mods", modsFolderExists: true },
  { kind: "proton", gameDir: "/mnt/games/SteamLibrary/steamapps/common/BeamNG.drive", userFolder: ".../compatdata/284160/pfx/.../BeamNG.drive/current", modsFolder: ".../current/mods", modsFolderExists: false },
];
const demoMods: ModInfo[] = [
  { name: "drift_park", fileName: "drift_park.zip", source: "repo", sizeBytes: 312_000_000, active: true, repoId: "M7XK2" },
  { name: "etk_k_series_tuning", fileName: "etk_k_series_tuning.zip", source: "manual", sizeBytes: 48_500_000, active: false, repoId: null },
  { name: "highway_pack", fileName: "highway_pack.zip", source: "repo", sizeBytes: 1_240_000_000, active: true, repoId: "Q3P9L" },
  { name: "my_wip_car", fileName: "my_wip_car", source: "unpacked", sizeBytes: 9_800_000, active: null, repoId: null },
];

export async function detectInstalls(): Promise<GameInstall[]> {
  return inTauri ? invoke("detect_installs") : demoInstalls;
}
export async function listMods(modsFolder: string): Promise<ModInfo[]> {
  return inTauri ? invoke("list_mods", { modsFolder }) : demoMods;
}
