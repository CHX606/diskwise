<script lang="ts">
  import type { DupGroup, DupProgress, TrashRequest } from "$lib/types";
  import { api } from "$lib/api";
  import { ago, bytes, count, tildify } from "$lib/format";
  import { revealLabel, trashName } from "$lib/platform";

  interface Props {
    home: string | null;
    hasScan: boolean;
    scanRoot: string | null;
    refresh: number;
    onreview: (req: TrashRequest) => void;
  }
  let { home, hasScan, scanRoot, refresh, onreview }: Props = $props();

  const SIZES = [
    { label: "1 MB", value: 1_000_000 },
    { label: "10 MB", value: 10_000_000 },
    { label: "100 MB", value: 100_000_000 },
  ];

  let minSize = $state(10_000_000);
  let groups = $state<DupGroup[] | null>(null);
  let running = $state(false);
  let progress = $state<DupProgress | null>(null);
  let error = $state<string | null>(null);
  /** Path kept per group (by hash). Everything else in the group is selectable. */
  let keep = $state<Record<string, string>>({});
  let selected = $state(new Set<string>());
  let lastRefresh = 0;

  const PHASE: Record<string, string> = {
    grouping: "Comparing sizes",
    partial: "Comparing the start and end of each file",
    full: "Checking full contents",
    done: "Finishing",
  };

  async function run() {
    running = true;
    error = null;
    progress = null;
    try {
      const g = await api.duplicates(minSize, (p) => (progress = p));
      groups = g;
      // Keep the oldest copy, select the rest.
      const k: Record<string, string> = {};
      const sel = new Set<string>();
      for (const grp of g) {
        k[grp.hash] = grp.files[0].path;
        grp.files.slice(1).forEach((f) => sel.add(f.path));
      }
      keep = k;
      selected = sel;
    } catch (e) {
      error = String(e);
    } finally {
      running = false;
    }
  }

  // Files moved to the Trash elsewhere: the list is stale, so clear it.
  $effect(() => {
    if (refresh !== lastRefresh) {
      lastRefresh = refresh;
      groups = null;
    }
  });

  function setKeep(g: DupGroup, path: string) {
    keep = { ...keep, [g.hash]: path };
    const next = new Set(selected);
    next.delete(path);
    selected = next;
  }

  function toggle(path: string) {
    const next = new Set(selected);
    next.has(path) ? next.delete(path) : next.add(path);
    selected = next;
  }

  let wasted = $derived(groups ? groups.reduce((s, g) => s + g.size * (g.files.length - 1), 0) : 0);
  let chosen = $derived.by(() => {
    if (!groups) return [];
    return groups.flatMap((g) =>
      g.files
        .filter((f) => f.path !== keep[g.hash] && selected.has(f.path))
        .map((f) => ({ path: f.path, size: g.size })),
    );
  });
  let chosenSize = $derived(chosen.reduce((s, i) => s + i.size, 0));
  let where = $derived(
    !scanRoot ? "the last scan" : scanRoot === home ? "your home folder" : tildify(scanRoot, home),
  );
</script>

<section class="dups">
  <header class="head">
    <div>
      {#if groups}
        <h1>{bytes(chosenSize)}</h1>
        <p class="muted">
          selected of {bytes(wasted)} taken by extra copies in {count(groups.length)}
          {groups.length === 1 ? "group" : "groups"}
        </p>
      {:else}
        <h1>Duplicates</h1>
        <p class="muted">
          {#if hasScan}Find identical files in {where}.
          {:else}Scan a folder first, then look for identical files in it.{/if}
        </p>
      {/if}
    </div>
    <div class="head-actions">
      <label class="min">
        <span class="muted">Files over</span>
        <select bind:value={minSize} disabled={running}>
          {#each SIZES as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
        </select>
      </label>
      {#if running}
        <button class="btn" onclick={() => api.cancelDuplicates()}>Stop</button>
      {:else}
        <button class={groups ? "btn" : "btn primary"} onclick={run} disabled={!hasScan}>
          {groups ? "Search again" : "Find duplicates"}
        </button>
      {/if}
      {#if groups}
        <button
          class="btn primary large"
          disabled={!chosen.length}
          onclick={() => onreview({ items: chosen, source: "duplicates" })}
        >
          Review and move to {trashName}…
        </button>
      {/if}
    </div>
  </header>

  {#if error}<p class="error" role="alert">{error}</p>{/if}

  <div class="body">
    {#if running}
      <div class="state" aria-live="polite">
        <p>{progress ? PHASE[progress.phase] : "Starting"}…</p>
        {#if progress && progress.total}
          <div class="bar">
            <span style:width="{(progress.done / progress.total) * 100}%"></span>
          </div>
          <p class="faint">{count(progress.done)} of {count(progress.total)} files</p>
        {/if}
      </div>
    {:else if groups && !groups.length}
      <div class="state">
        <h2>No duplicates over {SIZES.find((s) => s.value === minSize)?.label}</h2>
        <p class="muted">Try a smaller size, or scan a bigger folder.</p>
      </div>
    {:else if groups}
      <ol class="groups">
        {#each groups as g (g.hash)}
          <li class="group">
            <h3>
              {count(g.files.length)} copies of {bytes(g.size)}
              <span class="faint">{bytes(g.size * (g.files.length - 1))} extra</span>
            </h3>
            <ul>
              {#each g.files as f (f.path)}
                {@const kept = keep[g.hash] === f.path}
                <li class:kept>
                  <input
                    type="checkbox"
                    aria-label="Move {f.path} to the {trashName}"
                    checked={!kept && selected.has(f.path)}
                    disabled={kept}
                    onchange={() => toggle(f.path)}
                  />
                  <span class="p" title={f.path}><bdi>{tildify(f.path, home)}</bdi></span>
                  <span class="faint age">{ago(f.mtime)}</span>
                  {#if kept}
                    <span class="keep-label">Kept</span>
                  {:else}
                    <button class="btn quiet mini" onclick={() => setKeep(g, f.path)}>
                      Keep this
                    </button>
                  {/if}
                  <button
                    class="btn quiet mini"
                    title={revealLabel}
                    onclick={() => api.reveal(f.path)}
                  >
                    Show
                  </button>
                </li>
              {/each}
            </ul>
          </li>
        {/each}
      </ol>
    {:else}
      <div class="state muted">
        <p>
          diskwise compares sizes first, then the start and end of each file, and only then the full
          contents, so the search stays quick. One copy in every group is always kept.
        </p>
      </div>
    {/if}
  </div>
</section>

<style>
  .dups {
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr);
    height: 100%;
    padding: 0 14px 14px;
  }
  .head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
    padding: 8px 6px 18px;
  }
  h1 {
    margin: 0;
    font-size: var(--fs-hero);
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.05;
  }
  .head p {
    margin: 4px 0 0;
  }
  .head-actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .min {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-s);
  }
  select {
    font: inherit;
    height: 32px;
    border-radius: var(--r-m);
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--text);
    padding: 0 8px;
  }
  .body {
    overflow: auto;
    min-height: 0;
    border-radius: var(--r-l);
    background: var(--panel);
  }
  .state {
    padding: 48px 24px;
    max-width: 560px;
    margin: 0 auto;
    text-align: center;
  }
  .state h2 {
    margin: 0 0 4px;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
    margin: 12px 0 8px;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--k-video);
    transition: width 120ms linear;
  }
  .groups {
    list-style: none;
    margin: 0;
    padding: 4px 20px 16px;
  }
  .group {
    padding: 14px 0;
  }
  .group + .group {
    border-top: 1px solid var(--line);
  }
  h3 {
    margin: 0 0 6px;
    font-size: var(--fs-m);
    font-weight: 600;
  }
  h3 .faint {
    font-weight: 400;
    margin-left: 8px;
  }
  .group ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .group li {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr) 110px 84px auto;
    align-items: center;
    gap: 10px;
    padding: 3px 0;
    font-size: var(--fs-s);
  }
  input[type="checkbox"] {
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--ink);
  }
  .p {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }
  .kept .p {
    font-weight: 600;
  }
  .age {
    text-align: right;
  }
  .keep-label {
    font-size: var(--fs-xs);
    font-weight: 600;
    text-align: center;
  }
  .mini {
    height: 24px;
    padding: 0 8px;
    font-size: var(--fs-xs);
  }
  .error {
    color: var(--danger);
    margin: 0 6px 12px;
  }
</style>
