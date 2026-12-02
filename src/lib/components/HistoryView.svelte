<script lang="ts">
  import { untrack } from "svelte";
  import type { JournalEntry } from "$lib/types";
  import { api } from "$lib/api";
  import { bytes, count, tildify } from "$lib/format";
  import { trashName } from "$lib/platform";

  let { home, refresh }: { home: string | null; refresh: number } = $props();
  let entries = $state<JournalEntry[]>([]);
  let error = $state<string | null>(null);

  $effect(() => {
    void refresh;
    untrack(async () => {
      try {
        entries = await api.journal();
      } catch (e) {
        error = String(e);
      }
    });
  });

  /** Group entries that were written in the same action (same second + source). */
  let batches = $derived.by(() => {
    const out: {
      key: string;
      time: number;
      source: string;
      action: string;
      items: JournalEntry[];
    }[] = [];
    for (const e of entries) {
      const last = out[out.length - 1];
      if (last && last.time === e.time && last.source === e.source && last.action === e.action)
        last.items.push(e);
      else
        out.push({
          key: `${e.time}-${out.length}`,
          time: e.time,
          source: e.source,
          action: e.action,
          items: [e],
        });
    }
    return out;
  });

  const SOURCE: Record<string, string> = {
    clean: "Clean up",
    explorer: "Explorer",
    duplicates: "Duplicates",
  };

  function when(t: number) {
    return new Date(t * 1000).toLocaleString(undefined, {
      dateStyle: "medium",
      timeStyle: "short",
    });
  }

  async function openLog() {
    try {
      await api.openJournal();
    } catch (e) {
      error = String(e);
    }
  }
</script>

<section class="history">
  <header class="head">
    <div>
      <h1>History</h1>
      <p class="muted">Everything diskwise moved to the {trashName}, simulated or refused.</p>
    </div>
    <button class="btn" onclick={openLog} disabled={!entries.length}>Show log file</button>
  </header>

  {#if error}<p class="error" role="alert">{error}</p>{/if}

  <div class="body">
    {#if !entries.length}
      <div class="empty muted">Nothing has been cleaned yet.</div>
    {/if}
    {#each batches as b (b.key)}
      {@const ok = b.items.filter((i) => i.ok)}
      <section class="batch">
        <h2>
          {when(b.time)}
          <span class="faint">
            {SOURCE[b.source] ?? b.source}{b.action === "dry-run" ? ", dry run" : ""}
          </span>
        </h2>
        <p class="sum">
          {#if b.action === "dry-run"}
            {count(ok.length)} items would have been moved
          {:else}
            {bytes(ok.reduce((s, i) => s + i.size, 0))} moved in {count(ok.length)} items
          {/if}
          {#if ok.length < b.items.length}<span class="bad">
              , {count(b.items.length - ok.length)} refused or failed
            </span>{/if}
        </p>
        <ul>
          {#each b.items.slice(0, 50) as e, i (i)}
            <li class:bad={!e.ok}>
              <span class="p" title={e.path}>{tildify(e.path, home)}</span>
              <span class="s">{e.ok ? bytes(e.size) : e.error}</span>
            </li>
          {/each}
          {#if b.items.length > 50}<li class="faint">and {count(b.items.length - 50)} more</li>{/if}
        </ul>
      </section>
    {/each}
  </div>
</section>

<style>
  .history {
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr);
    height: 100%;
    padding: 0 14px 14px;
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    padding: 8px 6px 18px;
  }
  h1 {
    margin: 0;
    font-size: var(--fs-xl);
    font-weight: 600;
  }
  .head p {
    margin: 2px 0 0;
  }
  .body {
    overflow: auto;
    min-height: 0;
    border-radius: var(--r-l);
    background: var(--panel);
    padding: 4px 20px 16px;
  }
  .batch {
    padding: 14px 0;
  }
  .batch + .batch {
    border-top: 1px solid var(--line);
  }
  h2 {
    margin: 0;
    font-size: var(--fs-m);
    font-weight: 600;
  }
  h2 .faint {
    font-weight: 400;
    margin-left: 8px;
  }
  .sum {
    margin: 2px 0 8px;
    color: var(--text-2);
    font-size: var(--fs-s);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    font-size: var(--fs-s);
  }
  li {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 2px 0;
  }
  .p {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    user-select: text;
    -webkit-user-select: text;
  }
  .s {
    flex: none;
    color: var(--text-2);
    max-width: 50%;
    text-align: right;
  }
  .bad,
  .bad .s {
    color: var(--danger);
  }
  .empty {
    padding: 48px 0;
    text-align: center;
  }
  .error {
    color: var(--danger);
  }
</style>
