<script lang="ts">
  import "../app.css";
  import { onMount } from "svelte";
  import { api } from "$lib/api";
  import type { ScanDone, ScanProgress as Progress, Target } from "$lib/types";
  import Logo from "$lib/components/Logo.svelte";
  import StartScreen from "$lib/components/StartScreen.svelte";
  import ScanProgress from "$lib/components/ScanProgress.svelte";
  import Explorer from "$lib/components/Explorer.svelte";

  type Phase = "start" | "scanning" | "ready";

  let phase: Phase = $state("start");
  let targets: Target[] = $state([]);
  let scanPath = $state("");
  let progress: Progress = $state({ files: 0, dirs: 0, bytes: 0, errors: 0 });
  let summary: ScanDone | null = $state(null);
  let error: string | null = $state(null);
  let theme = $state("system");
  let refresh = $state(0);

  onMount(async () => {
    theme = localStorage.getItem("theme") ?? "system";
    applyTheme();
    targets = await api.targets();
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

  async function scan(path: string) {
    error = null;
    scanPath = path;
    progress = { files: 0, dirs: 0, bytes: 0, errors: 0 };
    phase = "scanning";
    try {
      const done = await api.scan(path, (p) => (progress = p));
      if (done.cancelled) {
        phase = summary ? "ready" : "start";
        return;
      }
      summary = done;
      phase = "ready";
    } catch (e) {
      error = `Couldn't scan ${path}: ${e instanceof Error ? e.message : e}`;
      phase = summary ? "ready" : "start";
    }
  }

  async function pick() {
    const p = await api.pickFolder();
    if (p) scan(p);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape" && phase === "scanning") api.cancelScan();
    const mod = e.metaKey || e.ctrlKey;
    if (mod && e.key.toLowerCase() === "r" && summary && phase === "ready") {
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
      {#if api.demo}<span class="demo faint">sample data</span>{/if}
    </div>

    <div class="right">
      {#if phase === "ready" && summary}
        <span class="root faint" title={summary.rootPath}>{summary.rootPath}</span>
        <button
          class="btn quiet"
          onclick={() => summary && scan(summary.rootPath)}
          title="Scan again (⌘/Ctrl R)"
        >
          Rescan
        </button>
        <button class="btn quiet" onclick={() => (phase = "start")}>New scan</button>
      {/if}
      <button
        class="btn quiet theme"
        onclick={cycleTheme}
        title="Theme: {theme}"
        aria-label="Theme: {theme}"
      >
        {theme === "dark" ? "Dark" : theme === "light" ? "Light" : "Auto"}
      </button>
    </div>
  </header>

  <main>
    {#if phase === "start"}
      <StartScreen {targets} {error} onscan={scan} onpick={pick} />
    {:else if phase === "scanning"}
      <ScanProgress path={scanPath} {progress} oncancel={() => api.cancelScan()} />
    {:else if summary}
      <Explorer {summary} {theme} {refresh} ontrash={() => {}} />
    {/if}
  </main>
</div>

<style>
  .app {
    display: grid;
    grid-template-rows: 52px minmax(0, 1fr);
    height: 100vh;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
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
  .right {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .root {
    font-size: var(--fs-s);
    max-width: 280px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    margin-right: 6px;
  }
  .theme {
    min-width: 58px;
    justify-content: center;
  }
  main {
    min-height: 0;
  }
</style>
