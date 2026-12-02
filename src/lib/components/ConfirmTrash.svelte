<script lang="ts">
  import type { TrashReport, TrashRequest } from "$lib/types";
  import { api } from "$lib/api";
  import { bytes, count, tildify } from "$lib/format";
  import { trashName } from "$lib/platform";
  import ShareCard from "./ShareCard.svelte";

  interface Props {
    request: TrashRequest;
    home: string | null;
    dryRun: boolean;
    onclose: (report: TrashReport | null) => void;
    ondryrun: (v: boolean) => void;
  }
  let { request, home, dryRun, onclose, ondryrun }: Props = $props();

  let busy = $state(false);
  let report = $state<TrashReport | null>(null);
  let error = $state<string | null>(null);
  let cancelBtn = $state<HTMLButtonElement>();

  let total = $derived(request.items.reduce((s, i) => s + i.size, 0));
  let n = $derived(request.items.length);
  const SHOWN = 300;

  $effect(() => {
    cancelBtn?.focus();
  });

  async function confirm() {
    busy = true;
    error = null;
    try {
      report = await api.trash(
        request.items.map((i) => i.path),
        request.source,
        dryRun,
      );
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function close() {
    if (!busy) onclose(report);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Escape") close();
  }

  let failures = $derived(report ? report.outcomes.filter((o) => !o.ok) : []);
</script>

<svelte:window {onkeydown} />

<div class="scrim" role="presentation" onclick={close}></div>
<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="confirm-title">
  {#if !report}
    <h2 id="confirm-title">
      Move {count(n)}
      {n === 1 ? "item" : "items"} to the {trashName}?
    </h2>
    <p class="muted">
      {bytes(total)} will be moved to the {trashName}. You can put anything back from there until
      you empty it.
    </p>

    <ul class="paths" aria-label="Items that will be moved">
      {#each request.items.slice(0, SHOWN) as item (item.path)}
        <li>
          <span class="p" title={item.path}><bdi>{tildify(item.path, home)}</bdi></span>
          <span class="s">{bytes(item.size)}</span>
        </li>
      {/each}
      {#if n > SHOWN}
        <li class="faint">and {count(n - SHOWN)} more</li>
      {/if}
    </ul>

    <label class="dry">
      <input type="checkbox" checked={dryRun} onchange={(e) => ondryrun(e.currentTarget.checked)} />
      <span>
        Dry run
        <span class="faint">— only write the log, change nothing</span>
      </span>
    </label>

    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="buttons">
      <button class="btn" bind:this={cancelBtn} onclick={close} disabled={busy}>Cancel</button>
      <button class="btn primary" onclick={confirm} disabled={busy || n === 0}>
        {#if busy}Moving…{:else if dryRun}Simulate{:else}Move to {trashName}{/if}
      </button>
    </div>
  {:else}
    <h2 id="confirm-title">
      {#if report.dryRun}Dry run finished{:else if report.moved === 0}Nothing was moved{:else}Done{/if}
    </h2>
    {#if report.dryRun}
      <p class="muted">
        {count(report.moved)} items would have been moved. Nothing changed; the log has the details.
      </p>
    {:else}
      <div class="freed">{bytes(report.freed)}</div>
      <p class="muted">
        freed by moving {count(report.moved)}
        {report.moved === 1 ? "item" : "items"} to the {trashName}. Empty the {trashName} to get the space
        back on disk.
      </p>
    {/if}

    {#if failures.length}
      <details class="fails" open={failures.length < 6}>
        <summary>{count(failures.length)} couldn't be moved</summary>
        <ul class="paths">
          {#each failures as f (f.path)}
            <li>
              <span class="p" title={f.path}><bdi>{tildify(f.path, home)}</bdi></span>
              <span class="s err">{f.error}</span>
            </li>
          {/each}
        </ul>
      </details>
    {/if}

    {#if !report.dryRun && report.freed > 0}
      <ShareCard freed={report.freed} />
    {/if}

    <div class="buttons">
      <button class="btn primary" onclick={close}>Done</button>
    </div>
  {/if}
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgb(10 14 20 / 0.42);
    z-index: 20;
  }
  .dialog {
    position: fixed;
    z-index: 21;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    width: min(620px, calc(100vw - 48px));
    max-height: calc(100vh - 64px);
    overflow: auto;
    padding: 24px;
    border-radius: var(--r-l);
    background: var(--panel);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-pop);
    animation: rise 160ms ease-out;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translate(-50%, calc(-50% + 8px));
    }
  }
  h2 {
    margin: 0 0 6px;
    font-size: var(--fs-xl);
    font-weight: 600;
    letter-spacing: -0.015em;
  }
  p {
    margin: 0 0 14px;
    max-width: 60ch;
  }
  .paths {
    list-style: none;
    margin: 0 0 16px;
    padding: 6px 0;
    max-height: 260px;
    overflow: auto;
    border-radius: var(--r-m);
    background: var(--panel-2);
    font-size: var(--fs-s);
    user-select: text;
    -webkit-user-select: text;
  }
  .paths li {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 4px 12px;
  }
  .p {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }
  .s {
    flex: none;
    color: var(--text-2);
  }
  .err {
    color: var(--danger);
    flex: 0 1 50%;
    text-align: right;
  }
  .dry {
    display: flex;
    gap: 8px;
    align-items: center;
    font-size: var(--fs-s);
    cursor: pointer;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
  .freed {
    font-size: 56px;
    font-weight: 600;
    letter-spacing: -0.03em;
    line-height: 1.05;
    margin: 6px 0 4px;
  }
  .fails summary {
    cursor: pointer;
    color: var(--danger);
    margin-bottom: 8px;
    font-weight: 500;
  }
  .error {
    color: var(--danger);
  }
</style>
