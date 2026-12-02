<script lang="ts">
  import type { ScanProgress } from "$lib/types";
  import { bytes, count } from "$lib/format";

  interface Props {
    path: string;
    progress: ScanProgress;
    oncancel: () => void;
  }
  let { path, progress, oncancel }: Props = $props();
</script>

<section class="scan" aria-live="polite">
  <div class="inner">
    <p class="muted">Scanning {path}</p>
    <div class="big">{bytes(progress.bytes)}</div>
    <div class="bar" aria-hidden="true"><span></span></div>
    <dl>
      <div>
        <dt class="faint">Files</dt>
        <dd>{count(progress.files)}</dd>
      </div>
      <div>
        <dt class="faint">Folders</dt>
        <dd>{count(progress.dirs)}</dd>
      </div>
      <div>
        <dt class="faint">Skipped</dt>
        <dd title="Folders diskwise is not allowed to read">{count(progress.errors)}</dd>
      </div>
    </dl>
    <button class="btn" onclick={oncancel}>Stop scan <kbd>Esc</kbd></button>
  </div>
</section>

<style>
  .scan {
    height: 100%;
    display: grid;
    place-items: center;
    padding: 32px;
  }
  .inner {
    width: min(460px, 100%);
  }
  .big {
    font-size: 64px;
    font-weight: 600;
    letter-spacing: -0.03em;
    line-height: 1;
    margin: 10px 0 18px;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--line);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    width: 30%;
    border-radius: 2px;
    background: var(--k-video);
    animation: slide 1.3s ease-in-out infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
  dl {
    display: flex;
    gap: 32px;
    margin: 20px 0 26px;
  }
  dt {
    font-size: var(--fs-s);
  }
  dd {
    margin: 0;
    font-size: var(--fs-l);
    font-weight: 500;
  }
  kbd {
    font: inherit;
    font-size: var(--fs-xs);
    color: var(--text-3);
    border: 1px solid var(--line);
    border-radius: 4px;
    padding: 0 4px;
  }
</style>
