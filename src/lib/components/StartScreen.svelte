<script lang="ts">
  import type { Target } from "$lib/types";
  import type { RecentScan } from "$lib/recentScans";
  import { bytes } from "$lib/format";
  import Logo from "./Logo.svelte";

  interface Props {
    targets: Target[];
    recent: RecentScan[];
    error: string | null;
    onscan: (path: string) => void;
    onpick: () => void;
  }
  let { targets, recent, error, onscan, onpick }: Props = $props();
</script>

<section class="start">
  <div class="inner">
    <Logo size={44} />
    <h1>See what fills your disk</h1>
    <p class="lead muted">
      diskwise maps every folder by size, then helps you clear caches and leftovers safely.
    </p>

    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}

    <div class="targets">
      {#each targets as t (t.path)}
        <button class="target" onclick={() => onscan(t.path)}>
          <span class="t-label">{t.label}</span>
          <span class="t-path faint">{t.path}</span>
        </button>
      {/each}
      <button class="target" onclick={onpick}>
        <span class="t-label">Choose a folder…</span>
        <span class="t-path faint">Any folder or external drive</span>
      </button>
    </div>

    {#if recent.length}
      <h2>Recent scans</h2>
      <div class="targets">
        {#each recent as scan (scan.path)}
          <button class="target" onclick={() => onscan(scan.path)}>
            <span class="t-path t-label" title={scan.path}>{scan.path}</span>
            <span class="details faint">
              {bytes(scan.size)} · {new Date(scan.scannedAt).toLocaleDateString()}
            </span>
          </button>
        {/each}
      </div>
    {/if}

    <p class="promise faint">
      Scanning only reads. Nothing is removed until you review a list and confirm it, and removed
      items go to the Trash so you can put them back.
    </p>
  </div>
</section>

<style>
  .start {
    height: 100%;
    display: grid;
    place-items: center;
    padding: 32px;
    overflow: auto;
  }
  .inner {
    width: min(560px, 100%);
  }
  h1 {
    font-size: var(--fs-hero);
    line-height: 1.05;
    font-weight: 600;
    letter-spacing: -0.02em;
    margin: 22px 0 12px;
  }
  .lead {
    font-size: var(--fs-l);
    margin: 0 0 28px;
    max-width: 46ch;
  }
  h2 {
    font-size: var(--fs-m);
    margin: 20px 0 8px;
  }
  .details {
    flex-shrink: 0;
    font-size: var(--fs-s);
  }
  .targets {
    display: grid;
    gap: 8px;
  }
  .target {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 16px;
    text-align: left;
    padding: 14px 16px;
    border-radius: var(--r-l);
    border: 1px solid var(--line);
    background: var(--panel);
    cursor: pointer;
  }
  .target:hover {
    border-color: var(--text-3);
  }
  .t-label {
    font-weight: 600;
    font-size: var(--fs-m);
  }
  .t-path {
    font-size: var(--fs-s);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .promise {
    margin-top: 22px;
    font-size: var(--fs-s);
    max-width: 52ch;
  }
  .error {
    color: var(--danger);
    font-weight: 500;
  }
</style>
