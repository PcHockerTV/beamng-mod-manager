<script lang="ts">
  import { onMount } from "svelte";
  import { detectInstalls, listMods, inTauri, type GameInstall, type ModInfo } from "$lib/api";

  let installs = $state<GameInstall[]>([]);
  let selected = $state<GameInstall | null>(null);
  let mods = $state<ModInfo[]>([]);
  let query = $state("");
  let loading = $state(true);
  let error = $state("");

  const kindLabel = { native: "Linux nativ", proton: "Steam / Proton", windows: "Windows" } as const;
  const sourceLabel = { repo: "Repo", manual: "Manuell", unpacked: "Entpackt" } as const;

  let filtered = $derived(mods.filter((m) => m.name.toLowerCase().includes(query.toLowerCase())));
  let activeCount = $derived(mods.filter((m) => m.active).length);

  function size(b: number) {
    if (b >= 1e9) return (b / 1e9).toFixed(1) + " GB";
    if (b >= 1e6) return (b / 1e6).toFixed(1) + " MB";
    return Math.max(1, Math.round(b / 1e3)) + " KB";
  }

  async function select(gi: GameInstall) {
    selected = gi;
    error = "";
    try {
      mods = await listMods(gi.modsFolder);
    } catch (e) {
      error = String(e);
      mods = [];
    }
  }

  onMount(async () => {
    try {
      installs = await detectInstalls();
      if (installs.length) await select(installs[0]);
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  });
</script>

<div class="backdrop" aria-hidden="true">
  <div class="blob a"></div>
  <div class="blob b"></div>
  <div class="blob c"></div>
</div>

<div class="shell">
  <aside class="glass sidebar">
    <h1>BeamNG<span>Mod Manager</span></h1>
    <p class="section">Installationen</p>
    {#if loading}
      <p class="muted">Suche nach BeamNG …</p>
    {:else if installs.length === 0}
      <p class="muted">Keine Installation gefunden. Manuelle Auswahl kommt in Schritt 2.</p>
    {/if}
    {#each installs as gi}
      <button class="install" class:active={gi === selected} onclick={() => select(gi)} title={gi.modsFolder}>
        <span class="kind">{kindLabel[gi.kind]}</span>
        <span class="path">{gi.modsFolder}</span>
        {#if !gi.modsFolderExists}<span class="warn">noch kein mods-Ordner</span>{/if}
      </button>
    {/each}
  </aside>

  <main class="glass content">
    <header>
      <div>
        <h2>Mods</h2>
        <p class="muted">{mods.length} installiert · {activeCount} aktiv</p>
        {#if selected}<p class="fullpath" title={selected.modsFolder}>{selected.modsFolder}</p>{/if}
      </div>
      <input class="search" placeholder="Suchen …" bind:value={query} />
    </header>

    {#if !inTauri}<p class="demo">Demo-Daten: Die Seite läuft im Browser statt in der App.</p>{/if}
    {#if error}<p class="error">{error}</p>{/if}

    <ul class="mods">
      {#each filtered as m (m.source + m.fileName)}
        <li class="glass-row">
          <span class="dot" class:on={m.active} class:unknown={m.active === null}></span>
          <span class="name">{m.name}</span>
          <span class="badge {m.source}">{sourceLabel[m.source]}</span>
          <span class="size">{size(m.sizeBytes)}</span>
        </li>
      {:else}
        {#if !loading}<li class="empty muted">Keine Mods gefunden.</li>{/if}
      {/each}
    </ul>
  </main>
</div>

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
  }
  :global(body) { margin: 0; overflow: hidden; }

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

  .install { all: unset; cursor: pointer; display: flex; flex-direction: column; gap: 2px; padding: 12px 14px; border-radius: 14px; border: 1px solid transparent; transition: background 0.2s, border-color 0.2s; }
  .install:hover { background: rgba(255, 255, 255, 0.07); }
  .install.active { background: rgba(255, 255, 255, 0.16); border-color: var(--edge); }
  .kind { font-weight: 600; }
  .path { font-size: 0.75rem; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .warn { font-size: 0.72rem; color: #ffc46b; }

  .content { padding: 22px; display: flex; flex-direction: column; min-height: 0; }
  header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 16px; gap: 16px; }
  h2 { margin: 0; font-size: 1.6rem; letter-spacing: -0.02em; }
  .muted { color: var(--muted); margin: 2px 0 0; font-size: 0.85rem; }
  .search { background: rgba(255, 255, 255, 0.1); border: 1px solid var(--edge); border-radius: 999px; padding: 9px 16px; color: inherit; font: inherit; width: 240px; outline: none; }
  .search::placeholder { color: var(--muted); }
  .search:focus { border-color: var(--accent); }
  .error { color: #ff8a8a; }
  .fullpath { margin: 4px 0 0; font-size: 0.75rem; color: var(--muted); font-family: ui-monospace, monospace; word-break: break-all; user-select: text; }
  .demo { margin: 0 0 12px; padding: 8px 14px; border-radius: 12px; background: rgba(255, 196, 107, 0.18); color: #ffd99a; font-size: 0.85rem; }

  .mods { list-style: none; margin: 0; padding: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; }
  .glass-row { display: grid; grid-template-columns: 14px 1fr auto 80px; align-items: center; gap: 14px; padding: 13px 16px; border-radius: 14px; background: rgba(255, 255, 255, 0.06); border: 1px solid rgba(255, 255, 255, 0.1); }
  .dot { width: 10px; height: 10px; border-radius: 50%; background: rgba(255, 255, 255, 0.25); }
  .dot.on { background: #4ee6a5; box-shadow: 0 0 10px #4ee6a5; }
  .dot.unknown { background: transparent; border: 1px dashed var(--muted); }
  .name { font-weight: 500; overflow: hidden; text-overflow: ellipsis; }
  .size { text-align: right; color: var(--muted); font-size: 0.85rem; font-variant-numeric: tabular-nums; }
  .badge { font-size: 0.72rem; padding: 3px 10px; border-radius: 999px; background: rgba(255, 255, 255, 0.12); }
  .badge.repo { background: rgba(124, 196, 255, 0.22); }
  .badge.unpacked { background: rgba(255, 196, 107, 0.2); }
  .empty { padding: 20px; text-align: center; }
</style>
