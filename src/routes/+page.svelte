<script lang="ts">
  import { onMount, tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import {
    detectInstalls, listMods, inTauri, gameRunning, setModActive, deleteMod, findConflicts, pickFolder, inspectFolder,
    getMeta, openStore, checkUpdates, updateMod, installFromFile, onStoreEvents,
    setStoreTargets, copyMod, exportBackup, importBackup, onProgress, type Progress,
    openFolder, revealMod, getAliases, setAlias, getThumbs, beamngIcon, getDetails, type ModDetails,
    getBookmarks, addBookmark, removeBookmark, onBookmarksChanged, setLanguage, type Bookmark,
    getDownloads, clearDownloads, onDownloadsChanged, type DownloadEntry,
    getProfiles, switchProfile, createProfile, renameProfile, deleteProfile, assignProfile, relPath, type InstallProfiles, type Profile,
    findProblems, getIgnored, setIgnored, type Problem,
    logMessage, openLogFolder, scanCleanup, runCleanup, type CleanupItem, type CleanupCategory,
    getQuarantine, resolveQuarantine, onQuarantineChanged, getAskOtherSites, setAskOtherSites, virusTotal, virusTotalHash, type Quarantined,
    indexKeyStatus, setIndexKey, openIndexLink, type IndexKeyStatus, indexList, indexDetail, installResource, type IndexMod, type IndexPage, type IndexDetail, type IndexSort,
    type GameInstall, type ModInfo, type Conflict, type ModMeta, type UpdateInfo,
  } from "$lib/api";
  import { t, hasKey, lang, getPref, setPref, type LangPref } from "$lib/i18n.svelte";
  import { theme, setTheme, THEMES, lens, lensGroup, listGlassAction, listGlass, setListGlass, webglState, backdropUrl, type Theme, type ListGlass } from "$lib/theme.svelte";

  const CUSTOM_KEY = "customFolders";

  let installs = $state<GameInstall[]>([]);
  let selected = $state<GameInstall | null>(null);
  let mods = $state<ModInfo[]>([]);
  let conflicts = $state<Conflict[]>([]);
  let checkingConflicts = $state(false);
  let query = $state("");
  let tab = $state<"mods" | "conflicts" | "index">("mods");
  let loading = $state(true);
  let running = $state(false);
  let toast = $state("");
  let confirmDelete = $state<ModInfo[] | null>(null);
  let selecting = $state(false);
  const picked = new SvelteSet<string>();
  let bulkBusy = $state(false);
  let busy = $state<string | null>(null);
  let meta = $state<Record<string, ModMeta>>({});
  let updates = $state<Record<string, UpdateInfo>>({});
  let checkingUpdates = $state(false);
  let updating = $state<string | null>(null);
  let targets = $state<string[]>([]);
  let copySource = $state<ModInfo | null>(null);
  let showBackup = $state(false);
  let progress = $state<Progress | null>(null);
  let backupBusy = $state(false);
  let aliases = $state<Record<string, string>>({});
  let thumbs = $state<Record<string, string>>({});
  let view = $state<"list" | "tiles">((typeof localStorage !== "undefined" && (localStorage.getItem("view") as "list" | "tiles")) || "list");
  let menuMod = $state<ModInfo | null>(null);
  let showWeb = $state(false);
  let webUrl = $state("");
  let bookmarks = $state<Bookmark[]>([]);
  let downloads = $state<DownloadEntry[]>([]);
  // ---- Profile ----
  let profiles = $state<InstallProfiles | null>(null);
  let showProfiles = $state(false);
  let profileFor = $state<ModInfo | null>(null);
  let profileBusy = $state(false);
  let newName = $state("");
  let newCopy = $state(false);
  let newSwitch = $state(true);
  let renamingProfile = $state<string | null>(null);
  let profileRename = $state("");
  let deletingProfile = $state<Profile | null>(null);
  let activeProfile = $derived(profiles?.profiles.find((p) => p.id === profiles?.active) ?? null);

  function profileName(p: Profile) {
    return p.name || t("mainProfile");
  }
  async function loadProfiles() {
    if (!selected) return;
    const folder = selected.modsFolder;
    try {
      const p = await getProfiles(folder);
      if (selected?.modsFolder === folder) profiles = p;
    } catch (e) {
      fail(e);
    }
  }
  async function profileOp(fn: (folder: string) => Promise<InstallProfiles>, reload = false) {
    if (!selected || profileBusy) return false;
    profileBusy = true;
    try {
      profiles = await fn(selected.modsFolder);
      if (reload) await refresh();
      return true;
    } catch (e) {
      fail(e);
      return false;
    } finally {
      profileBusy = false;
    }
  }
  async function doSwitchProfile(id: string) {
    if (await profileOp((f) => switchProfile(f, id), true)) {
      const p = profiles?.profiles.find((x) => x.id === id);
      if (p) showToast(t("profileSwitched", { name: profileName(p) }));
    }
  }
  async function doCreateProfile() {
    const name = newName.trim();
    if (!name) return;
    if (await profileOp((f) => createProfile(f, name, newCopy, newSwitch), newSwitch)) {
      newName = "";
      if (newSwitch) showToast(t("profileSwitched", { name }));
    }
  }
  async function doRenameProfile(p: Profile) {
    const name = profileRename.trim();
    renamingProfile = null;
    if (name && name !== p.name) await profileOp((f) => renameProfile(f, p.id, name));
  }
  function exclusiveCount(p: Profile) {
    return p.mods.filter((r) => !profiles?.profiles.some((o) => o.id !== p.id && o.mods.includes(r))).length;
  }
  async function doDeleteProfile() {
    const p = deletingProfile;
    deletingProfile = null;
    if (!p || !selected || profileBusy) return;
    profileBusy = true;
    try {
      const n = await deleteProfile(selected.modsFolder, p.id);
      showToast(t("profileDeleted", { n }));
      profiles = await getProfiles(selected.modsFolder);
    } catch (e) {
      fail(e);
    } finally {
      profileBusy = false;
    }
  }
  function modRel(m: ModInfo) {
    return selected ? relPath(selected.modsFolder, m.path) : null;
  }
  async function toggleMembership(m: ModInfo, p: Profile, member: boolean) {
    const parked = p.id === profiles?.active && !member;
    if (await profileOp((f) => assignProfile(f, m.path, p.id, member), parked)) {
      if (parked) profileFor = null;
    }
  }

  // ---- Sicherheit: gesperrte Mods ----
  type Warn = { name: string; source?: string | null; executables: string[]; sha256?: string; dl?: number; zipPath?: string };
  let quarantine = $state<Quarantined[]>([]);
  let zipWarn = $state<Warn | null>(null);
  let warnBusy = $state(false);
  let warn = $derived<Warn | null>(zipWarn ?? (quarantine[0] ? { ...quarantine[0], dl: quarantine[0].id } : null));
  let dontAsk = $state(false);
  let askSites = $state(true);
  $effect(() => {
    if (showSettings) getAskOtherSites().then((v) => (askSites = v)).catch(fail);
  });
  async function toggleAskSites(e: Event) {
    const box = e.currentTarget as HTMLInputElement;
    try {
      await setAskOtherSites(box.checked);
      askSites = box.checked;
    } catch (err) {
      box.checked = askSites;
      fail(err);
    }
  }
  async function loadQuarantine() {
    quarantine = await getQuarantine().catch(() => []);
  }
  async function decide(install: boolean) {
    const w = warn;
    if (!w || warnBusy) return;
    warnBusy = true;
    try {
      if (w.dl !== undefined) {
        await resolveQuarantine(w.dl, install, !!w.source && dontAsk);
        dontAsk = false;
        await loadQuarantine();
      } else {
        zipWarn = null;
        if (install && w.zipPath) {
          const r = await installFromFile(effectiveTargets, w.zipPath, true);
          if (r?.files.length) {
            showToast(t("installed", { files: r.files.join(", ") }));
            await refresh();
          }
        }
      }
    } catch (e) {
      fail(e);
    } finally {
      warnBusy = false;
    }
  }

  // ---- Probleme und Ignorieren ----
  let problems = $state<Problem[]>([]);
  let ignored = $state<string[]>([]);
  let showIgnored = $state(false);
  const conflictKey = (c: Conflict) => "conflict:" + [c.modA, c.modB].sort().join("|");
  let shownConflicts = $derived(conflicts.filter((c) => showIgnored || !ignored.includes(conflictKey(c))));
  let shownProblems = $derived(problems.filter((p) => showIgnored || !ignored.includes(p.key)));
  let openConflicts = $derived(conflicts.filter((c) => !ignored.includes(conflictKey(c))));
  let openProblems = $derived(problems.filter((p) => !ignored.includes(p.key)));
  let ignoredCount = $derived(conflicts.length + problems.length - openConflicts.length - openProblems.length);
  let issueCount = $derived(openConflicts.length + openProblems.length);
  let problemFiles = $derived(new Set(openProblems.map((p) => p.fileName)));
  function problemText(p: Problem) {
    const key = "prob_" + p.kind;
    return hasKey(key) ? t(key, { items: p.items.join(", ") }) : p.kind;
  }
  function problemTitle(p: Problem) {
    const m = mods.find((x) => x.fileName === p.fileName);
    return m ? displayName(m) : p.modName;
  }
  async function toggleIgnore(key: string, ig: boolean) {
    if (!selected) return;
    try {
      ignored = await setIgnored(selected.modsFolder, key, ig);
    } catch (e) {
      fail(e);
    }
  }
  let showDownloads = $state(false);
  let dlRunning = $derived(downloads.filter((d) => d.status === "running").length);
  let dlErrors = $derived(downloads.filter((d) => d.status === "error" || d.status === "blocked").length);
  async function loadDownloads() {
    downloads = await getDownloads().catch(() => []);
  }

  // ---- Mod-Übersicht (Repo in der App) ----
  const INDEX_HOST = "beamng-api.neondoesstuff.com";
  const INDEX_OK_KEY = "indexOk";
  const INDEX_CATS = ["vehicles", "maps", "scenarios", "skins", "mods_of_mods", "ui_apps", "sounds", "license_plates", "track_builder", "automation"];
  let idxOk = $state(typeof localStorage !== "undefined" && localStorage.getItem(INDEX_OK_KEY) === "1");
  let idxQuery = $state("");
  let idxCat = $state("");
  let idxSort = $state<IndexSort>("newest");
  let idxPage = $state<IndexPage | null>(null);
  let idxLoading = $state(false);
  let idxError = $state("");
  let idxRun = 0;
  // Blättern und Wiederholen beziehen sich auf die abgeschickte Suche, nicht auf halb Getipptes im Suchfeld
  let idxSent = { query: "", page: 1 };
  let idxList = $state<HTMLElement | null>(null);
  let idxMod = $state<IndexMod | null>(null);
  let idxDetail = $state<IndexDetail | null>(null);
  let idxDetailError = $state("");
  const idxBroken = new SvelteSet<string>();
  let idxPages = $derived(idxPage ? Math.max(1, Math.ceil(idxPage.total / idxPage.pageSize)) : 1);
  let idxInstalled = $derived(new Set(mods.map((m) => meta[m.fileName]?.resourceId).filter((id) => id != null)));
  let idxBusy = $derived(new Set(downloads.filter((d) => d.status === "running").map((d) => d.resourceId)));

  function catLabel(c: string) {
    const key = "icat_" + c;
    return hasKey(key) ? t(key) : c;
  }
  function openIndex() {
    tab = "index";
    stopSelecting();
    if (idxOk && !idxPage && !idxLoading) loadIndex(1);
  }
  let idxInfo = $state(false); // Hinweis noch einmal ansehen, die Zustimmung bleibt
  let keyBlock = $state<HTMLElement | null>(null);
  async function openKeySettings() {
    showSettings = true;
    await tick();
    keyBlock?.scrollIntoView({ block: "center" });
  }
  function acceptIndex() {
    idxInfo = false;
    if (idxOk && idxPage) return;
    idxOk = true;
    localStorage.setItem(INDEX_OK_KEY, "1");
    loadIndex(1);
  }
  async function loadIndex(page: number, query = idxQuery.trim()) {
    const run = ++idxRun;
    idxSent = { query, page };
    idxLoading = true;
    idxError = "";
    try {
      const p = await indexList(query, idxCat || null, idxSort, page);
      if (run !== idxRun) return;
      idxPage = p;
      idxList?.scrollTo(0, 0);
    } catch (e) {
      if (run !== idxRun) return;
      idxError = String(e);
      logMessage("warn", idxError);
    } finally {
      if (run === idxRun) idxLoading = false;
    }
  }
  async function showIndexMod(m: IndexMod) {
    idxMod = m;
    idxDetail = null;
    idxDetailError = "";
    try {
      const d = await indexDetail(m.id);
      if (idxMod?.id === m.id) idxDetail = d;
    } catch (e) {
      if (idxMod?.id === m.id) idxDetailError = String(e);
    }
  }
  function installIndexMod(m: IndexMod) {
    if (!selected) return showToast(t("pickInstallFirst"));
    installResource(m.id, m.title, effectiveTargets).catch(fail);
  }
  function day(iso: string) {
    const d = new Date(iso);
    return isNaN(d.getTime()) ? iso : d.toLocaleDateString(lang());
  }

  // ---- Einstellungen / Design ----
  let showSettings = $state(false);
  let idxKey = $state<IndexKeyStatus | null>(null);
  let idxKeyInput = $state("");
  let idxKeyError = $state("");
  let idxKeyBusy = $state(false);
  $effect(() => {
    if (!showSettings && !(tab === "index" && (!idxOk || idxInfo))) return;
    idxKeyInput = "";
    idxKeyError = "";
    indexKeyStatus().then((s) => (idxKey = s)).catch(fail);
  });
  async function saveIndexKey(key: string | null) {
    if (idxKeyBusy) return;
    idxKeyBusy = true;
    idxKeyError = "";
    try {
      idxKey = await setIndexKey(key);
      idxKeyInput = "";
    } catch (e) {
      idxKeyError = String(e);
    } finally {
      idxKeyBusy = false;
    }
  }
  let vpTick = $state(0);
  let vpTimer: ReturnType<typeof setTimeout> | undefined;
  function onWinResize() {
    closeMenu();
    clearTimeout(vpTimer);
    vpTimer = setTimeout(() => vpTick++, 120);
  }
  let bgUrl = $derived(vpTick >= 0 ? backdropUrl(theme()) : "");
  $effect(() => {
    document.documentElement.dataset.theme = theme();
  });
  $effect(() => {
    if (bgUrl) document.documentElement.style.setProperty("--bd", `url("${bgUrl}")`);
    else document.documentElement.style.removeProperty("--bd");
  });
  const SIDE_LENS = ".store-btn, .sidebar > .ghost, .profile-row .ghost";
  const MAIN_LENS = "header .ghost, header .search, header .seg, .tabs";

  $effect(() => {
    const l = lang();
    document.documentElement.lang = l;
    setLanguage(l).catch(() => {});
  });

  async function loadBookmarks() {
    bookmarks = await getBookmarks().catch(() => []);
  }
  function openWeb() {
    if (!selected) return showToast(t("pickInstallFirst"));
    webUrl = "";
    showWeb = true;
    loadBookmarks();
  }
  async function goWeb(url: string) {
    if (!url.trim()) return;
    showWeb = false;
    await store(url.trim());
  }
  async function saveWebBookmark() {
    if (!webUrl.trim()) return;
    try {
      bookmarks = await addBookmark(webUrl.trim());
    } catch (e) {
      fail(e);
    }
  }
  async function dropBookmark(b: Bookmark) {
    try {
      bookmarks = await removeBookmark(b.url);
    } catch (e) {
      fail(e);
    }
  }
  let menuPos = $state<{ right: number; top?: number; bottom?: number }>({ right: 0 });

  function openMenu(e: MouseEvent, m: ModInfo) {
    e.stopPropagation();
    if (menuMod?.path === m.path) return closeMenu();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const right = window.innerWidth - r.right;
    // Nach oben aufklappen, wenn unten kein Platz ist
    menuPos = r.bottom + 275 > window.innerHeight ? { right, bottom: window.innerHeight - r.top + 6 } : { right, top: r.bottom + 6 };
    menuMod = m;
  }
  function closeMenu() {
    menuMod = null;
  }
  // Mod merken, BEVOR das Menü zugeht: Danach ist menuMod (und alles, was daran hängt) null.
  function menuAction(fn: (m: ModInfo) => unknown) {
    const mod = menuMod;
    closeMenu();
    if (mod) fn(mod);
  }
  let renaming = $state<string | null>(null);
  let renameValue = $state("");
  let brokenImg = $state<Record<string, boolean>>({});

  function displayName(m: ModInfo) {
    return aliases[m.fileName] ?? m.name;
  }
  function imageFor(m: ModInfo): string | null {
    if (thumbs[m.fileName] && !brokenImg[m.fileName]) return thumbs[m.fileName];
    const rid = meta[m.fileName]?.resourceId;
    if (rid && !brokenImg[m.fileName + "#icon"]) return beamngIcon(rid);
    return null;
  }
  function imgError(m: ModInfo) {
    if (thumbs[m.fileName] && !brokenImg[m.fileName]) brokenImg[m.fileName] = true;
    else brokenImg[m.fileName + "#icon"] = true;
  }
  function setView(v: "list" | "tiles") {
    view = v;
    localStorage.setItem("view", v);
  }
  function startRename(m: ModInfo) {
    closeMenu();
    renaming = m.path;
    renameValue = displayName(m);
  }
  async function commitRename(m: ModInfo) {
    if (renaming !== m.path || !selected) return;
    renaming = null;
    const v = renameValue.trim();
    const alias = v && v !== m.name ? v : null;
    try {
      await setAlias(selected.modsFolder, m.fileName, alias);
      aliases = await getAliases(selected.modsFolder);
    } catch (e) {
      fail(e);
    }
  }

  // Ziele immer gültig halten: nur vorhandene Installationen, sonst die ausgewählte
  let effectiveTargets = $derived.by(() => {
    const valid = targets.filter((t) => installs.some((i) => i.modsFolder === t));
    return valid.length ? valid : selected ? [selected.modsFolder] : [];
  });
  $effect(() => {
    setStoreTargets(effectiveTargets).catch(() => {});
  });

  const kindLabel = (k: GameInstall["kind"]) =>
    t(({ native: "kindNative", proton: "kindProton", windows: "kindWindows", custom: "kindCustom" } as const)[k]);
  const sourceLabel = (s: ModInfo["source"]) => t(({ repo: "srcRepo", manual: "srcManual", unpacked: "srcUnpacked" } as const)[s]);
  const originLabel = (o: ModMeta["origin"]) => (o === "beamng" ? "beamng.com" : t("originOther"));

  // ---- Kategorien, Status, Sortierung ----
  type ModSort = "name" | "category" | "size" | "updated";
  const SORTS: Record<ModSort, "sortName" | "sortCategory" | "sortSize" | "sortUpdated"> = { name: "sortName", category: "sortCategory", size: "sortSize", updated: "sortUpdated" };
  const SORT_KEY = "modSort";
  const MOD_CATS = [...INDEX_CATS, "other"];
  let details = $state<Record<string, ModDetails>>({});
  let detailFor = $state<ModInfo | null>(null);
  let catPick = $state("");
  let statusPick = $state("");
  const savedSort = typeof localStorage !== "undefined" ? localStorage.getItem(SORT_KEY) : null;
  let modSort = $state<ModSort>(savedSort && savedSort in SORTS ? (savedSort as ModSort) : "name");

  const catOf = (m: ModInfo) => details[m.path]?.category ?? "other";
  const statusOf = (m: ModInfo) => details[m.path]?.status ?? "none";
  let catCounts = $derived.by(() => {
    const n: Record<string, number> = {};
    for (const m of mods) n[catOf(m)] = (n[catOf(m)] ?? 0) + 1;
    return n;
  });
  let modCats = $derived(MOD_CATS.filter((c) => catCounts[c]));
  let modStatuses = $derived([...new Set(mods.map(statusOf))].filter((s) => s !== "none").sort());
  // Gibt es die gewählte Kategorie nach Löschen oder Ordnerwechsel nicht mehr, gilt wieder "Alle"
  let catFilter = $derived(catCounts[catPick] ? catPick : "");
  let statusFilter = $derived(modStatuses.length && (statusPick === "none" || modStatuses.includes(statusPick)) ? statusPick : "");

  function setSort(s: ModSort) {
    modSort = s;
    localStorage.setItem(SORT_KEY, s);
  }
  function resetFilters() {
    query = catPick = statusPick = "";
  }
  /** Zweite Zeile in der Liste: was der Mod über sich selbst sagt */
  function infoLine(m: ModInfo) {
    const d = details[m.path];
    if (!d) return "";
    return [d.title ?? d.vehicles[0]?.name ?? d.maps[0], d.author, d.version && (/^\d/.test(d.version) ? "v" + d.version : d.version)].filter(Boolean).join(" · ");
  }
  const unixDay = (s: number) => day(new Date(s * 1000).toISOString());
  function vehicleText(v: ModDetails["vehicles"][number]) {
    const kind = v.kind && (hasKey("vt_" + v.kind) ? t(("vt_" + v.kind) as "vt_Car") : v.kind);
    const extra = [kind, v.years].filter(Boolean).join(", ");
    return extra ? `${v.name} (${extra})` : v.name;
  }

  let filtered = $derived.by(() => {
    const q = query.toLowerCase();
    const byName = (a: ModInfo, b: ModInfo) => displayName(a).localeCompare(displayName(b), lang());
    const order: Record<ModSort, (a: ModInfo, b: ModInfo) => number> = {
      name: byName,
      category: (a, b) => MOD_CATS.indexOf(catOf(a)) - MOD_CATS.indexOf(catOf(b)),
      size: (a, b) => b.sizeBytes - a.sizeBytes,
      updated: (a, b) => (details[b.path]?.lastUpdate ?? 0) - (details[a.path]?.lastUpdate ?? 0),
    };
    return mods
      .filter((m) => [m.name, aliases[m.fileName], details[m.path]?.title, details[m.path]?.author].join(" ").toLowerCase().includes(q))
      .filter((m) => (!catFilter || catOf(m) === catFilter) && (!statusFilter || statusOf(m) === statusFilter))
      .sort((a, b) => order[modSort](a, b) || byName(a, b));
  });
  /** Zwischenüberschrift, wenn nach Kategorie sortiert ist und hier eine neue beginnt */
  const groupStart = (i: number) => modSort === "category" && (i === 0 || catOf(filtered[i]) !== catOf(filtered[i - 1]));
  let activeCount = $derived(mods.filter((m) => m.active !== false).length);
  let conflictNames = $derived(new Set(conflicts.filter((c) => !ignored.includes(conflictKey(c))).flatMap((c) => [c.modA, c.modB])));

  function size(b: number) {
    if (b >= 1e9) return (b / 1e9).toFixed(1) + " GB";
    if (b >= 1e6) return (b / 1e6).toFixed(1) + " MB";
    return Math.max(1, Math.round(b / 1e3)) + " KB";
  }

  /** Fehler anzeigen und ins Log schreiben */
  function fail(e: unknown) {
    const msg = String(e);
    logMessage("warn", msg);
    showToast(msg);
  }

  function showToast(msg: string) {
    toast = msg;
    setTimeout(() => (toast === msg ? (toast = "") : null), 5000);
  }

  // ---- Aufräumen ----
  const CAT_ORDER: CleanupCategory[] = ["cache", "oldVersion", "logs", "shaderCache", "backup", "profilePool", "mods"];
  let showCleanup = $state(false);
  let cleanScope = $state("all");
  let cleanItems = $state<CleanupItem[]>([]);
  let cleanChecked = new SvelteSet<string>();
  let cleanLoading = $state(false);
  let cleanStep = $state<"pick" | "confirm">("pick");
  let cleanBusy = $state(false);
  let cleanTrash = $state(false);
  let cleanFolders = $derived(cleanScope === "all" ? installs.map((i) => i.userFolder) : [cleanScope]);
  let cleanSel = $derived(cleanItems.filter((i) => cleanChecked.has(i.id)));
  let cleanSize = $derived(cleanSel.reduce((a, i) => a + i.sizeBytes, 0));
  let cleanGroups = $derived(
    cleanFolders
      .map((uf) => ({ uf, gi: installs.find((i) => i.userFolder === uf), items: cleanItems.filter((i) => i.userFolder === uf).sort((a, b) => CAT_ORDER.indexOf(a.category) - CAT_ORDER.indexOf(b.category) || b.label.localeCompare(a.label, undefined, { numeric: true })) }))
      .filter((g) => g.items.length),
  );
  function installName(gi: GameInstall | undefined) {
    if (!gi) return "";
    const same = installs.filter((i) => i.kind === gi.kind).length > 1;
    return same ? `${kindLabel(gi.kind)} · ${gi.userFolder.split(/[\\/]/).slice(-2).join("/")}` : kindLabel(gi.kind);
  }
  async function loadCleanup() {
    cleanLoading = true;
    cleanStep = "pick";
    try {
      cleanItems = await scanCleanup(cleanFolders, installs.map((i) => i.userFolder));
      cleanChecked.clear();
      for (const i of cleanItems) if (i.preselect) cleanChecked.add(i.id);
    } catch (e) {
      fail(e);
      cleanItems = [];
    } finally {
      cleanLoading = false;
    }
  }
  function openCleanup() {
    showSettings = false;
    showCleanup = true;
    cleanScope = "all";
    cleanTrash = false;
    loadCleanup();
  }
  function toggleClean(id: string) {
    if (cleanChecked.has(id)) cleanChecked.delete(id);
    else cleanChecked.add(id);
  }
  async function doCleanup() {
    cleanBusy = true;
    try {
      const r = await runCleanup(cleanSel.map((i) => i.id), cleanFolders, installs.map((i) => i.userFolder), cleanTrash);
      showToast(t("cleanupDone", { n: r.deleted, size: size(r.freedBytes) }) + (r.errors.length ? " " + t("cleanupErrors", { n: r.errors.length }) : ""));
      await loadCleanup();
      if (selected) await refresh();
    } catch (e) {
      fail(e);
    } finally {
      cleanBusy = false;
    }
  }

  async function refresh() {
    if (!selected) return;
    try {
      [mods, meta, aliases] = await Promise.all([listMods(selected.modsFolder), getMeta(selected.modsFolder), getAliases(selected.modsFolder)]);
    } catch (e) {
      fail(e);
      mods = [];
    }
    const folder = selected.modsFolder;
    loadProfiles();
    getIgnored(folder).then((i) => selected?.modsFolder === folder && (ignored = i)).catch(() => {});
    getThumbs(folder)
      .then((t) => selected?.modsFolder === folder && ((thumbs = t), (brokenImg = {})))
      .catch(() => {});
    getDetails(folder)
      .then((d) => selected?.modsFolder === folder && (details = d))
      .catch((e) => logMessage("warn", String(e)));
    checkConflicts();
  }

  async function checkConflicts() {
    if (!selected) return;
    const folder = selected.modsFolder;
    checkingConflicts = true;
    try {
      const [c, p] = await Promise.all([findConflicts(folder), findProblems(folder)]);
      if (selected?.modsFolder === folder) [conflicts, problems] = [c, p];
    } catch (e) {
      fail(e);
    } finally {
      checkingConflicts = false;
    }
  }

  async function select(gi: GameInstall) {
    if (targets.length <= 1) targets = [gi.modsFolder];
    selected = gi;
    conflicts = [];
    problems = [];
    profiles = null;
    updates = {};
    await refresh();
  }

  async function toggle(m: ModInfo) {
    if (!selected || busy) return;
    const next = m.active === false; // unbekannt (null) zählt als aktiv
    busy = m.path;
    try {
      await setModActive(selected.modsFolder, m, next);
      m.active = next;
    } catch (e) {
      fail(e);
    } finally {
      busy = null;
    }
  }

  async function doDelete() {
    const list = confirmDelete;
    confirmDelete = null;
    if (!list?.length || !selected) return;
    bulkBusy = true;
    const failed: string[] = [];
    let lastError = "";
    for (const m of list) {
      try {
        await deleteMod(selected.modsFolder, m);
        picked.delete(m.path);
      } catch (e) {
        failed.push(displayName(m));
        lastError = String(e);
      }
    }
    bulkBusy = false;
    const ok = list.length - failed.length;
    if (failed.length) showToast(t("delPartial", { ok, n: failed.length, names: failed.slice(0, 3).join(", "), err: lastError }));
    else showToast(list.length === 1 ? t("delOne", { name: displayName(list[0]) }) : t("delMany", { n: ok }));
    if (!picked.size) selecting = false;
    await refresh();
  }

  let pickedMods = $derived(mods.filter((m) => picked.has(m.path)));

  function togglePick(m: ModInfo) {
    if (picked.has(m.path)) picked.delete(m.path);
    else picked.add(m.path);
  }
  function stopSelecting() {
    selecting = false;
    picked.clear();
  }
  function pickAll() {
    if (filtered.every((m) => picked.has(m.path))) picked.clear();
    else filtered.forEach((m) => picked.add(m.path));
  }
  async function bulkActive(active: boolean) {
    if (!selected || bulkBusy) return;
    bulkBusy = true;
    let failed = 0;
    let lastError = "";
    for (const m of pickedMods) {
      if ((m.active !== false) === active) continue;
      try {
        await setModActive(selected.modsFolder, m, active);
        m.active = active;
      } catch (e) {
        failed++;
        lastError = String(e);
      }
    }
    bulkBusy = false;
    if (failed) showToast(t("bulkFail", { n: failed, err: lastError }));
  }

  async function addFolder() {
    try {
      const path = await pickFolder();
      if (!path) return;
      const gi = await inspectFolder(path);
      if (!installs.some((i) => i.modsFolder === gi.modsFolder)) installs = [...installs, gi];
      const saved: string[] = JSON.parse(localStorage.getItem(CUSTOM_KEY) ?? "[]");
      if (!saved.includes(gi.userFolder)) localStorage.setItem(CUSTOM_KEY, JSON.stringify([...saved, gi.userFolder]));
      await select(installs.find((i) => i.modsFolder === gi.modsFolder)!);
    } catch (e) {
      fail(e);
    }
  }

  async function runUpdateCheck() {
    if (!selected || checkingUpdates) return;
    checkingUpdates = true;
    try {
      const list = await checkUpdates(selected.modsFolder);
      updates = Object.fromEntries(list.map((u) => [u.fileName, u]));
      showToast(list.length ? t("updatesFound", { n: list.length }) : t("upToDate"));
    } catch (e) {
      fail(e);
    } finally {
      checkingUpdates = false;
    }
  }

  async function doUpdate(m: ModInfo) {
    if (!selected || updating) return;
    updating = m.fileName;
    try {
      await updateMod(selected.modsFolder, m.fileName);
      const { [m.fileName]: _, ...rest } = updates;
      updates = rest;
      showToast(t("updated", { name: displayName(m) }));
      await refresh();
    } catch (e) {
      fail(e);
    } finally {
      updating = null;
    }
  }

  async function store(url?: string) {
    if (!selected) return showToast(t("pickInstallFirst"));
    try {
      await openStore(effectiveTargets, url);
    } catch (e) {
      fail(e);
    }
  }

  async function installZip() {
    if (!selected) return;
    try {
      const r = await installFromFile(effectiveTargets);
      if (r?.blocked.length) {
        zipWarn = { name: r.path.split(/[\\/]/).pop() ?? r.path, executables: r.blocked, zipPath: r.path };
      } else if (r) {
        showToast(t("installed", { files: r.files.join(", ") }));
        await refresh();
      }
    } catch (e) {
      fail(e);
    }
  }

  function toggleTarget(folder: string) {
    const cur = effectiveTargets;
    targets = cur.includes(folder) ? cur.filter((t) => t !== folder) : [...cur, folder];
  }

  async function doCopy(to: GameInstall) {
    const m = copySource;
    copySource = null;
    if (!m || !selected) return;
    try {
      await copyMod(selected.modsFolder, m, to.modsFolder);
      showToast(t("copied", { name: displayName(m), to: label(to) }));
    } catch (e) {
      fail(e);
    }
  }

  function label(gi: GameInstall) {
    return kindLabel(gi.kind);
  }

  async function runBackup(kind: "export" | "import") {
    if (!selected || backupBusy) return;
    backupBusy = true;
    progress = null;
    try {
      const n = kind === "export" ? await exportBackup(selected.modsFolder) : await importBackup(selected.modsFolder);
      if (n !== null) {
        showToast(kind === "export" ? t("backupDone", { n }) : t("backupRestored", { n }));
        showBackup = false;
        if (kind === "import") await refresh();
      }
    } catch (e) {
      fail(e);
    } finally {
      backupBusy = false;
      progress = null;
    }
  }

  function removeCustom(gi: GameInstall) {
    const saved: string[] = JSON.parse(localStorage.getItem(CUSTOM_KEY) ?? "[]");
    localStorage.setItem(CUSTOM_KEY, JSON.stringify(saved.filter((p) => p !== gi.userFolder)));
    installs = installs.filter((i) => i !== gi);
    if (selected === gi) installs.length ? select(installs[0]) : ((selected = null), (mods = []));
  }

  onMount(() => {
    const onErr = (ev: ErrorEvent) => logMessage("error", `JS: ${ev.message} (${ev.filename}:${ev.lineno})`);
    const onRej = (ev: PromiseRejectionEvent) => logMessage("error", `JS (Promise): ${String(ev.reason)}`);
    window.addEventListener("error", onErr);
    window.addEventListener("unhandledrejection", onRej);
    (async () => {
      try {
        installs = await detectInstalls();
        if (inTauri) {
          for (const p of JSON.parse(localStorage.getItem(CUSTOM_KEY) ?? "[]") as string[]) {
            try {
              const gi = await inspectFolder(p);
              if (!installs.some((i) => i.modsFolder === gi.modsFolder)) installs = [...installs, gi];
            } catch {}
          }
        }
        if (installs.length) await select(installs[0]);
      } catch (e) {
        fail(e);
      } finally {
        loading = false;
      }
    })();
    const poll = async () => (running = await gameRunning().catch(() => false));
    poll();
    const timer = setInterval(poll, 4000);
    let unlisten = () => {};
    let unlistenProgress = () => {};
    let unlistenMarks = () => {};
    onProgress((p) => (progress = p)).then((u) => (unlistenProgress = u));
    onBookmarksChanged(() => showWeb && loadBookmarks()).then((u) => (unlistenMarks = u));
    let unlistenDl = () => {};
    let unlistenQ = () => {};
    loadQuarantine();
    onQuarantineChanged(loadQuarantine).then((u) => (unlistenQ = u));
    loadDownloads();
    onDownloadsChanged(loadDownloads).then((u) => (unlistenDl = u));
    onStoreEvents(
      (ev) => {
        showToast(ev.message);
        if (ev.ok && selected?.modsFolder === ev.modsFolder) refresh();
      },
      (msg) => showToast(msg),
    ).then((u) => (unlisten = u));
    return () => (clearInterval(timer), unlisten(), unlistenProgress(), unlistenMarks(), unlistenDl(), unlistenQ(), window.removeEventListener("error", onErr), window.removeEventListener("unhandledrejection", onRej));
  });
</script>

<div class="backdrop" aria-hidden="true" style={bgUrl ? `background-image: url("${bgUrl}")` : undefined}>
  <div class="blob a"></div>
  <div class="blob b"></div>
  <div class="blob c"></div>
</div>

<svelte:window onclick={closeMenu} onresize={onWinResize} />

<div class="shell">
  <aside class="glass sidebar" use:lens={theme()} use:lensGroup={{ theme: theme(), selector: SIDE_LENS }}>
    <h1>BeamNG<span>Mod Manager</span></h1>
    <p class="section">{t("installs")}</p>
    {#if loading}
      <p class="muted">{t("searching")}</p>
    {:else if installs.length === 0}
      <p class="muted">{t("noInstall")}</p>
    {/if}
    {#each installs as gi}
      <div class="install-wrap">
        <button class="install" class:active={gi === selected} onclick={() => select(gi)} title={gi.modsFolder}>
          <span class="kind">{kindLabel(gi.kind)}</span>
          <span class="path">{gi.modsFolder}</span>
          {#if !gi.modsFolderExists}<span class="warn">{t("noModsFolder")}</span>{/if}
        </button>
        {#if gi.kind === "custom"}
          <button class="x" title={t("remove")} onclick={() => removeCustom(gi)}>×</button>
        {/if}
      </div>
    {/each}
    {#if inTauri}
      <button class="ghost" onclick={addFolder}>{t("addFolder")}</button>
    {/if}

    {#if selected && profiles}
      <p class="section spaced">{t("profile")}</p>
      <div class="profile-row">
        <select class="profile-select" value={profiles.active} disabled={running || profileBusy}
          onchange={(e) => doSwitchProfile((e.currentTarget as HTMLSelectElement).value)}>
          {#each profiles.profiles as p (p.id)}
            <option value={p.id}>{profileName(p)} ({p.mods.length})</option>
          {/each}
        </select>
        <button class="ghost icon" title={t("manageProfiles")} onclick={() => (showProfiles = true)}>⚙</button>
      </div>
    {/if}

    <p class="section spaced">{t("findMods")}</p>
    {#if installs.length > 1}
      <div class="targets">
        <span class="muted small">{t("installTo")}</span>
        {#each installs as gi}
          <label class="check" title={gi.modsFolder}>
            <input type="checkbox" checked={effectiveTargets.includes(gi.modsFolder)} onchange={() => toggleTarget(gi.modsFolder)} />
            {label(gi)}
          </label>
        {/each}
      </div>
    {/if}
    <button class="store-btn" class:current={tab === "index"} onclick={openIndex}>
      <span class="kind">{t("idxTab")}</span><span class="path">{t("idxSub")}</span>
    </button>
    <button class="store-btn" onclick={() => store()}>
      <span class="kind">{t("beamngRepo")}</span><span class="path">{t("beamngRepoSub")}</span>
    </button>
    <button class="store-btn" onclick={openWeb}>
      <span class="kind">{t("otherSite")}</span><span class="path">{t("otherSiteSub")}</span>
    </button>
    {#if downloads.length}
      <button class="store-btn dl-btn" class:bad={dlErrors} onclick={() => (showDownloads = true)}>
        <span class="kind">⬇ {t("downloads")}</span>
        <span class="path">
          {t("dlSummary", { n: downloads.length })}{#if dlRunning}{" · "}{t("dlRunning", { n: dlRunning })}{/if}{#if dlErrors}{" · "}<b>{t("dlErrors", { n: dlErrors })}</b>{/if}
        </span>
      </button>
    {/if}
    {#if inTauri}
      <button class="ghost" onclick={installZip}>{t("installZip")}</button>
    {/if}
    <button class="ghost settings-btn" onclick={() => (showSettings = true)}>⚙ {t("settings")}</button>
    <p class="disclaimer">
      {t("disclaimer")}
      {#if inTauri}<button class="link" title={t("openLogsTitle")} onclick={() => openLogFolder().catch(fail)}>{t("openLogs")}</button>{/if}
    </p>
  </aside>

  <main class="glass content" use:lens={theme()} use:lensGroup={{ theme: theme(), selector: MAIN_LENS }}>
    {#if tab === "index"}
    <header>
      <div class="title">
        <h2>{t("idxTitle")}</h2>
        <p class="muted">{idxPage && !idxError ? t("idxCount", { n: idxPage.total.toLocaleString(lang()) }) : " "}</p>
      </div>
      {#if idxOk && !idxInfo}
        <form class="actions" onsubmit={(e) => (e.preventDefault(), loadIndex(1))}>
          <input class="search" placeholder={t("idxSearch")} bind:value={idxQuery} spellcheck="false" />
          <button class="ghost" disabled={idxLoading}>{t("idxGo")}</button>
          <select class="set-select" bind:value={idxCat} onchange={() => loadIndex(1)}>
            <option value="">{t("idxAll")}</option>
            {#each INDEX_CATS as c (c)}<option value={c}>{catLabel(c)}</option>{/each}
          </select>
          <select class="set-select" bind:value={idxSort} onchange={() => loadIndex(1)}>
            <option value="newest">{t("idxSortNewest")}</option>
            <option value="downloads">{t("idxSortDownloads")}</option>
            <option value="title">{t("idxSortTitle")}</option>
          </select>
        </form>
      {/if}
    </header>
    {:else}
    <header>
      <div class="title">
        <h2>Mods</h2>
        <p class="muted">{t("countLine", { n: mods.length, a: activeCount })}{#if profiles && profiles.profiles.length > 1 && activeProfile}{" · "}{t("profileLine", { name: profileName(activeProfile) })}{/if}</p>
        {#if selected}<p class="fullpath" title={selected.modsFolder}><bdi>{selected.modsFolder}</bdi></p>{/if}
      </div>
      <div class="actions">
        <input class="search" placeholder={t("search")} bind:value={query} />
        <div class="seg" role="group" aria-label={t("view")}>
          <button class:on={view === "list"} title={t("list")} onclick={() => setView("list")}>☰</button>
          <button class:on={view === "tiles"} title={t("tiles")} onclick={() => setView("tiles")}>▦</button>
        </div>
        {#if inTauri && selected}
          <button class="ghost icon" title={t("openModsFolder")} onclick={() => selected && openFolder(selected.modsFolder).catch((e) => fail(e))}>📂</button>
        {/if}
        <button class="ghost" class:active-btn={selecting} title={t("selectMany")} onclick={() => (selecting ? stopSelecting() : (selecting = true))}>
          {selecting ? t("stopSelect") : t("select")}
        </button>
        <button class="ghost" title={t("backupTitle")} onclick={() => (showBackup = true)}>{t("backup")}</button>
        <button class="ghost" title={t("checkUpdatesTitle")} disabled={checkingUpdates} onclick={runUpdateCheck}>
          {checkingUpdates ? t("checking") : t("checkUpdates")}
        </button>
        <button class="ghost icon" title={t("reload")} onclick={refresh}>↻</button>
      </div>
    </header>
    {/if}

    {#if !inTauri}<p class="banner demo">{t("demo")}</p>{/if}
    {#if running}<p class="banner run">{t("running")}</p>{/if}

    <nav class="tabs">
      <button class:on={tab === "mods"} onclick={() => (tab = "mods")}>{t("allMods")}</button>
      <button class:on={tab === "conflicts"} onclick={() => (tab = "conflicts")}>
        {t("conflictsProblems")}
        {#if checkingConflicts}<span class="count">…</span>{:else if issueCount}<span class="count bad">{issueCount}</span>{/if}
      </button>
      <button class:on={tab === "index"} onclick={openIndex}>{t("idxTab")}</button>
    </nav>

    {#snippet toggleBtn(m: ModInfo)}
      <button
        class="switch"
        class:on={m.active !== false}
        disabled={running || busy === m.path}
        title={m.active === false ? t("activate") : t("deactivate")}
        aria-label={m.active === false ? t("activate") : t("deactivate")}
        onclick={() => toggle(m)}
      ><span></span></button>
    {/snippet}

    {#snippet nameBlock(m: ModInfo)}
      <span class="name-wrap">
        {#if renaming === m.path}
          <!-- svelte-ignore a11y_autofocus -->
          <input
            class="rename"
            bind:value={renameValue}
            autofocus
            onblur={() => commitRename(m)}
            onkeydown={(e) => {
              if (e.key === "Enter") commitRename(m);
              if (e.key === "Escape") renaming = null;
            }}
          />
        {:else}
          <span class="name" ondblclick={() => startRename(m)} role="textbox" tabindex="-1" title={t("renameHint")}>
            <span class="ellipsis">{displayName(m)}</span>
            {#if problemFiles.has(m.fileName)}
              <button class="conflict-tag problem" onclick={() => (tab = "conflicts")} title={problems.filter((p) => p.fileName === m.fileName).map(problemText).join("\n")}>{t("problemTag")}</button>
            {/if}
            {#if conflictNames.has(m.name)}
              <button class="conflict-tag" onclick={() => (tab = "conflicts")} title={t("conflictWith")}>{t("conflictTag")}</button>
            {/if}
            {#if updates[m.fileName]}
              <button class="update-tag" disabled={updating !== null || running} onclick={() => doUpdate(m)} title={t("installNew")}>
                {updating === m.fileName ? t("loading") : t("update")}
              </button>
            {/if}
          </span>
          {#if aliases[m.fileName]}<span class="orig">{m.fileName}</span>{/if}
          {#if details[m.path]}
            {@const d = details[m.path]}
            <button class="info-line" title={t("details")} onclick={() => (detailFor = m)}>
              <span class="badge cat">{catLabel(catOf(m))}</span>
              {#if d.status}{@render statusBadge(d.status)}{/if}
              <span class="ellipsis">{infoLine(m)}</span>
            </button>
          {/if}
        {/if}
      </span>
    {/snippet}

    {#snippet statusBadge(s: string)}
      <span class="badge status" class:old={s === "Outdated"} title={t("statusTitle")}>{s}</span>
    {/snippet}

    {#snippet nothing()}
      {#if mods.length}
        {t("noMatch")} <button class="link" onclick={resetFilters}>{t("resetFilter")}</button>
      {:else}
        {t("noMods")}
      {/if}
    {/snippet}

    {#snippet sourceBadge(m: ModInfo)}
      {#if meta[m.fileName]}
        {@const mm = meta[m.fileName]}
        <button class="badge origin {mm.origin}" title={mm.pageUrl ? t("openPage") : ""} disabled={!mm.pageUrl}
          onclick={() => mm.pageUrl && store(mm.pageUrl)}>{originLabel(mm.origin)} ↗</button>
      {:else}
        <span class="badge {m.source}">{sourceLabel(m.source)}</span>
      {/if}
    {/snippet}

    {#snippet menu(m: ModInfo)}
      <button class="ghost icon del menu-btn" class:open={menuMod?.path === m.path} title={t("more")} aria-haspopup="menu" onclick={(e) => openMenu(e, m)}>⋯</button>
    {/snippet}

    {#snippet pick(m: ModInfo)}
      <input class="pick" type="checkbox" checked={picked.has(m.path)} onchange={() => togglePick(m)} onclick={(e) => e.stopPropagation()} aria-label={t("select")} />
    {/snippet}

    {#if tab === "mods"}
      {#if mods.length}
        <div class="filters">
          <div class="chips" role="group" aria-label={t("catFilter")}>
            <button class="chip" class:on={!catFilter} aria-pressed={!catFilter} onclick={() => (catPick = "")}>{t("catAll")} <span class="count">{mods.length}</span></button>
            {#each modCats as c (c)}
              <button class="chip" class:on={catFilter === c} aria-pressed={catFilter === c} onclick={() => (catPick = catFilter === c ? "" : c)}>{catLabel(c)} <span class="count">{catCounts[c]}</span></button>
            {/each}
          </div>
          <div class="filter-opts">
          {#if modStatuses.length}
            <select class="set-select" aria-label={t("statusFilter")} title={t("statusFilter")} value={statusFilter} onchange={(e) => (statusPick = e.currentTarget.value)}>
              <option value="">{t("statusAll")}</option>
              {#each modStatuses as s (s)}<option value={s}>{s}</option>{/each}
              <option value="none">{t("statusNone")}</option>
            </select>
          {/if}
          <label class="sort-by"><span class="muted small">{t("sortBy")}</span>
            <select class="set-select" value={modSort} onchange={(e) => setSort(e.currentTarget.value as ModSort)}>
              {#each Object.entries(SORTS) as [s, label] (s)}<option value={s}>{t(label)}</option>{/each}
            </select>
          </label>
          </div>
        </div>
      {/if}
      {#if view === "list"}
        <ul class="list" onwheel={closeMenu} use:listGlassAction={{ theme: theme(), mode: listGlass() }}>
          {#each filtered as m, i (m.path)}
            {#if groupStart(i)}<li class="section group-head">{catLabel(catOf(m))}</li>{/if}
            <li class="row" class:off={m.active === false} class:selecting class:picked={picked.has(m.path)}>
              {#if selecting}{@render pick(m)}{/if}
              {@render toggleBtn(m)}
              {@render nameBlock(m)}
              {@render sourceBadge(m)}
              <span class="size">{size(m.sizeBytes)}</span>
              {@render menu(m)}
            </li>
          {:else}
            {#if !loading}<li class="empty muted">{@render nothing()}</li>{/if}
          {/each}
        </ul>
      {:else}
        <div class="list" onwheel={closeMenu} use:listGlassAction={{ theme: theme(), mode: listGlass() }}>
          <div class="tiles">
            {#each filtered as m, i (m.path)}
              {@const img = imageFor(m)}
              {#if groupStart(i)}<p class="section group-head">{catLabel(catOf(m))}</p>{/if}
              <div class="tile" class:off={m.active === false} class:picked={picked.has(m.path)}>
                <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
                <div class="thumb" onclick={() => selecting && togglePick(m)}>
                  {#if selecting}<div class="pick-corner">{@render pick(m)}</div>{/if}
                  {#if img}
                    <img src={img} alt="" loading="lazy" onerror={() => imgError(m)} />
                  {:else}
                    <div class="placeholder">{displayName(m).slice(0, 2).toUpperCase()}</div>
                  {/if}
                  <div class="thumb-badge">{@render sourceBadge(m)}</div>
                </div>
                <div class="tile-body">
                  {@render nameBlock(m)}
                  <div class="tile-foot">
                    {@render toggleBtn(m)}
                    <span class="size">{size(m.sizeBytes)}</span>
                    {@render menu(m)}
                  </div>
                </div>
              </div>
            {:else}
              {#if !loading}<div class="empty muted">{@render nothing()}</div>{/if}
            {/each}
          </div>
        </div>
      {/if}
    {:else if tab === "index"}
      {#if !idxOk || idxInfo}
        <div class="idx-intro">
          <div class="idx-intro-text">
          <h3>{t("idxIntroTitle")}</h3>
          <p>{t("idxIntro", { host: INDEX_HOST })}</p>
          <div class="idx-author">
            <span class="idx-avatar" aria-hidden="true">N</span>
            <span class="idx-author-text"><b>Neon</b><span class="muted small">{t("idxAuthorSub")}</span></span>
            <button class="ghost small-btn" onclick={() => openIndexLink("author").catch(fail)}>GitHub ↗</button>
            <button class="ghost small-btn" onclick={() => openIndexLink("project").catch(fail)}>{t("idxAuthorProject")} ↗</button>
          </div>
          <h3>{t("idxIntroLimitTitle")}</h3>
          <p>{t("idxIntroLimit")}{#if idxKey?.shared}{" "}{t("idxIntroShared")}{/if}</p>
          <p>{t("idxIntroKey")}</p>
          </div>
          <div class="idx-intro-actions">
            <button class="primary" onclick={acceptIndex}>{t("idxIntroOk")}</button>
            <button class="ghost" onclick={openKeySettings}>{t("idxIntroKeyBtn")}</button>
          </div>
        </div>
      {:else}
        <div class="list idx-list" class:stale={idxLoading} bind:this={idxList} use:listGlassAction={{ theme: theme(), mode: listGlass() }}>
          {#if idxError}
            <div class="empty">
              <p>{idxError}</p>
              <p class="muted">{t("idxFallback")}</p>
              <button class="ghost" onclick={() => loadIndex(idxSent.page, idxSent.query)}>{t("idxRetry")}</button>
            </div>
          {:else if !idxPage}
            <p class="empty muted">{t("loading")}</p>
          {:else}
            <div class="tiles">
              {#each idxPage.mods as m (m.id)}
                <div class="tile">
                  <button class="thumb idx-thumb" onclick={() => showIndexMod(m)} aria-label={m.title}>
                    {#if m.imageUrl && !idxBroken.has(m.imageUrl)}
                      <img src={m.imageUrl} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={() => m.imageUrl && idxBroken.add(m.imageUrl)} />
                    {:else}
                      <span class="placeholder">{m.title.slice(0, 2).toUpperCase()}</span>
                    {/if}
                    <span class="thumb-badge"><span class="badge">{catLabel(m.category)}</span></span>
                  </button>
                  <div class="tile-body">
                    <button class="idx-name" title={m.title} onclick={() => showIndexMod(m)}>
                      <span class="ellipsis">{m.title}</span>
                      <span class="muted small ellipsis">{t("idxBy", { name: m.author })}</span>
                    </button>
                    <div class="tile-foot">
                      {#if idxInstalled.has(m.id)}
                        <span class="badge on-badge">✓ {t("idxInstalled")}</span>
                      {:else}
                        <button class="ghost small-btn" disabled={idxBusy.has(m.id)} onclick={() => installIndexMod(m)}>{idxBusy.has(m.id) ? t("dlBusy") : t("idxInstall")}</button>
                      {/if}
                      <span class="size" title={t("idxDownloads", { n: m.downloads.toLocaleString(lang()) })}>⬇ {m.downloads.toLocaleString(lang())}</span>
                    </div>
                  </div>
                </div>
              {:else}
                <p class="empty muted">{t("idxNone")}</p>
              {/each}
            </div>
          {/if}
        </div>
        <div class="idx-foot">
          <span class="muted small">{t("idxNote")} <button class="link" onclick={() => (idxInfo = true)}>{t("idxIntroShow")}</button></span>
          {#if idxPage && !idxError && idxPages > 1}
            <span class="idx-pager">
              <button class="ghost small-btn" disabled={idxLoading || idxPage.page <= 1} onclick={() => idxPage && loadIndex(idxPage.page - 1, idxSent.query)}>{t("idxPrev")}</button>
              <span class="small">{t("idxPage", { p: idxPage.page, n: idxPages })}</span>
              <button class="ghost small-btn" disabled={idxLoading || idxPage.page >= idxPages} onclick={() => idxPage && loadIndex(idxPage.page + 1, idxSent.query)}>{t("idxNext")}</button>
            </span>
          {/if}
        </div>
      {/if}
    {:else}
      <div class="list" use:listGlassAction={{ theme: theme(), mode: listGlass() }}>
        {#if checkingConflicts}
          <p class="empty muted">{t("scanning")}</p>
        {:else if issueCount === 0 && !showIgnored}
          <p class="empty muted">{t("noIssues")}</p>
        {:else}
          {#if shownProblems.length}
            <p class="section issues-head">{t("problemsHeading")}</p>
            {#each shownProblems as p (p.key)}
              {@const ig = ignored.includes(p.key)}
              <div class="row problem-row" class:ignored={ig}>
                <span class="ic" class:danger-ic={p.kind === "executables" || p.kind === "unsafe_zip"}>{p.kind === "lua_suspicious" ? "ℹ" : p.kind === "executables" || p.kind === "unsafe_zip" ? "⛔" : "⚠"}</span>
                <span class="txt">
                  <span class="name">{problemTitle(p)}</span>
                  <span class="msg">{problemText(p)}</span>
                </span>
                <button class="ghost small-btn" onclick={() => toggleIgnore(p.key, !ig)}>{ig ? t("unignore") : t("ignore")}</button>
              </div>
            {/each}
          {/if}
          {#if shownConflicts.length}
            <p class="section issues-head">{t("conflictsHeading")}</p>
            <p class="muted hint">{t("conflictHint")}</p>
            {#each shownConflicts as c (conflictKey(c))}
              {@const ig = ignored.includes(conflictKey(c))}
              <details class="row conflict" class:ignored={ig}>
                <summary>
                  <span class="name">{c.modA} <span class="vs">↔</span> {c.modB}</span>
                  <span class="count bad">{c.fileCount === 1 ? t("oneFile") : t("nFiles", { n: c.fileCount })}</span>
                  <button class="ghost small-btn" onclick={(e) => (e.preventDefault(), toggleIgnore(conflictKey(c), !ig))}>{ig ? t("unignore") : t("ignore")}</button>
                </summary>
                <ul class="files">
                  {#each c.files as f}<li>{f}</li>{/each}
                  {#if c.fileCount > c.files.length}<li class="muted">{t("andMore", { n: c.fileCount - c.files.length })}</li>{/if}
                </ul>
              </details>
            {/each}
          {/if}
        {/if}
        {#if !checkingConflicts && problems.some((p) => ["executables", "unsafe_zip", "lua_suspicious"].includes(p.kind))}
          <p class="muted small sec-note">{t("securityNote")}</p>
        {/if}
        {#if !checkingConflicts && ignoredCount}
          <button class="ghost show-ignored" onclick={() => (showIgnored = !showIgnored)}>{showIgnored ? t("hideIgnored") : t("showIgnored", { n: ignoredCount })}</button>
        {/if}
      </div>
    {/if}
    {#if selecting && tab === "mods"}
      <div class="glass bulk">
        <label class="check"><input type="checkbox" checked={filtered.length > 0 && filtered.every((m) => picked.has(m.path))} onchange={pickAll} /> {t("all")}</label>
        <span class="muted">{t("nSelected", { n: picked.size })}</span>
        <span class="spacer"></span>
        <button class="ghost" disabled={!picked.size || bulkBusy || running} onclick={() => bulkActive(true)}>{t("activate")}</button>
        <button class="ghost" disabled={!picked.size || bulkBusy || running} onclick={() => bulkActive(false)}>{t("deactivate")}</button>
        <button class="danger" disabled={!picked.size || bulkBusy || running} onclick={() => (confirmDelete = pickedMods)}>{t("delete")}</button>
      </div>
    {/if}
  </main>
</div>

{#if menuMod}
  {@const m = menuMod}
  <div class="glass menu" role="menu" style="right: {menuPos.right}px; {menuPos.top !== undefined ? `top: ${menuPos.top}px` : `bottom: ${menuPos.bottom}px`}">
    <button role="menuitem" onclick={() => menuAction((mod) => (detailFor = mod))}>{t("details")}</button>
    <button role="menuitem" onclick={() => menuAction((mod) => startRename(mod))}>{t("rename")}</button>
    {#if aliases[m.fileName]}
      <button role="menuitem" onclick={() => menuAction((mod) => { renameValue = ""; renaming = mod.path; commitRename(mod); })}>{t("resetName")}</button>
    {/if}
    {#if inTauri}
      <button role="menuitem" onclick={() => menuAction((mod) => revealMod(mod.path).catch((e) => fail(e)))}>{t("reveal")}</button>
    {/if}
    {#if installs.length > 1}
      <button role="menuitem" onclick={() => menuAction((mod) => (copySource = mod))}>{t("copyTo")}</button>
    {/if}
    {#if inTauri && m.fileName.toLowerCase().endsWith(".zip")}
      <button role="menuitem" onclick={() => menuAction((mod) => virusTotal(mod.path).catch(fail))}>{t("vtCheck")}</button>
    {/if}
    {#if profiles && modRel(m)}
      <button role="menuitem" onclick={() => menuAction((mod) => (profileFor = mod))}>{t("inProfiles")}</button>
    {/if}
    <button role="menuitem" onclick={() => menuAction((mod) => { selecting = true; picked.add(mod.path); })}>{t("select")}</button>
    <button role="menuitem" class="danger-item" disabled={running} onclick={() => menuAction((mod) => (confirmDelete = [mod]))}>{t("delete")}</button>
  </div>
{/if}

{#if confirmDelete}
  <div class="modal-bg" role="presentation" onclick={() => (confirmDelete = null)}>
    <div class="glass modal" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (confirmDelete = null)}>
      {#if confirmDelete.length === 1}
        <h3>{t("deleteOne", { name: displayName(confirmDelete[0]) })}</h3>
        <p class="muted">{t("deleteOneHint")}</p>
      {:else}
        <h3>{t("deleteMany", { n: confirmDelete.length })}</h3>
        <ul class="del-list">
          {#each confirmDelete.slice(0, 8) as d}<li>{displayName(d)}</li>{/each}
          {#if confirmDelete.length > 8}<li class="muted">{t("andMore", { n: confirmDelete.length - 8 })}</li>{/if}
        </ul>
        <p class="muted">{t("deleteManyHint")}</p>
      {/if}
      <div class="modal-actions">
        <button class="ghost" onclick={() => (confirmDelete = null)}>{t("cancel")}</button>
        <button class="danger" onclick={doDelete}>{t("delete")}</button>
      </div>
    </div>
  </div>
{/if}

{#if detailFor}
  {@const m = detailFor}
  {@const d = details[m.path]}
  {@const img = imageFor(m)}
  <div class="modal-bg" role="presentation" onclick={() => (detailFor = null)}>
    <div class="glass modal wide" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (detailFor = null)}>
      <h3>{d?.title ?? displayName(m)}</h3>
      {#if d?.tagLine}<p class="muted">{d.tagLine}</p>{/if}
      {#if img}<img class="detail-img" src={img} alt="" onerror={() => imgError(m)} />{/if}
      <dl class="facts">
        {#if d}
          <dt>{t("dCategory")}</dt>
          <dd>{catLabel(catOf(m))}{#if d.categoryGuessed}{" "}<span class="muted small">({t("dGuessed")})</span>{/if}</dd>
          <dt>{t("dStatus")}</dt>
          <dd>{d.status ?? (d.fromRepo ? t("dStatusNone") : t("dStatusUnknown"))}</dd>
          {#if d.version}<dt>{t("dVersion")}</dt><dd>{d.version}</dd>{/if}
          {#if d.author}<dt>{t("dAuthor")}</dt><dd>{d.author}</dd>{/if}
          {#if d.lastUpdate}<dt>{t("dUpdated")}</dt><dd>{unixDay(d.lastUpdate)}</dd>{/if}
          {#if d.firstRelease}<dt>{t("dReleased")}</dt><dd>{unixDay(d.firstRelease)}</dd>{/if}
          {#if d.rating !== null}<dt>{t("dRating")}</dt><dd>★ {t("dRatingValue", { r: d.rating.toLocaleString(lang(), { maximumFractionDigits: 1 }), n: d.ratingCount })}</dd>{/if}
          {#if d.vehicles.length}<dt>{t("dVehicles")}</dt><dd>{#each d.vehicles as v, i (i)}<div>{vehicleText(v)}</div>{/each}</dd>{/if}
          {#if d.maps.length}<dt>{t("dMaps")}</dt><dd>{#each d.maps as x, i (i)}<div>{x}</div>{/each}</dd>{/if}
          {#if d.configs}<dt>{t("dConfigs")}</dt><dd>{d.configs}</dd>{/if}
        {/if}
        <dt>{t("dSize")}</dt><dd>{size(m.sizeBytes)}</dd>
        <dt>{t("dFile")}</dt><dd class="file">{m.fileName}</dd>
      </dl>
      <p class="muted small">{!d ? t("dUnreadable") : d.fromRepo ? t("dSource") : t("dNoRepo")}</p>
      <div class="modal-actions">
        <button class="ghost" onclick={() => (detailFor = null)}>{t("close")}</button>
        {#if d?.resourceId}<button class="primary" onclick={() => store(`https://www.beamng.com/resources/${d.resourceId}/`)}>{t("idxOpenPage")}</button>{/if}
      </div>
    </div>
  </div>
{/if}

{#if idxMod}
  {@const m = idxMod}
  {@const d = idxDetail}
  <div class="modal-bg" role="presentation" onclick={() => (idxMod = null)}>
    <div class="glass modal wide" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (idxMod = null)}>
      <h3>{m.title}</h3>
      <p class="muted">{t("idxBy", { name: m.author })} · {catLabel(m.category)} · {t("idxDownloads", { n: m.downloads.toLocaleString(lang()) })}</p>
      {#if idxDetailError}
        <p class="warn">{idxDetailError}</p>
      {:else if !d}
        <p class="muted">{t("loading")}</p>
      {:else}
        <p class="muted">
          {[
            d.version && t("idxVersion", { v: d.version }),
            d.lastUpdate && t("idxUpdated", { d: day(d.lastUpdate) }),
            d.firstRelease && t("idxReleased", { d: day(d.firstRelease) }),
          ].filter(Boolean).join(" · ")}
        </p>
        {#if d.rating !== null}<p class="muted">★ {t("idxRating", { r: d.rating.toLocaleString(lang(), { maximumFractionDigits: 1 }), n: d.ratingCount })}</p>{/if}
        {#if d.screenshots.some((s) => !idxBroken.has(s))}
          <div class="idx-shots">
            {#each d.screenshots.filter((s) => !idxBroken.has(s)) as s (s)}
              <img src={s} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={() => idxBroken.add(s)} />
            {/each}
          </div>
        {/if}
        {#if d.tags.length}<p class="idx-tags">{#each d.tags as tag, i (i)}<span class="badge">{tag}</span>{/each}</p>{/if}
        {#if d.repoId && mods.some((x) => x.repoId?.toUpperCase() === d.repoId?.toUpperCase())}<p class="warn">{t("idxSubscribed")}</p>{/if}
      {/if}
      <p class="muted small">{t("idxNoDescription")}</p>
      <div class="modal-actions">
        <button class="ghost" onclick={() => (idxMod = null)}>{t("close")}</button>
        <button class="ghost" onclick={() => store(`https://www.beamng.com/resources/${m.id}/`)}>{t("idxOpenPage")}</button>
        <button class="primary" disabled={idxBusy.has(m.id)} onclick={() => installIndexMod(m)}>
          {idxBusy.has(m.id) ? t("dlBusy") : idxInstalled.has(m.id) ? t("idxAgain") : t("idxInstall")}
        </button>
      </div>
    </div>
  </div>
{/if}

{#if copySource}
  <div class="modal-bg" role="presentation" onclick={() => (copySource = null)}>
    <div class="glass modal" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (copySource = null)}>
      <h3>{t("copyTitle", { name: displayName(copySource) })}</h3>
      <p class="muted">{t("copyHint")}</p>
      <div class="choice">
        {#each installs.filter((i) => i !== selected) as gi}
          <button class="store-btn" onclick={() => doCopy(gi)}>
            <span class="kind">{label(gi)}</span><span class="path">{gi.modsFolder}</span>
          </button>
        {/each}
      </div>
      <div class="modal-actions"><button class="ghost" onclick={() => (copySource = null)}>{t("cancel")}</button></div>
    </div>
  </div>
{/if}

{#if showBackup}
  <div class="modal-bg" role="presentation" onclick={() => !backupBusy && (showBackup = false)}>
    <div class="glass modal" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && !backupBusy && (showBackup = false)}>
      <h3>{t("backup")}</h3>
      <p class="muted">{t("backupHint", { name: selected ? label(selected) : "" })}</p>
      {#if progress}
        <div class="bar"><div style="width: {progress.total ? (100 * progress.done) / progress.total : 0}%"></div></div>
        <p class="muted small">{t("progressOf", { label: progress.label, done: size(progress.done), total: size(progress.total) })}</p>
      {/if}
      <div class="modal-actions">
        <button class="ghost" disabled={backupBusy} onclick={() => (showBackup = false)}>{t("close")}</button>
        <button class="ghost" disabled={backupBusy || running} title={running ? t("closeGameFirst") : ""} onclick={() => runBackup("import")}>{t("import")}</button>
        <button class="primary" disabled={backupBusy} onclick={() => runBackup("export")}>{t("export")}</button>
      </div>
    </div>
  </div>
{/if}

{#if showWeb}
  <div class="modal-bg" role="presentation" onclick={() => (showWeb = false)}>
    <div class="glass modal" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (showWeb = false)}>
      <h3>{t("webTitle")}</h3>
      <p class="muted">{t("webHint")}</p>
      <form class="url-row" onsubmit={(e) => (e.preventDefault(), goWeb(webUrl))}>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="search url" placeholder={t("webPlaceholder")} bind:value={webUrl} autofocus spellcheck="false" />
        <button type="button" class="ghost" disabled={!webUrl.trim()} onclick={saveWebBookmark}>{t("addBookmark")}</button>
      </form>
      <p class="section spaced">{t("bookmarks")}</p>
      {#if bookmarks.length}
        <div class="choice marks">
          {#each bookmarks as b (b.url)}
            <div class="install-wrap">
              <button class="store-btn" onclick={() => goWeb(b.url)} title={b.url}>
                <span class="kind">{b.title}</span><span class="path">{b.url}</span>
              </button>
              <button class="x" title={t("remove")} onclick={() => dropBookmark(b)}>×</button>
            </div>
          {/each}
        </div>
      {:else}
        <p class="muted small">{t("noBookmarks")}</p>
      {/if}
      <div class="modal-actions">
        <button class="ghost" onclick={() => (showWeb = false)}>{t("cancel")}</button>
        <button class="primary" disabled={!webUrl.trim()} onclick={() => goWeb(webUrl)}>{t("open")}</button>
      </div>
    </div>
  </div>
{/if}

{#if showDownloads}
  <div class="modal-bg" role="presentation" onclick={() => (showDownloads = false)}>
    <div class="glass modal" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (showDownloads = false)}>
      <h3>{t("downloads")}</h3>
      <p class="muted small">{t("dlHint")}</p>
      {#if downloads.length}
        <ul class="dl-list">
          {#each [...downloads].reverse() as d (d.id)}
            <li class={d.status}>
              <span class="ic">{d.status === "ok" ? "✓" : d.status === "error" ? "✕" : d.status === "blocked" ? "⛔" : "…"}</span>
              <span class="txt">
                <span class="nm" title={d.name}>{d.name}</span>
                <span class="msg">{d.status === "running" ? t("dlBusy") : d.status === "blocked" ? t("dlBlocked") : d.message}</span>
              </span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted">{t("dlEmpty")}</p>
      {/if}
      <div class="modal-actions">
        <button class="ghost" disabled={!downloads.some((d) => d.status !== "running")} onclick={() => clearDownloads().then(loadDownloads)}>{t("clearList")}</button>
        <button class="primary" onclick={() => (showDownloads = false)}>{t("close")}</button>
      </div>
    </div>
  </div>
{/if}

{#if showProfiles && profiles}
  <div class="modal-bg" role="presentation" onclick={() => !profileBusy && (showProfiles = false)}>
    <div class="glass modal wide" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && !profileBusy && (showProfiles = false)}>
      <h3>{t("profilesTitle")}{#if selected}{" · "}{label(selected)}{/if}</h3>
      <p class="muted small">{t("profilesHint")}</p>
      <div class="choice">
        {#each profiles.profiles as p (p.id)}
          {@const isActive = p.id === profiles.active}
          <div class="prof" class:on={isActive}>
            {#if renamingProfile === p.id}
              <!-- svelte-ignore a11y_autofocus -->
              <input class="rename" bind:value={profileRename} autofocus
                onkeydown={(e) => { if (e.key === "Enter") doRenameProfile(p); if (e.key === "Escape") renamingProfile = null; }}
                onblur={() => doRenameProfile(p)} />
            {:else}
              <span class="pname">{profileName(p)}{#if isActive} <span class="badge on-badge">{t("active")}</span>{/if}</span>
            {/if}
            <span class="muted small">{t("nMods", { n: p.mods.length })}</span>
            <span class="spacer"></span>
            {#if !isActive}<button class="ghost small-btn" disabled={running || profileBusy} onclick={() => doSwitchProfile(p.id)}>{t("switchTo")}</button>{/if}
            <button class="ghost small-btn" disabled={profileBusy} onclick={() => ((renamingProfile = p.id), (profileRename = profileName(p)))}>{t("rename")}</button>
            {#if !isActive && p.id !== "main"}<button class="ghost small-btn danger-text" disabled={profileBusy} onclick={() => (deletingProfile = p)}>{t("delete")}</button>{/if}
          </div>
        {/each}
      </div>
      {#if deletingProfile}
        {@const n = exclusiveCount(deletingProfile)}
        <div class="confirm-box">
          <strong>{t("deleteProfileQ", { name: profileName(deletingProfile) })}</strong>
          <p class="muted small">{n ? t("deleteProfileHint", { n }) : t("deleteProfileHintNone")}</p>
          <div class="modal-actions">
            <button class="ghost" onclick={() => (deletingProfile = null)}>{t("cancel")}</button>
            <button class="danger" onclick={doDeleteProfile}>{t("delete")}</button>
          </div>
        </div>
      {/if}
      <p class="section spaced">{t("newProfile")}</p>
      <form class="new-prof" onsubmit={(e) => (e.preventDefault(), doCreateProfile())}>
        <input class="search url" placeholder={t("profileName")} bind:value={newName} />
        <label class="check"><input type="radio" name="start" checked={!newCopy} onchange={() => (newCopy = false)} /> {t("startEmpty")}</label>
        <label class="check"><input type="radio" name="start" checked={newCopy} onchange={() => (newCopy = true)} /> {t("startCopy")}</label>
        <label class="check"><input type="checkbox" bind:checked={newSwitch} /> {t("switchNow")}</label>
      </form>
      <div class="modal-actions">
        <button class="ghost" disabled={profileBusy} onclick={() => (showProfiles = false)}>{t("close")}</button>
        <button class="primary" disabled={!newName.trim() || profileBusy || (newSwitch && running)} onclick={doCreateProfile}>{t("create")}</button>
      </div>
    </div>
  </div>
{/if}

{#if profileFor && profiles}
  {@const rel = modRel(profileFor)}
  <div class="modal-bg" role="presentation" onclick={() => (profileFor = null)}>
    <div class="glass modal" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (profileFor = null)}>
      <h3>{t("modProfilesTitle", { name: displayName(profileFor) })}</h3>
      <p class="muted small">{t("modProfilesHint")}</p>
      <div class="choice">
        {#each profiles.profiles as p (p.id)}
          {@const member = p.id === profiles.active || (rel !== null && p.mods.includes(rel))}
          <label class="check prof-check">
            <input type="checkbox" checked={member} disabled={profileBusy || (p.id === profiles.active && running)}
              onchange={(e) => profileFor && toggleMembership(profileFor, p, (e.currentTarget as HTMLInputElement).checked)} />
            {profileName(p)}{#if p.id === profiles.active} <span class="badge on-badge">{t("active")}</span>{/if}
          </label>
        {/each}
      </div>
      <div class="modal-actions"><button class="primary" onclick={() => (profileFor = null)}>{t("close")}</button></div>
    </div>
  </div>
{/if}

{#if warn}
  <div class="modal-bg warn-bg" role="presentation">
    <div class="glass modal" class:warn-modal={!warn.source} role="alertdialog" aria-modal="true" tabindex="-1">
      {#if warn.source}
      <h3>{t("askTitle", { name: warn.name })}</h3>
      <p class="muted">{t("askText", { host: warn.source })}</p>
      <label class="check ask-never"><input type="checkbox" bind:checked={dontAsk} /> <span>{t("askNever")} <span class="muted small">{t("askNeverSub")}</span></span></label>
      <div class="modal-actions">
        <button class="ghost" disabled={warnBusy} onclick={() => decide(false)}>{t("warnDiscard")}</button>
        <button class="primary" disabled={warnBusy} onclick={() => decide(true)}>{t("askInstall")}</button>
      </div>
      {:else}
      <h3>⛔ {t("warnTitle", { name: warn.name })}</h3>
      <p class="muted">{t("warnText")}</p>
      <ul class="del-list exe-list">
        {#each warn.executables.slice(0, 10) as f}<li><code>{f}</code></li>{/each}
        {#if warn.executables.length > 10}<li class="muted">{t("andMore", { n: warn.executables.length - 10 })}</li>{/if}
      </ul>
      {#if warn.sha256}
        <p class="muted small">
          <button class="link" onclick={() => warn?.sha256 && virusTotalHash(warn.sha256).catch(fail)}>{t("vtCheck")}</button> · {t("vtHint")}
        </p>
      {/if}
      <div class="modal-actions">
        <button class="ghost danger-text" disabled={warnBusy} onclick={() => decide(true)}>{t("warnInstall")}</button>
        <button class="primary" disabled={warnBusy} onclick={() => decide(false)}>{t("warnDiscard")}</button>
      </div>
      {/if}
    </div>
  </div>
{/if}

{#if showSettings}
  <div class="modal-bg" role="presentation" onclick={() => (showSettings = false)}>
    <div class="glass modal wide" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (showSettings = false)}>
      <h3>{t("settings")}</h3>
      <div class="set-row">
        <div class="set-label">
          <span>{t("language")}</span>
          <span class="muted small">{t("languageSub")}</span>
        </div>
        <select class="set-select" value={getPref()} onchange={(e) => setPref((e.currentTarget as HTMLSelectElement).value as LangPref)}>
          <option value="auto">{t("langAuto")}</option>
          <option value="de">Deutsch</option>
          <option value="en">English</option>
        </select>
      </div>
      <div class="set-block">
        <div class="set-label">
          <span>{t("design")} <span class="badge test-badge">{t("designTest")}</span></span>
          <span class="muted small">{t("designSub")}</span>
        </div>
        <div class="themes" role="radiogroup" aria-label={t("design")}>
          {#each THEMES as th (th)}
            <button class="theme-card" class:on={theme() === th} role="radio" aria-checked={theme() === th} onclick={() => setTheme(th as Theme)}>
              <span class="preview p-{th}"><span class="pv-panel"></span><span class="pv-panel big"></span></span>
              <span class="kind">{t(`theme_${th}` as "theme_frost")}</span>
              <span class="path wrap">{t(`theme_${th}Sub` as "theme_frostSub")}</span>
            </button>
          {/each}
        </div>
      </div>
      {#if theme() !== "frost"}
        <div class="set-block">
          <div class="set-label">
            <span>{t("listGlass")} <span class="badge test-badge">{t("designTest")}</span></span>
            <span class="muted small">{t("listGlassSub")}</span>
          </div>
          <div class="choice">
            {#each ["fake", "webgl"] as m (m)}
              <label class="check">
                <input type="radio" name="listglass" checked={listGlass() === m} onchange={() => setListGlass(m as ListGlass)} />
                <span><b>{t(`lg_${m}` as "lg_fake")}</b> <span class="muted small">{t(`lg_${m}Sub` as "lg_fakeSub")}</span></span>
              </label>
            {/each}
            {#if listGlass() === "webgl" && webglState() === "failed"}<p class="warn small">{t("lg_failed")}</p>{/if}
          </div>
        </div>
      {/if}
      <label class="set-row">
        <span class="set-label">
          <span>{t("askSites")}</span>
          <span class="muted small">{t("askSitesSub")}</span>
        </span>
        <span class="check"><input type="checkbox" checked={askSites} onchange={toggleAskSites} /></span>
      </label>
      <div class="set-block" bind:this={keyBlock}>
        <div class="set-label">
          <span>{t("idxKey")}</span>
          <span class="muted small">{t("idxKeySub")}{#if idxKey?.shared}{" "}{t("idxKeyShared")}{/if}</span>
        </div>
        {#if idxKey?.own}
          <div class="key-row">
            <span class="small" class:warn={idxKey.ownRejected}>{idxKey.ownRejected ? "⚠ " + t("idxKeyRejected", { k: idxKey.own }) : "✓ " + t("idxKeySet", { k: idxKey.own })}</span>
            <button class="ghost small-btn" disabled={idxKeyBusy} onclick={() => saveIndexKey(null)}>{t("remove")}</button>
          </div>
        {/if}
        {#if !idxKey?.own || idxKey.ownRejected}
          <form class="key-row" onsubmit={(e) => (e.preventDefault(), saveIndexKey(idxKeyInput))}>
            <input class="search url" type="password" autocomplete="off" spellcheck="false" placeholder={t("idxKeyPlaceholder")} aria-label={t("idxKey")} bind:value={idxKeyInput} />
            <button class="ghost" disabled={idxKeyBusy || !idxKeyInput.trim()}>{idxKeyBusy ? t("idxKeyChecking") : t("idxKeySave")}</button>
            <button type="button" class="ghost" onclick={() => openIndexLink("keys").catch(fail)}>{t("idxKeyGet")} ↗</button>
          </form>
        {/if}
        {#if idxKeyError}<p class="warn small">{idxKeyError}</p>{/if}
      </div>
      <div class="set-row">
        <div class="set-label">
          <span>{t("cleanup")}</span>
          <span class="muted small">{t("cleanupSub")}</span>
        </div>
        <button class="ghost" disabled={!installs.length} onclick={openCleanup}>{t("cleanupOpen")}</button>
      </div>
      <div class="modal-actions">
        <button class="ghost" onclick={() => (showSettings = false)}>{t("close")}</button>
      </div>
    </div>
  </div>
{/if}

{#if showCleanup}
  <div class="modal-bg" role="presentation" onclick={() => !cleanBusy && (showCleanup = false)}>
    <div class="glass modal wide" role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && !cleanBusy && (showCleanup = false)}>
      {#if cleanStep === "pick"}
        <h3>{t("cleanup")}</h3>
        <p class="muted small">{t("cleanupIntro")}</p>
        {#if installs.length > 1}
          <div class="clean-scope">
            <span class="muted small">{t("cleanupScope")}</span>
            <div class="seg">
              <button class:on={cleanScope === "all"} disabled={cleanLoading} onclick={() => ((cleanScope = "all"), loadCleanup())}>{t("cleanupAll")}</button>
              {#each installs as gi (gi.userFolder)}
                <button class:on={cleanScope === gi.userFolder} disabled={cleanLoading} onclick={() => ((cleanScope = gi.userFolder), loadCleanup())}>{installName(gi)}</button>
              {/each}
            </div>
          </div>
        {/if}
        {#if cleanLoading}
          <p class="muted">{t("cleanupScanning")}</p>
        {:else if !cleanGroups.length}
          <p class="muted">{t("cleanupNothing")}</p>
        {:else}
          {#each cleanGroups as g (g.uf)}
            {#if cleanFolders.length > 1}<p class="section clean-head">{installName(g.gi)}</p>{/if}
            <div class="clean-list">
              {#each g.items as it (it.id)}
                <label class="clean-item" class:clean-danger={it.category === "mods" || it.category === "profilePool"} title={it.paths.join("\n")}>
                  <input type="checkbox" checked={cleanChecked.has(it.id)} onchange={() => toggleClean(it.id)} />
                  <span class="clean-text">
                    <b>{t(`cat_${it.category}` as "cat_cache")}</b>
                    {#if it.category !== "mods" && it.category !== "shaderCache"}<span class="badge">{it.label}</span>{/if}
                    <span class="muted small clean-sub">{t(`cat_${it.category}Sub` as "cat_cacheSub")} · {t("cleanupFiles", { n: it.files.toLocaleString(lang()) })}</span>
                  </span>
                  <span class="size">{size(it.sizeBytes)}</span>
                </label>
              {/each}
            </div>
          {/each}
          <label class="check clean-trash"><input type="checkbox" bind:checked={cleanTrash} /> <span class="small">{t("cleanupTrash")}</span></label>
        {/if}
        <div class="modal-actions clean-actions">
          <span class="muted small clean-total">{t("cleanupSelected", { n: cleanSel.length, size: size(cleanSize) })}</span>
          <button class="ghost" onclick={() => (showCleanup = false)}>{t("cancel")}</button>
          <button class="danger" disabled={cleanLoading || !cleanSel.length} onclick={() => (cleanStep = "confirm")}>{t("cleanupNext")}</button>
        </div>
      {:else}
        <h3>{t("cleanupConfirmTitle", { n: cleanSel.length })}</h3>
        <ul class="del-list">
          {#each cleanSel as it (it.id)}<li>{t(`cat_${it.category}` as "cat_cache")}{it.category !== "mods" && it.category !== "shaderCache" ? ` (${it.label})` : ""}{cleanFolders.length > 1 ? ` · ${installName(installs.find((i) => i.userFolder === it.userFolder))}` : ""} · {size(it.sizeBytes)}</li>{/each}
        </ul>
        <p class:warn-text={!cleanTrash}>{cleanTrash ? t("cleanupConfirmTrash", { size: size(cleanSize) }) : t("cleanupConfirmFinal", { size: size(cleanSize) })}</p>
        {#if cleanSel.some((i) => i.category === "mods")}<p class="warn-text">⚠ {t("cleanupModsWarn")}</p>{/if}
        {#if cleanSel.some((i) => i.category === "profilePool")}<p class="warn-text">⚠ {t("cleanupPoolWarn")}</p>{/if}
        {#if running}<p class="warn-text">{t("cleanupRunning")}</p>{/if}
        <div class="modal-actions">
          <button class="ghost" disabled={cleanBusy} onclick={() => (cleanStep = "pick")}>{t("cleanupBack")}</button>
          <button class="danger" disabled={cleanBusy || running} onclick={doCleanup}>{cleanBusy ? t("cleanupBusy") : t("cleanupDo")}</button>
        </div>
      {/if}
    </div>
  </div>
{/if}

{#if toast}<div class="glass toast">{toast}</div>{/if}

<style>
  :global(:root) {
    font-family: "Inter", system-ui, -apple-system, "Segoe UI", sans-serif;
    color: #f4f6fb;
    background: #0d1020;
    --glass: rgba(255, 255, 255, 0.08);
    --glass-strong: rgba(255, 255, 255, 0.14);
    --edge: rgba(255, 255, 255, 0.22);
    --muted: rgba(244, 246, 251, 0.6);
    --accent: #7cc4ff;
    --good: #4ee6a5;
    --bad: #ff8a7a;
  }
  :global(body) { margin: 0; overflow: hidden; }
  button { font: inherit; color: inherit; }

  .backdrop { position: fixed; inset: 0; overflow: hidden; z-index: 0; background: radial-gradient(circle at 20% 10%, #1d2550, #0d1020 60%); }
  .blob { position: absolute; border-radius: 50%; filter: blur(70px); opacity: 0.55; }
  .blob.a { width: 420px; height: 420px; background: #ff7a59; top: -80px; right: 8%; }
  .blob.b { width: 520px; height: 520px; background: #4f7cff; bottom: -160px; left: -80px; }
  .blob.c { width: 300px; height: 300px; background: #2fd3a6; bottom: 10%; right: -60px; opacity: 0.35; }

  .shell { position: relative; z-index: 1; display: grid; grid-template-columns: 280px 1fr; gap: 16px; height: 100vh; padding: 16px; box-sizing: border-box; }

  .glass {
    background: linear-gradient(135deg, var(--glass-strong), var(--glass));
    backdrop-filter: blur(28px) saturate(170%);
    -webkit-backdrop-filter: blur(28px) saturate(170%);
    border: 1px solid var(--edge);
    border-radius: 22px;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.35), 0 20px 50px rgba(0, 0, 0, 0.35);
  }

  .sidebar { padding: 22px 16px; display: flex; flex-direction: column; gap: 8px; overflow-y: auto; }
  h1 { font-size: 1.25rem; margin: 0 6px 18px; font-weight: 700; letter-spacing: -0.02em; }
  h1 span { display: block; font-weight: 400; font-size: 0.85rem; color: var(--muted); }
  .section { text-transform: uppercase; font-size: 0.7rem; letter-spacing: 0.12em; color: var(--muted); margin: 0 6px; }

  .install-wrap { position: relative; }
  .install { all: unset; box-sizing: border-box; width: 100%; cursor: pointer; display: flex; flex-direction: column; gap: 2px; padding: 12px 14px; border-radius: 14px; border: 1px solid transparent; transition: background 0.2s, border-color 0.2s; }
  .install:hover { background: rgba(255, 255, 255, 0.07); }
  .install.active { background: rgba(255, 255, 255, 0.16); border-color: var(--edge); }
  .x { position: absolute; top: 8px; right: 8px; background: none; border: none; cursor: pointer; color: var(--muted); font-size: 1.1rem; }
  .kind { font-weight: 600; }
  .path { font-size: 0.75rem; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .warn { font-size: 0.72rem; color: #ffc46b; }

  .ghost { white-space: nowrap; background: rgba(255, 255, 255, 0.08); border: 1px solid var(--edge); border-radius: 999px; padding: 8px 14px; cursor: pointer; transition: background 0.2s; }
  .ghost:hover:not(:disabled) { background: rgba(255, 255, 255, 0.16); }
  .ghost.icon { padding: 6px 10px; line-height: 1; }
  button:disabled { opacity: 0.4; cursor: not-allowed; }
  .sidebar > .ghost { margin-top: 6px; }

  .content { padding: 22px; display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  header { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: flex-start; margin-bottom: 14px; gap: 12px 16px; }
  .title { min-width: 180px; flex: 1 1 180px; }
  .actions { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; justify-content: flex-end; }
  h2 { margin: 0; font-size: 1.6rem; letter-spacing: -0.02em; }
  .muted { color: var(--muted); margin: 2px 0 0; font-size: 0.85rem; }
  .fullpath { margin: 4px 0 0; font-size: 0.75rem; color: var(--muted); font-family: ui-monospace, monospace; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; direction: rtl; text-align: left; user-select: text; }
  .search { background: rgba(255, 255, 255, 0.1); border: 1px solid var(--edge); border-radius: 999px; padding: 9px 16px; color: inherit; font: inherit; width: 200px; outline: none; }
  .search::placeholder { color: var(--muted); }
  .search:focus { border-color: var(--accent); }

  .banner { margin: 0 0 12px; padding: 8px 14px; border-radius: 12px; font-size: 0.85rem; }
  .banner.demo { background: rgba(255, 196, 107, 0.18); color: #ffd99a; }
  .banner.run { background: rgba(255, 138, 122, 0.2); color: #ffc2b8; }

  .tabs { display: flex; gap: 6px; margin-bottom: 12px; padding: 4px; background: rgba(0, 0, 0, 0.18); border-radius: 999px; align-self: flex-start; }
  .tabs button { background: none; border: none; padding: 7px 16px; border-radius: 999px; cursor: pointer; color: var(--muted); display: flex; gap: 6px; align-items: center; }
  .tabs button.on { background: rgba(255, 255, 255, 0.16); color: inherit; box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.25); }
  .count { font-size: 0.72rem; padding: 1px 8px; border-radius: 999px; background: rgba(255, 255, 255, 0.15); }
  .count.bad { background: rgba(255, 138, 122, 0.28); color: #ffd0c8; }

  .list { list-style: none; margin: 0; padding: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; }
  .row { display: grid; grid-template-columns: 40px 1fr auto 80px 36px; align-items: center; gap: 14px; padding: 10px 12px 10px 16px; border-radius: 14px; background: rgba(255, 255, 255, 0.06); border: 1px solid rgba(255, 255, 255, 0.1); transition: opacity 0.2s; }
  .row.off .name, .row.off .size, .row.off .badge { opacity: 0.5; }
  .name { font-weight: 500; overflow: hidden; text-overflow: ellipsis; display: flex; align-items: center; gap: 8px; min-width: 0; }
  .size { text-align: right; color: var(--muted); font-size: 0.85rem; font-variant-numeric: tabular-nums; }
  .badge { font-size: 0.72rem; padding: 3px 10px; border-radius: 999px; background: rgba(255, 255, 255, 0.12); }
  .badge.repo { background: rgba(124, 196, 255, 0.22); }
  .badge.unpacked { background: rgba(255, 196, 107, 0.2); }
  .conflict-tag { font-size: 0.68rem; padding: 2px 8px; border-radius: 999px; border: none; cursor: pointer; background: rgba(255, 138, 122, 0.28); color: #ffd0c8; }
  .update-tag { font-size: 0.68rem; padding: 2px 10px; border-radius: 999px; border: none; cursor: pointer; background: rgba(78, 230, 165, 0.35); color: #d6ffee; }
  .badge.origin { border: none; cursor: pointer; color: inherit; font: inherit; font-size: 0.72rem; }
  .badge.origin:disabled { cursor: default; opacity: 1; }
  .badge.beamng { background: rgba(255, 150, 80, 0.28); }
  .section.spaced { margin-top: 22px; }
  .store-btn { all: unset; box-sizing: border-box; cursor: pointer; display: flex; flex-direction: column; gap: 2px; padding: 12px 14px; border-radius: 14px; background: rgba(255, 255, 255, 0.06); border: 1px solid rgba(255, 255, 255, 0.12); transition: background 0.2s; }
  .store-btn:hover { background: rgba(255, 255, 255, 0.14); }
  .del { justify-self: end; background: transparent; border-color: transparent; }
  .del:hover:not(:disabled) { background: rgba(255, 138, 122, 0.2); }
  .empty { padding: 20px; text-align: center; }
  .hint { margin: 0 0 4px; }

  .switch { width: 38px; height: 22px; border-radius: 999px; border: 1px solid var(--edge); background: rgba(255, 255, 255, 0.12); position: relative; cursor: pointer; padding: 0; transition: background 0.2s; }
  .switch span { position: absolute; top: 2px; left: 2px; width: 16px; height: 16px; border-radius: 50%; background: #fff; box-shadow: 0 1px 4px rgba(0, 0, 0, 0.4); transition: transform 0.2s; }
  .switch.on { background: rgba(78, 230, 165, 0.55); }
  .switch.on span { transform: translateX(16px); }

  .conflict { display: block; padding: 0; }
  .conflict summary { display: flex; justify-content: space-between; align-items: center; padding: 12px 16px; cursor: pointer; list-style: none; gap: 12px; }
  .conflict summary::-webkit-details-marker { display: none; }
  .vs { color: var(--bad); }
  .files { margin: 0; padding: 0 16px 12px 32px; font-family: ui-monospace, monospace; font-size: 0.78rem; color: var(--muted); }

  .filters { display: flex; align-items: center; flex-wrap: wrap; gap: 8px 12px; margin-bottom: 12px; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; flex: 1 1 auto; }
  .filter-opts { display: flex; align-items: center; gap: 12px; margin-left: auto; }
  .filter-opts .set-select { max-width: 150px; }
  .chip { display: flex; align-items: center; gap: 6px; padding: 5px 8px 5px 12px; border-radius: 999px; border: 1px solid rgba(255, 255, 255, 0.12); background: rgba(255, 255, 255, 0.05); color: var(--muted); font-size: 0.82rem; cursor: pointer; }
  .chip:hover { background: rgba(255, 255, 255, 0.12); }
  .chip.on { background: rgba(124, 196, 255, 0.24); border-color: rgba(124, 196, 255, 0.5); color: inherit; }
  .sort-by { display: flex; align-items: center; gap: 8px; }
  .group-head { margin: 10px 6px 0; list-style: none; }
  .tiles .group-head { grid-column: 1 / -1; margin-bottom: -4px; }
  .info-line { all: unset; box-sizing: border-box; cursor: pointer; display: flex; align-items: center; gap: 6px; min-width: 0; max-width: 100%; margin-top: 4px; font-size: 0.78rem; color: var(--muted); }
  .info-line:hover .ellipsis { text-decoration: underline; }
  .info-line:focus-visible { outline: 2px solid var(--accent); border-radius: 8px; }
  .info-line .badge { flex: none; font-size: 0.68rem; padding: 1px 8px; color: #f4f6fb; }
  .badge.cat { background: rgba(124, 196, 255, 0.2); }
  .badge.status { background: rgba(255, 196, 107, 0.28); color: #ffe0a8; }
  .badge.status.old { background: rgba(255, 138, 122, 0.28); color: #ffd0c8; }
  .tile-body .info-line { flex-wrap: wrap; }
  .tile-body .info-line .ellipsis { flex-basis: 100%; }
  .detail-img { display: block; width: 100%; max-height: 220px; object-fit: cover; border-radius: 12px; margin-top: 12px; }
  .facts { display: grid; grid-template-columns: max-content 1fr; gap: 6px 18px; margin: 14px 0; font-size: 0.9rem; }
  .facts dt { color: var(--muted); }
  .facts dd { margin: 0; min-width: 0; overflow-wrap: anywhere; user-select: text; }
  .facts .file { font-family: ui-monospace, monospace; font-size: 0.8rem; }

  .store-btn.current { background: rgba(255, 255, 255, 0.16); border-color: var(--edge); }
  .key-row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 8px; }
  .key-row .search { flex: 1; min-width: 160px; }
  .idx-intro { max-width: 760px; margin: 12px 6px 0; line-height: 1.5; min-height: 0; display: flex; flex-direction: column; }
  .idx-intro-text { overflow-y: auto; min-height: 0; }
  .idx-intro h3 { margin: 0; }
  .idx-intro p { margin: 6px 0 14px; }
  .idx-author { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin: 0 0 18px; padding: 10px 14px; border-radius: 14px; background: rgba(124, 196, 255, 0.12); border: 1px solid rgba(124, 196, 255, 0.4); }
  .idx-avatar { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 50%; font-weight: 700; background: linear-gradient(135deg, #4f7cff, #2fd3a6); }
  .idx-author-text { display: flex; flex-direction: column; flex: 1; min-width: 180px; line-height: 1.3; }
  .idx-intro-actions { display: flex; flex-wrap: wrap; gap: 8px; margin: 12px 0 0; }
  .idx-list { flex: 1; transition: opacity 0.2s; }
  .idx-list.stale { opacity: 0.5; }
  .idx-thumb { padding: 0; border: none; cursor: pointer; }
  .idx-name { all: unset; cursor: pointer; display: flex; flex-direction: column; min-width: 0; font-weight: 500; }
  .idx-name .muted { font-weight: 400; }
  .idx-foot { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px 16px; padding-top: 12px; }
  .idx-pager { display: flex; align-items: center; gap: 10px; margin-left: auto; }
  .idx-shots { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: 8px; margin: 12px 0; }
  .idx-shots img { width: 100%; aspect-ratio: 16 / 10; object-fit: cover; border-radius: 10px; background: rgba(0, 0, 0, 0.25); }
  .idx-list .empty .ghost { margin-top: 14px; }
  .idx-list .on-badge { margin-left: 0; }
  .idx-tags { display: flex; flex-wrap: wrap; gap: 6px; }

  .modal-bg { position: fixed; inset: 0; z-index: 10; background: rgba(5, 8, 20, 0.45); backdrop-filter: blur(6px); display: grid; place-items: center; }
  .modal { padding: 24px; width: min(420px, 90vw); background: linear-gradient(135deg, rgba(40, 46, 80, 0.85), rgba(20, 24, 45, 0.8)); }
  .modal h3 { margin: 0 0 6px; }
  .modal-actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 18px; }
  .danger { background: rgba(255, 110, 95, 0.75); border: 1px solid rgba(255, 255, 255, 0.3); border-radius: 999px; padding: 8px 16px; cursor: pointer; }

  .seg { display: flex; padding: 3px; gap: 2px; border-radius: 999px; background: rgba(0, 0, 0, 0.18); border: 1px solid rgba(255, 255, 255, 0.12); }
  .seg button { background: none; border: none; cursor: pointer; padding: 5px 10px; border-radius: 999px; color: var(--muted); }
  .seg button.on { background: rgba(255, 255, 255, 0.18); color: inherit; }
  .name-wrap { display: flex; flex-direction: column; min-width: 0; }
  .ellipsis { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .orig { font-size: 0.72rem; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: ui-monospace, monospace; }
  .rename { background: rgba(255, 255, 255, 0.12); border: 1px solid var(--accent); border-radius: 8px; padding: 5px 8px; color: inherit; font: inherit; outline: none; min-width: 0; }
  .menu-btn { justify-self: end; }
  .menu-btn.open { background: rgba(255, 255, 255, 0.16); }
  .menu { position: fixed; z-index: 30; display: flex; flex-direction: column; padding: 6px; border-radius: 14px; min-width: 220px; background: linear-gradient(135deg, rgba(40, 46, 80, 0.92), rgba(20, 24, 45, 0.9)); }
  .menu button { all: unset; cursor: pointer; padding: 8px 12px; border-radius: 9px; font-size: 0.88rem; }
  .menu button:hover:not(:disabled) { background: rgba(255, 255, 255, 0.12); }
  .menu .danger-item { color: #ffb2a6; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(210px, 1fr)); gap: 14px; padding-bottom: 8px; }
  .tile { border-radius: 16px; background: rgba(255, 255, 255, 0.06); border: 1px solid rgba(255, 255, 255, 0.12); display: flex; flex-direction: column; transition: opacity 0.2s, transform 0.2s; }
  .tile:hover { transform: translateY(-2px); }
  .row.selecting { grid-template-columns: 22px 40px 1fr auto 80px 36px; }
  .row.picked, .tile.picked { border-color: rgba(124, 196, 255, 0.7); background: rgba(124, 196, 255, 0.12); }
  .pick { width: 17px; height: 17px; accent-color: #7cc4ff; cursor: pointer; margin: 0; }
  .pick-corner { position: absolute; top: 8px; right: 8px; z-index: 2; padding: 4px; border-radius: 8px; background: rgba(10, 12, 25, 0.55); display: flex; }
  .bulk { display: flex; align-items: center; gap: 10px; padding: 10px 14px; margin-top: 12px; border-radius: 16px; }
  .bulk .spacer { flex: 1; }
  .active-btn { background: rgba(124, 196, 255, 0.3); }
  .del-list { margin: 8px 0; padding-left: 20px; font-size: 0.9rem; }
  .tile.off .thumb, .tile.off .name-wrap { opacity: 0.45; }
  .thumb { position: relative; aspect-ratio: 16 / 10; border-radius: 15px 15px 0 0; overflow: hidden; background: rgba(0, 0, 0, 0.25); }
  .thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .placeholder { width: 100%; height: 100%; display: grid; place-items: center; font-size: 2rem; font-weight: 700; letter-spacing: 0.05em; color: rgba(255, 255, 255, 0.55); background: linear-gradient(135deg, rgba(79, 124, 255, 0.45), rgba(255, 122, 89, 0.35)); }
  .thumb-badge { position: absolute; top: 8px; left: 8px; }
  .thumb-badge .badge { backdrop-filter: blur(10px); -webkit-backdrop-filter: blur(10px); background-color: rgba(10, 12, 25, 0.55); }
  .tile-body { padding: 10px 12px 12px; display: flex; flex-direction: column; gap: 10px; }
  .tile-body .name { flex-wrap: wrap; }
  .tile-foot { display: flex; align-items: center; gap: 10px; }
  .tile-foot .size { margin-left: auto; }
  .profile-row { display: flex; gap: 6px; align-items: center; margin: 8px 0 0; }
  .profile-select { flex: 1; min-width: 0; background: rgba(255, 255, 255, 0.08); border: 1px solid var(--edge); border-radius: 12px; padding: 9px 12px; color: inherit; font: inherit; outline: none; cursor: pointer; }
  .profile-select option { background: #1c2140; color: #f4f6fb; }
  .modal.wide { width: min(560px, 92vw); max-height: 88vh; overflow: auto; }
  .prof { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: 12px; background: rgba(255, 255, 255, 0.06); border: 1px solid rgba(255, 255, 255, 0.1); }
  .prof.on { border-color: rgba(78, 230, 165, 0.5); }
  .prof .pname { font-weight: 600; }
  .prof .rename { flex: 1; }
  .spacer { flex: 1; }
  .small-btn { padding: 4px 10px; font-size: 0.8rem; }
  .danger-text { color: #ffb3a8; }
  .on-badge { background: rgba(78, 230, 165, 0.3); margin-left: 6px; font-size: 0.7rem; }
  .confirm-box { margin-top: 12px; padding: 12px 14px; border-radius: 12px; border: 1px solid rgba(255, 138, 122, 0.5); background: rgba(255, 138, 122, 0.08); }
  .confirm-box .modal-actions { margin-top: 8px; }
  .new-prof { display: flex; flex-direction: column; gap: 8px; margin-top: 10px; }
  .prof-check { padding: 8px 4px; }
  .issues-head { margin: 10px 6px 8px; }
  .problem-row { display: flex; align-items: flex-start; gap: 12px; }
  .problem-row .ic { color: #ffd76a; flex: none; }
  .problem-row .txt { display: flex; flex-direction: column; gap: 3px; flex: 1; min-width: 0; }
  .problem-row .msg { font-size: 0.82rem; color: var(--muted); line-height: 1.4; }
  .row.ignored { opacity: 0.5; }
  .conflict summary .small-btn { margin-left: 8px; }
  .show-ignored { margin: 12px auto 4px; display: block; }
  .conflict-tag.problem { background: rgba(255, 215, 106, 0.25); color: #ffe6a3; }
  .danger-ic { color: #ff8a7a !important; }
  .sec-note { margin: 14px 6px 0; }
  .warn-bg { z-index: 30; }
  .ask-never { margin-top: 14px; }
  .warn-modal { border-color: rgba(255, 138, 122, 0.6); width: min(480px, 92vw); }
  .exe-list code { font-size: 0.8rem; }
  .dl-btn.bad { border-color: rgba(255, 138, 122, 0.6); }
  .dl-btn b { color: #ffb3a8; font-weight: 600; }
  .dl-list { list-style: none; margin: 14px 0 0; padding: 0; display: flex; flex-direction: column; gap: 6px; max-height: 320px; overflow: auto; }
  .dl-list li { display: flex; gap: 10px; align-items: flex-start; padding: 9px 12px; border-radius: 12px; background: rgba(255, 255, 255, 0.06); border: 1px solid rgba(255, 255, 255, 0.1); }
  .dl-list .ic { width: 14px; flex: none; text-align: center; }
  .dl-list .ok .ic { color: #4ee6a5; }
  .dl-list .error { border-color: rgba(255, 138, 122, 0.45); }
  .dl-list .error .ic, .dl-list .error .msg { color: #ffb3a8; }
  .dl-list .txt { display: flex; flex-direction: column; min-width: 0; }
  .dl-list .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dl-list .msg { font-size: 0.75rem; color: var(--muted); word-break: break-word; }
  .link { all: unset; cursor: pointer; text-decoration: underline; color: rgba(244, 246, 251, 0.6); margin-left: 4px; }
  .link:hover { color: #f4f6fb; }
  .settings-btn { margin: auto 0 0 !important; align-self: flex-start; }
  .clean-scope { display: flex; align-items: center; gap: 10px; margin-top: 12px; flex-wrap: wrap; }
  .clean-head { margin: 16px 0 6px; }
  .clean-list { display: flex; flex-direction: column; gap: 6px; margin-top: 10px; }
  .clean-item { display: flex; align-items: center; gap: 10px; padding: 9px 12px; border-radius: 12px; background: rgba(255, 255, 255, 0.06); border: 1px solid rgba(255, 255, 255, 0.1); cursor: pointer; }
  .clean-item input { accent-color: #4ee6a5; width: 15px; height: 15px; flex: none; }
  .clean-item.clean-danger input { accent-color: #ff6e5f; }
  .clean-text { flex: 1; min-width: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; font-size: 0.88rem; }
  .clean-sub { flex-basis: 100%; }
  .clean-item .size { font-size: 0.8rem; white-space: nowrap; opacity: 0.85; }
  .clean-trash { margin-top: 14px; }
  .clean-actions { align-items: center; }
  .clean-total { margin-right: auto; }
  .warn-text { color: #ffb0a5; }
  .set-row, .set-block { display: flex; gap: 14px; margin-top: 16px; padding: 12px 14px; border-radius: 14px; background: rgba(255, 255, 255, 0.06); border: 1px solid rgba(255, 255, 255, 0.1); }
  .set-row { align-items: center; justify-content: space-between; }
  .set-block { flex-direction: column; }
  .set-label { display: flex; flex-direction: column; gap: 2px; }
  .set-select { background: rgba(255, 255, 255, 0.1); border: 1px solid var(--edge); border-radius: 999px; padding: 6px 12px; color: inherit; font: inherit; font-size: 0.85rem; outline: none; cursor: pointer; }
  .set-select option { background: #1c2140; color: #f4f6fb; }
  .test-badge { margin-left: 6px; background: rgba(255, 196, 107, 0.25); color: #ffe0a8; font-size: 0.68rem; }
  .themes { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }
  .theme-card { all: unset; box-sizing: border-box; cursor: pointer; display: flex; flex-direction: column; gap: 4px; padding: 8px 8px 10px; border-radius: 14px; border: 1px solid rgba(255, 255, 255, 0.12); background: rgba(255, 255, 255, 0.04); transition: background 0.2s, border-color 0.2s; }
  .theme-card:hover { background: rgba(255, 255, 255, 0.1); }
  .theme-card.on { border-color: var(--accent); background: rgba(124, 196, 255, 0.12); }
  .theme-card .kind { padding: 0 4px; font-size: 0.9rem; }
  .path.wrap { white-space: normal; padding: 0 4px; line-height: 1.35; }
  .preview { position: relative; height: 70px; border-radius: 10px; overflow: hidden; display: flex; gap: 5px; padding: 8px; box-sizing: border-box; }
  .pv-panel { width: 30%; border-radius: 6px; }
  .pv-panel.big { flex: 1; }
  .p-frost { background: radial-gradient(circle at 85% 10%, rgba(255, 122, 89, 0.8), transparent 45%), radial-gradient(circle at 10% 100%, rgba(79, 124, 255, 0.85), transparent 55%), #12173a; }
  .p-frost .pv-panel { background: rgba(255, 255, 255, 0.16); backdrop-filter: blur(6px); -webkit-backdrop-filter: blur(6px); border: 1px solid rgba(255, 255, 255, 0.3); }
  .p-clear { background: radial-gradient(circle at 85% 10%, rgba(255, 122, 89, 0.85), transparent 45%), radial-gradient(circle at 10% 100%, rgba(79, 124, 255, 0.9), transparent 55%), repeating-linear-gradient(0deg, rgba(255,255,255,0.07) 0 1px, transparent 1px 9px), repeating-linear-gradient(90deg, rgba(255,255,255,0.07) 0 1px, transparent 1px 9px), #12173a; }
  .p-clear .pv-panel { background: rgba(255, 255, 255, 0.04); border: 1px solid rgba(255, 255, 255, 0.45); box-shadow: inset 0 0 8px rgba(255, 255, 255, 0.35); }
  .p-dark { background: radial-gradient(circle at 85% 10%, rgba(214, 84, 52, 0.5), transparent 45%), radial-gradient(circle at 10% 100%, rgba(52, 86, 214, 0.55), transparent 55%), #06070b; }
  .p-dark .pv-panel { background: rgba(10, 11, 16, 0.55); border: 1px solid rgba(255, 255, 255, 0.14); box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.18); }
  .url-row { display: flex; gap: 8px; margin-top: 14px; }
  .url-row .url { flex: 1; width: auto; min-width: 0; }
  .marks { max-height: 260px; overflow: auto; margin-top: 8px; }
  .marks .store-btn { width: 100%; padding-right: 34px; }
  .marks .path, .marks .kind { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .disclaimer { margin: 6px 6px 0; padding-top: 4px; font-size: 0.7rem; line-height: 1.4; color: rgba(244, 246, 251, 0.45); }
  .targets { display: flex; flex-direction: column; gap: 4px; padding: 4px 6px 6px; }
  .small { font-size: 0.75rem; }
  .check { display: flex; align-items: center; gap: 8px; font-size: 0.85rem; cursor: pointer; }
  .check input { accent-color: #4ee6a5; width: 15px; height: 15px; }
  .choice { display: flex; flex-direction: column; gap: 8px; margin-top: 14px; }
  .primary { background: rgba(78, 230, 165, 0.5); border: 1px solid rgba(255, 255, 255, 0.3); border-radius: 999px; padding: 8px 16px; cursor: pointer; white-space: nowrap; }
  .bar { height: 8px; border-radius: 999px; background: rgba(255, 255, 255, 0.12); overflow: hidden; margin-top: 14px; }
  .bar div { height: 100%; background: linear-gradient(90deg, #4ee6a5, #7cc4ff); transition: width 0.2s; }
  .modal p.muted { line-height: 1.45; }
  .toast { position: fixed; bottom: 24px; left: 50%; transform: translateX(-50%); z-index: 20; padding: 12px 20px; border-radius: 16px; font-size: 0.9rem; max-width: 80vw; }

  /* ===== Test-Designs: Klarglas + Dunkel (Standard = Milchglas oben) ===== */
  :global(:root[data-theme="clear"]) .backdrop, :global(:root[data-theme="dark"]) .backdrop { background-size: 100% 100%; background-repeat: no-repeat; }
  :global(:root[data-theme="clear"]) .blob, :global(:root[data-theme="dark"]) .blob { display: none; }

  :global(:root[data-theme="clear"]) .glass {
    background: linear-gradient(135deg, rgba(255, 255, 255, 0.1), rgba(255, 255, 255, 0.02) 45%, rgba(255, 255, 255, 0.05)), rgba(12, 16, 36, 0.12);
    backdrop-filter: blur(4px) saturate(140%);
    -webkit-backdrop-filter: blur(4px) saturate(140%);
    border-color: rgba(255, 255, 255, 0.34);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.6), inset 0 -1px 0 rgba(255, 255, 255, 0.12), inset 0 0 26px rgba(255, 255, 255, 0.09), 0 20px 50px rgba(0, 0, 0, 0.35);
  }
  :global(:root[data-theme="clear"]) .glass:global([data-lens]) {
    background: linear-gradient(135deg, rgba(255, 255, 255, 0.12), rgba(255, 255, 255, 0) 40%, rgba(255, 255, 255, 0.04)), linear-gradient(rgba(10, 14, 32, 0.16), rgba(10, 14, 32, 0.16)), var(--lens) 0 0 / 100% 100% no-repeat border-box;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.25);
  }
  :global(:root[data-theme="clear"]) .modal, :global(:root[data-theme="clear"]) .menu, :global(:root[data-theme="clear"]) .toast, :global(:root[data-theme="clear"]) .bulk {
    background: linear-gradient(135deg, rgba(48, 56, 96, 0.5), rgba(20, 24, 45, 0.42));
    backdrop-filter: blur(12px) saturate(170%);
    -webkit-backdrop-filter: blur(12px) saturate(170%);
  }
  :global(:root[data-theme="clear"]) .modal-bg { backdrop-filter: blur(2px); -webkit-backdrop-filter: blur(2px); background: rgba(5, 8, 20, 0.35); }

  :global(:root[data-theme="dark"]) { background: #04050a; --edge: rgba(255, 255, 255, 0.13); --muted: rgba(230, 233, 242, 0.55); --glass: rgba(255, 255, 255, 0.03); --glass-strong: rgba(255, 255, 255, 0.07); }
  :global(:root[data-theme="dark"]) .glass {
    background: linear-gradient(135deg, rgba(255, 255, 255, 0.07), rgba(255, 255, 255, 0.015)), rgba(8, 9, 14, 0.6);
    backdrop-filter: blur(30px) saturate(130%);
    -webkit-backdrop-filter: blur(30px) saturate(130%);
    border-color: rgba(255, 255, 255, 0.11);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.16), inset 0 0 22px rgba(255, 255, 255, 0.03), 0 24px 60px rgba(0, 0, 0, 0.6);
  }
  :global(:root[data-theme="dark"]) .glass:global([data-lens]) {
    background: linear-gradient(135deg, rgba(255, 255, 255, 0.07), rgba(255, 255, 255, 0) 40%, rgba(255, 255, 255, 0.025)), linear-gradient(rgba(6, 7, 12, 0.5), rgba(6, 7, 12, 0.5)), var(--lens) 0 0 / 100% 100% no-repeat border-box;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }
  :global(:root[data-theme="dark"]) .modal, :global(:root[data-theme="dark"]) .menu {
    background: linear-gradient(135deg, rgba(30, 32, 44, 0.8), rgba(12, 13, 19, 0.78));
    backdrop-filter: blur(24px) saturate(140%);
    -webkit-backdrop-filter: blur(24px) saturate(140%);
  }
  :global(:root[data-theme="dark"]) .modal-bg { background: rgba(0, 0, 0, 0.5); }
  :global(:root[data-theme="dark"]) .tabs, :global(:root[data-theme="dark"]) .seg { background: rgba(0, 0, 0, 0.35); }
  :global(:root[data-theme="clear"]) .warn-modal, :global(:root[data-theme="dark"]) .warn-modal { border-color: rgba(255, 138, 122, 0.6); }
  :global(:root[data-theme="dark"]) option { background: #12141c; }

  /* Bedienelemente mit eingebackener Linse (Buttons, Suchfeld, Tabs) */
  :global(:root[data-theme="clear"] [data-lens]:not(.glass)) {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.16), rgba(255, 255, 255, 0.03) 60%, rgba(255, 255, 255, 0.08)), linear-gradient(rgba(10, 14, 32, 0.1), rgba(10, 14, 32, 0.1)), var(--lens) 0 0 / 100% 100% no-repeat border-box;
    border-color: rgba(255, 255, 255, 0.4);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.55), inset 0 -1px 0 rgba(255, 255, 255, 0.12), 0 4px 14px rgba(0, 0, 0, 0.18);
  }
  :global(:root[data-theme="clear"] [data-lens]:not(.glass):hover:not(:disabled)) {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.26), rgba(255, 255, 255, 0.08) 60%, rgba(255, 255, 255, 0.12)), var(--lens) 0 0 / 100% 100% no-repeat border-box;
  }
  :global(:root[data-theme="dark"] [data-lens]:not(.glass)) {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.1), rgba(255, 255, 255, 0.02) 60%, rgba(255, 255, 255, 0.05)), linear-gradient(rgba(6, 7, 12, 0.45), rgba(6, 7, 12, 0.45)), var(--lens) 0 0 / 100% 100% no-repeat border-box;
    border-color: rgba(255, 255, 255, 0.16);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.2), 0 4px 14px rgba(0, 0, 0, 0.35);
  }
  :global(:root[data-theme="dark"] [data-lens]:not(.glass):hover:not(:disabled)) {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.16), rgba(255, 255, 255, 0.05) 60%, rgba(255, 255, 255, 0.08)), linear-gradient(rgba(6, 7, 12, 0.35), rgba(6, 7, 12, 0.35)), var(--lens) 0 0 / 100% 100% no-repeat border-box;
  }
  :global(:root[data-theme] .search[data-lens]:focus) { border-color: var(--accent); }
  :global(:root[data-theme]) .active-btn:global([data-lens]) { background: linear-gradient(rgba(124, 196, 255, 0.32), rgba(124, 196, 255, 0.32)), var(--lens) 0 0 / 100% 100% no-repeat border-box; }
  :global(:root[data-theme="clear"]) .tabs button.on, :global(:root[data-theme="dark"]) .tabs button.on { background: rgba(255, 255, 255, 0.2); box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.45), 0 2px 8px rgba(0, 0, 0, 0.2); }

  /* Liste: Fast-Glas (fester Hintergrund scheint durch, scrollt korrekt mit) */
  :global(:root[data-theme="clear"]) .list:not(:global(.gl-on)) .row:not(.picked), :global(:root[data-theme="clear"]) .list:not(:global(.gl-on)) .tile:not(.picked) {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.1), rgba(255, 255, 255, 0.02) 55%, rgba(255, 255, 255, 0.05)), linear-gradient(rgba(10, 14, 32, 0.14), rgba(10, 14, 32, 0.14)), var(--bd) fixed 0 0 / 100vw 100vh no-repeat;
  }
  :global(:root[data-theme="dark"]) .list:not(:global(.gl-on)) .row:not(.picked), :global(:root[data-theme="dark"]) .list:not(:global(.gl-on)) .tile:not(.picked) {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.07), rgba(255, 255, 255, 0.01) 55%, rgba(255, 255, 255, 0.03)), linear-gradient(rgba(6, 7, 12, 0.42), rgba(6, 7, 12, 0.42)), var(--bd) fixed 0 0 / 100vw 100vh no-repeat;
  }
  /* Liste: echte Brechung, die WebGL-Canvas liegt hinter der Liste */
  :global(.gl-lens) { position: absolute; pointer-events: none; z-index: 0; }
  :global(.list.gl-on) { position: relative; z-index: 1; }
  :global(:root[data-theme="clear"]) .list:global(.gl-on) .row:not(.picked), :global(:root[data-theme="clear"]) .list:global(.gl-on) .tile:not(.picked) {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.1), rgba(255, 255, 255, 0.02) 55%, rgba(255, 255, 255, 0.05)), linear-gradient(rgba(10, 14, 32, 0.14), rgba(10, 14, 32, 0.14));
  }
  :global(:root[data-theme="dark"]) .list:global(.gl-on) .row:not(.picked), :global(:root[data-theme="dark"]) .list:global(.gl-on) .tile:not(.picked) {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.07), rgba(255, 255, 255, 0.01) 55%, rgba(255, 255, 255, 0.03)), linear-gradient(rgba(6, 7, 12, 0.42), rgba(6, 7, 12, 0.42));
  }
  :global(:root[data-theme="clear"]) .list .row, :global(:root[data-theme="clear"]) .list .tile { border-color: rgba(255, 255, 255, 0.3); box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.4), inset 0 -1px 0 rgba(255, 255, 255, 0.08), 0 6px 18px rgba(0, 0, 0, 0.18); }
  :global(:root[data-theme="dark"]) .list .row, :global(:root[data-theme="dark"]) .list .tile { border-color: rgba(255, 255, 255, 0.12); box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.14), 0 6px 18px rgba(0, 0, 0, 0.35); }
  :global(.list.gl-on) .tile:hover { transform: none; }
  .profile-select, .set-select { -webkit-appearance: none; appearance: none; background-image: linear-gradient(45deg, transparent 50%, currentColor 50%), linear-gradient(135deg, currentColor 50%, transparent 50%); background-position: calc(100% - 16px) 50%, calc(100% - 11px) 50%; background-size: 5px 5px; background-repeat: no-repeat; padding-right: 28px; color: #f4f6fb; }
</style>
