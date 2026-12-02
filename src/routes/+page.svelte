<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { api } from "$lib/api";
  import { loadRecentScans, rememberScan, type RecentScan } from "$lib/recentScans";
  import type {
    ScanDone,
    ScanProgress as Progress,
    Target,
    TrashReport,
    TrashRequest,
  } from "$lib/types";
  import Logo from "$lib/components/Logo.svelte";
  import StartScreen from "$lib/components/StartScreen.svelte";
  import ScanProgress from "$lib/components/ScanProgress.svelte";
  import Explorer from "$lib/components/Explorer.svelte";
  import CleanView from "$lib/components/CleanView.svelte";
  import HistoryView from "$lib/components/HistoryView.svelte";
  import DuplicatesView from "$lib/components/DuplicatesView.svelte";
  import ConfirmTrash from "$lib/components/ConfirmTrash.svelte";

  type Tab = "explore" | "clean" | "duplicates" | "history";
  const TABS: { id: Tab; label: string; key: string }[] = [
    { id: "explore", label: "Explore", key: "1" },
    { id: "clean", label: "Clean up", key: "2" },
    { id: "duplicates", label: "Duplicates", key: "3" },
    { id: "history", label: "History", key: "4" },
  ];

  let tab = $state<Tab>("explore");
  let scanning = $state(false);
  let showStart = $state(true);
  let targets = $state<Target[]>([]);
  let recent = $state<RecentScan[]>([]);
  let home = $state<string | null>(null);
  let scanPath = $state("");
  let progress = $state<Progress>({ files: 0, dirs: 0, bytes: 0, errors: 0 });
  let summary = $state<ScanDone | null>(null);
  let error = $state<string | null>(null);
  let theme = $state("system");
  let refresh = $state(0);
  let confirm = $state<TrashRequest | null>(null);
  let dryRun = $state(false);

  onMount(async () => {
    theme = localStorage.getItem("theme") ?? "system";
    dryRun = localStorage.getItem("dryRun") === "1";
    recent = loadRecentScans();
    applyTheme();
    [targets, home] = await Promise.all([api.targets(), api.home()]);
  });

  function applyTheme() {
    const root = document.documentElement;
    if (theme === "system") root.removeAttribute("data-theme");
    else root.setAttribute("data-theme", theme);
  }

  function cycleTheme() {
    theme = theme === "system" ? "dark" : theme === "dark" ? "light" : "system";
    localStorage.setItem("theme", theme);
    applyTheme();
  }

  function setDryRun(v: boolean) {
    dryRun = v;
    localStorage.setItem("dryRun", v ? "1" : "0");
  }

  async function scan(path: string) {
    error = null;
    scanPath = path;
    progress = { files: 0, dirs: 0, bytes: 0, errors: 0 };
    scanning = true;
    tab = "explore";
    try {
      const done = await api.scan(path, (p) => (progress = p));
      if (!done.cancelled) {
        summary = done;
        recent = rememberScan(recent, { path, size: done.totalSize, scannedAt: Date.now() });
        showStart = false;
      }
    } catch (e) {
      error = `Couldn't scan ${path}: ${e instanceof Error ? e.message : e}`;
    } finally {
      scanning = false;
    }
  }

  async function pick() {
    const p = await api.pickFolder();
    if (p) scan(p);
  }

  function closeConfirm(report: TrashReport | null) {
    confirm = null;
    // Reload views and the history after any action, including dry runs.
    if (report) refresh++;
  }

  function openConfirm(items: { path: string; size: number }[], source: TrashRequest["source"]) {
    confirm = { items, source };
  }

  function onkeydown(e: KeyboardEvent) {
    if (confirm) return;
    if (e.key === "Escape" && scanning) api.cancelScan();
    const mod = e.metaKey || e.ctrlKey;
    if (!mod) return;
    const t = TABS.find((t) => t.key === e.key);
    if (t && !scanning) {
      e.preventDefault();
      tab = t.id;
    } else if (e.key.toLowerCase() === "r" && summary && !scanning) {
      e.preventDefault();
      scan(summary.rootPath);
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="app">
  <header class="top" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region>
      <Logo />
      <span class="word">diskwise</span>
      {#if api.demo}<span class="demo faint" title="Running in a browser with sample data">
          sample data
        </span>{/if}
    </div>

    {#if !scanning}
      <nav class="tabs" aria-label="Sections">
        {#each TABS as t (t.id)}
          <button
            class="tab"
            class:active={tab === t.id}
            aria-current={tab === t.id ? "page" : undefined}
            title="{t.label} (⌘/Ctrl {t.key})"
            onclick={() => (tab = t.id)}
          >
            {t.label}
          </button>
        {/each}
      </nav>
    {:else}
      <span></span>
    {/if}

    <div class="right">
      {#if !scanning && tab === "explore" && summary && !showStart}
        <button
          class="btn quiet"
          onclick={() => summary && scan(summary.rootPath)}
          title="Scan again (⌘/Ctrl R)"
        >
          Rescan
        </button>
        <button class="btn quiet" onclick={() => (showStart = true)}>New scan</button>
      {/if}
      {#if dryRun}
        <button
          class="btn quiet dry"
          onclick={() => setDryRun(false)}
          title="Dry run is on: nothing is moved. Click to turn it off."
        >
          Dry run on
        </button>
      {/if}
      <button class="btn quiet theme" onclick={cycleTheme} aria-label="Theme: {theme}">
        {theme === "dark" ? "Dark" : theme === "light" ? "Light" : "Auto"}
      </button>
    </div>
  </header>

  <main>
    {#if scanning}
      <ScanProgress path={scanPath} {progress} oncancel={() => api.cancelScan()} />
    {:else if tab === "explore"}
      {#if summary && !showStart}
        <Explorer {summary} {theme} {refresh} ontrash={(items) => openConfirm(items, "explorer")} />
      {:else}
        <StartScreen {targets} {recent} {error} onscan={scan} onpick={pick} />
      {/if}
    {:else if tab === "clean"}
      <CleanView
        {home}
        {refresh}
        hasScan={!!summary}
        onreview={(r) => (confirm = r)}
        onscanhome={() => home && scan(home)}
      />
    {:else if tab === "duplicates"}
      <DuplicatesView
        {home}
        {refresh}
        hasScan={!!summary}
        scanRoot={summary?.rootPath ?? null}
        onreview={(r) => (confirm = r)}
      />
    {:else}
      <HistoryView {home} {refresh} />
    {/if}
  </main>
</div>

{#if confirm}
  <ConfirmTrash request={confirm} {home} {dryRun} ondryrun={setDryRun} onclose={closeConfirm} />
{/if}

<style>
  .app {
    display: grid;
    grid-template-rows: 54px minmax(0, 1fr);
    height: 100vh;
  }
  .top {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 16px;
    padding: 0 14px 0 18px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
  }
  .word {
    font-weight: 600;
    font-size: 15px;
    letter-spacing: -0.01em;
  }
  .demo {
    font-size: var(--fs-xs);
    border: 1px solid var(--line);
    border-radius: 999px;
    padding: 1px 8px;
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: 10px;
    background: var(--frame);
  }
  .tab {
    border: 0;
    background: none;
    padding: 5px 14px;
    border-radius: 7px;
    color: var(--text-2);
    font-weight: 500;
    font-size: var(--fs-s);
    cursor: pointer;
  }
  .tab:hover {
    color: var(--text);
  }
  .tab.active {
    background: var(--panel);
    color: var(--text);
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.08);
  }
  .right {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .theme {
    min-width: 58px;
    justify-content: center;
  }
  .dry {
    color: var(--text);
    border-color: var(--line);
  }
  main {
    min-height: 0;
  }
</style>
