<script lang="ts">
  import { untrack } from "svelte";
  import type { CleanAnalysis, CleanGroup, TrashRequest } from "$lib/types";
  import { api } from "$lib/api";
  import { ago, bytes, count, tildify } from "$lib/format";
  import { revealLabel, trashName } from "$lib/platform";

  interface Props {
    home: string | null;
    refresh: number;
    hasScan: boolean;
    onreview: (req: TrashRequest) => void;
    onscanhome: () => void;
  }
  let { home, refresh, hasScan, onreview, onscanhome }: Props = $props();

  let analysis = $state<CleanAnalysis | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let selected = $state(new Set<string>());
  let open = $state(new Set<string>());

  const CATEGORY_TITLE: Record<string, string> = {
    System: "System",
    Browsers: "Browsers",
    Developer: "Developer tools",
    Files: "Your files — review before removing",
  };

  async function run() {
    loading = true;
    error = null;
    try {
      const a = await api.analyzeClean();
      analysis = a;
      // Pre-select only caches that apps re-create; never the user's own files.
      const sel = new Set<string>();
      for (const g of a.groups)
        if (g.risk === "safe" && !g.infoOnly) g.items.forEach((i) => sel.add(i.path));
      selected = sel;
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void refresh;
    void hasScan;
    untrack(run);
  });

  let categories = $derived.by(() => {
    if (!analysis) return [];
    const order = ["System", "Browsers", "Developer", "Files"];
    return order
      .map((c) => ({ name: c, groups: analysis!.groups.filter((g) => g.category === c) }))
      .filter((c) => c.groups.length);
  });

  let chosen = $derived.by(() => {
    if (!analysis) return [];
    return analysis.groups
      .filter((g) => !g.infoOnly)
      .flatMap((g) => g.items.filter((i) => selected.has(i.path)));
  });
  let chosenSize = $derived(chosen.reduce((s, i) => s + i.size, 0));
  let reclaimable = $derived(
    analysis ? analysis.groups.filter((g) => !g.infoOnly).reduce((s, g) => s + g.size, 0) : 0,
  );

  function groupState(g: CleanGroup): "all" | "some" | "none" {
    const n = g.items.filter((i) => selected.has(i.path)).length;
    return n === 0 ? "none" : n === g.items.length ? "all" : "some";
  }

  function toggleGroup(g: CleanGroup) {
    const next = new Set(selected);
    const all = groupState(g) === "all";
    for (const i of g.items) all ? next.delete(i.path) : next.add(i.path);
    selected = next;
  }

  function toggleItem(path: string) {
    const next = new Set(selected);
    next.has(path) ? next.delete(path) : next.add(path);
    selected = next;
  }

  function toggleOpen(id: string) {
    const next = new Set(open);
    next.has(id) ? next.delete(id) : next.add(id);
    open = next;
  }

  function review() {
    onreview({ items: chosen.map((i) => ({ path: i.path, size: i.size })), source: "clean" });
  }
</script>

<section class="clean">
  <header class="head">
    <div>
      <h1>{bytes(chosenSize)}</h1>
      <p class="muted">
        {#if loading && !analysis}Looking for caches and leftovers…
        {:else if analysis}selected of {bytes(reclaimable)} you could free, in {count(
            chosen.length,
          )}
          {chosen.length === 1 ? "item" : "items"}{/if}
      </p>
    </div>
    <div class="head-actions">
      <button class="btn quiet" onclick={run} disabled={loading}>
        {loading ? "Checking…" : "Check again"}
      </button>
      <button class="btn primary large" onclick={review} disabled={!chosen.length || loading}>
        Review and move to {trashName}…
      </button>
    </div>
  </header>

  {#if error}
    <p class="error" role="alert">Couldn't check for junk: {error}</p>
  {/if}

  <div class="body">
    {#if analysis && !analysis.groups.length}
      <div class="empty">
        <h2>Nothing to clean</h2>
        <p class="muted">No caches or leftovers worth removing were found. Nice and tidy.</p>
      </div>
    {/if}

    {#each categories as cat (cat.name)}
      <section class="cat">
        <h2>{CATEGORY_TITLE[cat.name] ?? cat.name}</h2>
        <ul class="groups">
          {#each cat.groups as g (g.ruleId)}
            {@const st = groupState(g)}
            <li class="group" class:info={g.infoOnly}>
              <div class="g-row">
                {#if g.infoOnly || g.needsScan}
                  <span class="check-spacer" aria-hidden="true"></span>
                {:else}
                  <input
                    type="checkbox"
                    aria-label="Select all of {g.name}"
                    checked={st === "all"}
                    indeterminate={st === "some"}
                    onchange={() => toggleGroup(g)}
                  />
                {/if}
                <button
                  class="g-main"
                  onclick={() => toggleOpen(g.ruleId)}
                  aria-expanded={open.has(g.ruleId)}
                  disabled={!g.items.length}
                >
                  <span class="g-name">{g.name}</span>
                  <span class="g-desc muted">{g.description}</span>
                </button>
                {#if g.needsScan}
                  <button class="btn" onclick={onscanhome}>Scan home folder</button>
                {:else}
                  <span class="g-size">{bytes(g.size)}</span>
                {/if}
              </div>
              {#if open.has(g.ruleId) && g.items.length}
                <ul class="items">
                  {#each g.items.slice(0, 400) as it (it.path)}
                    <li>
                      {#if g.infoOnly}
                        <span class="check-spacer" aria-hidden="true"></span>
                      {:else}
                        <input
                          type="checkbox"
                          aria-label="Select {it.path}"
                          checked={selected.has(it.path)}
                          onchange={() => toggleItem(it.path)}
                        />
                      {/if}
                      <span class="i-path" title={it.path}>
                        <bdi>{tildify(it.path, home)}</bdi>
                      </span>
                      <span class="i-age faint">{it.mtime ? ago(it.mtime) : ""}</span>
                      <span class="i-size">{bytes(it.size)}</span>
                      <button
                        class="btn quiet mini"
                        onclick={() => api.reveal(it.path)}
                        title={revealLabel}
                      >
                        Show
                      </button>
                    </li>
                  {/each}
                  {#if g.items.length > 400}
                    <li class="faint">and {count(g.items.length - 400)} more</li>
                  {/if}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  </div>
</section>

<style>
  .clean {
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
  .body {
    overflow: auto;
    min-height: 0;
    border-radius: var(--r-l);
    background: var(--panel);
    padding: 6px 0 14px;
  }
  .cat h2 {
    font-size: var(--fs-s);
    font-weight: 600;
    color: var(--text-2);
    margin: 14px 20px 4px;
  }
  .groups,
  .items {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .group + .group {
    border-top: 1px solid var(--line);
  }
  .cat + .cat {
    margin-top: 6px;
  }
  .g-row {
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) auto;
    align-items: center;
    gap: 12px;
    padding: 10px 20px;
  }
  .check-spacer {
    width: 16px;
  }
  input[type="checkbox"] {
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--ink);
  }
  .g-main {
    display: grid;
    gap: 1px;
    border: 0;
    background: none;
    padding: 0;
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }
  .g-main:disabled {
    cursor: default;
  }
  .g-name {
    font-weight: 600;
  }
  .g-desc {
    font-size: var(--fs-s);
    max-width: 75ch;
  }
  .g-size {
    font-weight: 600;
    font-size: var(--fs-l);
    text-align: right;
    min-width: 88px;
  }
  .info .g-size {
    color: var(--text-2);
    font-weight: 500;
  }
  .items {
    margin: 0 20px 12px 50px;
    border-radius: var(--r-m);
    background: var(--panel-2);
    padding: 4px 0;
    max-height: 320px;
    overflow: auto;
  }
  .items li {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr) auto 80px auto;
    gap: 10px;
    align-items: center;
    padding: 3px 10px;
    font-size: var(--fs-s);
  }
  .i-path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }
  .i-size {
    text-align: right;
  }
  .mini {
    height: 24px;
    padding: 0 8px;
    font-size: var(--fs-xs);
  }
  .empty {
    padding: 48px 20px;
    text-align: center;
  }
  .empty h2 {
    margin: 0 0 4px;
  }
  .error {
    color: var(--danger);
    margin: 0 6px 12px;
  }
</style>
