<script lang="ts">
  import { untrack } from "svelte";
  import Treemap from "./Treemap.svelte";
  import type { NodeInfo, Rect, ScanDone, View, ViewNode } from "$lib/types";
  import { api } from "$lib/api";
  import { ago, bytes, count, duration, percent } from "$lib/format";
  import { KIND_LABEL, LEGEND, kindVar } from "$lib/kinds";
  import { revealLabel, trashName } from "$lib/platform";

  interface Props {
    summary: ScanDone;
    theme: string;
    refresh: number;
    ontrash: (items: { path: string; size: number }[], source: string) => void;
  }
  let { summary, theme, refresh, ontrash }: Props = $props();

  let view = $state<View | null>(null);
  let selected = $state<NodeInfo | null>(null);
  let zoomFrom = $state<Rect | null>(null);
  let zoomOutOf = $state<number | null>(null);
  let showErrors = $state(false);
  let loadError = $state<string | null>(null);

  async function load(id: number, from: Rect | null = null, outOf: number | null = null) {
    try {
      const v = await api.view(id);
      zoomFrom = from;
      zoomOutOf = outOf;
      view = v;
      loadError = null;
    } catch (e) {
      loadError = String(e);
    }
  }

  // A new scan starts at the top; a refresh (after removing items) reloads the current folder.
  $effect(() => {
    void summary;
    untrack(() => {
      selected = null;
      load(0);
    });
  });
  $effect(() => {
    if (!refresh) return;
    untrack(() => {
      selected = null;
      load(view?.root.id ?? 0);
    });
  });

  async function select(n: ViewNode | null) {
    selected = n && n.id !== null ? await api.nodeInfo(n.id) : null;
  }

  function open(id: number, from: Rect | null = null) {
    selected = null;
    load(id, from);
  }

  function up() {
    if (!view || view.crumbs.length < 2) return;
    const cur = view.crumbs[view.crumbs.length - 1].id;
    selected = null;
    load(view.crumbs[view.crumbs.length - 2].id, null, cur);
  }

  function crumb(id: number) {
    if (!view) return;
    const cur = view.crumbs[view.crumbs.length - 1].id;
    if (id === cur) return;
    const idx = view.crumbs.findIndex((c) => c.id === id);
    selected = null;
    load(id, null, view.crumbs[idx + 1]?.id ?? null);
  }

  let largest = $derived(view ? view.root.children.slice(0, 14) : []);
  let maxSize = $derived(largest[0]?.size ?? 1);
</script>

<div class="explorer">
  <div class="main">
    <nav class="crumbs" aria-label="Folder path">
      {#if view}
        <button
          class="btn quiet up"
          onclick={up}
          disabled={view.crumbs.length < 2}
          aria-label="Up one folder"
          title="Up one folder (Backspace)"
        >
          ↑
        </button>
        {#each view.crumbs as c, i (c.id)}
          {#if i > 0}<span class="sep faint" aria-hidden="true">/</span>{/if}
          <button
            class="crumb"
            class:current={i === view.crumbs.length - 1}
            aria-current={i === view.crumbs.length - 1 ? "location" : undefined}
            onclick={() => crumb(c.id)}
          >
            {c.name}
          </button>
        {/each}
      {/if}
    </nav>

    <div class="map">
      {#if loadError}
        <p class="error" role="alert">Could not open this folder: {loadError}</p>
      {:else if view}
        {#if view.root.size === 0}
          <div class="empty muted">This folder is empty.</div>
        {:else}
          <Treemap
            {view}
            {theme}
            {zoomFrom}
            {zoomOutOf}
            selectedId={selected?.id ?? null}
            onselect={select}
            onopen={open}
            onup={up}
          />
        {/if}
      {/if}
    </div>

    <ul class="legend" aria-label="Colour legend">
      {#each LEGEND as k (k)}
        <li><span class="swatch" style:background="var({kindVar(k)})"></span>{KIND_LABEL[k]}</li>
      {/each}
      <li class="faint">Lighter tiles are folders, tinted by what they mostly hold</li>
    </ul>
  </div>

  <aside class="side">
    {#if selected}
      <section class="detail">
        <h2 title={selected.name}>{selected.name}</h2>
        <div class="size">{bytes(selected.size)}</div>
        <p class="muted facts">
          {percent(selected.share)} of the scan<br />
          {#if selected.kind === "dir"}{count(selected.items)} files, last changed {ago(
              selected.mtime,
            )}
          {:else}{KIND_LABEL[selected.kind]}, last changed {ago(selected.mtime)}{/if}
        </p>
        <p class="mono-path">{selected.path}</p>
        <div class="actions">
          {#if selected.kind === "dir"}
            <button class="btn primary" onclick={() => selected && open(selected.id)}>Open</button>
          {/if}
          <button class="btn" onclick={() => selected && api.reveal(selected.path)}>
            {revealLabel}
          </button>
          <button
            class="btn quiet"
            onclick={() =>
              selected && ontrash([{ path: selected.path, size: selected.size }], "explorer")}
          >
            Move to {trashName}…
          </button>
        </div>
      </section>
    {:else if view}
      <section class="detail">
        <h2 title={view.path}>{view.crumbs[view.crumbs.length - 1]?.name}</h2>
        <div class="size">{bytes(view.root.size)}</div>
        <p class="muted facts">
          {count(view.root.items)} files<br />
          {#if view.root.size !== view.totalSize}{percent(view.root.size / view.totalSize)} of the scan{:else}Whole
            scan{/if}
        </p>
      </section>
    {/if}

    {#if view && largest.length}
      <section class="list">
        <h3 class="muted">Largest here</h3>
        <ol>
          {#each largest as n, i (n.id ?? `rest-${i}`)}
            <li>
              <button
                class="row"
                class:active={selected && n.id === selected.id}
                disabled={n.id === null}
                onclick={() => select(n)}
                ondblclick={() => n.id !== null && n.kind === "dir" && open(n.id)}
                onkeydown={(e) => {
                  if (e.key === "Enter" && n.id !== null && n.kind === "dir") {
                    e.preventDefault();
                    open(n.id);
                  }
                }}
              >
                <span
                  class="swatch"
                  class:folder={n.kind === "dir"}
                  style:background="var({kindVar(n.kind === 'dir' ? n.dominant : n.kind)})"
                ></span>
                <span class="r-name">{n.name}</span>
                <span class="r-size">{bytes(n.size)}</span>
                <span class="r-bar" style:width="{(n.size / maxSize) * 100}%"></span>
              </button>
            </li>
          {/each}
        </ol>
      </section>
    {/if}

    <footer class="status faint">
      {count(summary.items)} files in {duration(summary.elapsedMs)}.
      {#if summary.errorCount > 0}
        <button class="link" onclick={() => (showErrors = !showErrors)}>
          {count(summary.errorCount)} folders couldn't be read
        </button>
      {/if}
      {#if showErrors}
        <ul class="errors">
          {#each summary.errors as e (e.path)}
            <li title={e.message}>{e.path}</li>
          {/each}
          {#if summary.errorCount > summary.errors.length}
            <li>and {count(summary.errorCount - summary.errors.length)} more</li>
          {/if}
        </ul>
        <p>
          Grant diskwise Full Disk Access (macOS) or run it as the folder's owner to include them.
        </p>
      {/if}
    </footer>
  </aside>
</div>

<style>
  .explorer {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: 14px;
    height: 100%;
    padding: 0 14px 14px;
    min-height: 0;
  }
  .main {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    gap: 10px;
    min-height: 0;
  }
  .crumbs {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
  .up {
    width: 30px;
    height: 28px;
    padding: 0;
    justify-content: center;
    margin-right: 4px;
  }
  .crumb {
    border: 0;
    background: none;
    padding: 4px 6px;
    border-radius: var(--r-s);
    color: var(--text-2);
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 260px;
  }
  .crumb:hover {
    background: var(--panel);
    color: var(--text);
  }
  .crumb.current {
    color: var(--text);
    font-weight: 600;
  }
  .sep {
    padding: 0 1px;
  }
  .map {
    min-height: 0;
    position: relative;
  }
  .empty,
  .error {
    display: grid;
    place-items: center;
    height: 100%;
    border-radius: var(--r-l);
    background: var(--surface);
    margin: 0;
  }
  .error {
    color: var(--danger);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
    list-style: none;
    margin: 0;
    padding: 0 2px;
    font-size: var(--fs-xs);
    color: var(--text-2);
  }
  .legend li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 0;
    overflow-y: auto;
    padding-top: 38px;
  }
  .detail h2 {
    margin: 0;
    font-size: var(--fs-l);
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .size {
    font-size: var(--fs-hero);
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.1;
    margin: 4px 0 6px;
  }
  .facts {
    margin: 0 0 10px;
    font-size: var(--fs-s);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 12px;
  }
  h3 {
    font-size: var(--fs-s);
    font-weight: 500;
    margin: 0 0 6px;
  }
  .list ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    position: relative;
    display: grid;
    grid-template-columns: 10px minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 8px 8px;
    border: 0;
    border-radius: var(--r-s);
    background: none;
    text-align: left;
    cursor: pointer;
    font-size: var(--fs-s);
  }
  .row:hover:not(:disabled),
  .row.active {
    background: var(--panel);
  }
  .row:disabled {
    cursor: default;
    color: var(--text-3);
  }
  .swatch.folder {
    opacity: 0.55;
  }
  .r-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .r-size {
    color: var(--text-2);
  }
  .r-bar {
    position: absolute;
    left: 26px;
    bottom: 3px;
    height: 2px;
    max-width: calc(100% - 34px);
    border-radius: 1px;
    background: var(--line);
  }
  .status {
    margin-top: auto;
    font-size: var(--fs-xs);
  }
  .status p {
    margin: 6px 0 0;
  }
  .link {
    border: 0;
    background: none;
    padding: 0;
    color: var(--text-2);
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
    font-size: inherit;
  }
  .errors {
    margin: 6px 0 0;
    padding-left: 16px;
    max-height: 120px;
    overflow: auto;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
