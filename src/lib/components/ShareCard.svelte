<script lang="ts">
  import { api } from "$lib/api";
  import { bytes } from "$lib/format";

  let { freed }: { freed: number } = $props();
  let saved = $state<string | null>(null);
  let error = $state<string | null>(null);

  /** Draw a 1200×630 card (social preview size) and return PNG bytes. */
  async function render(): Promise<Uint8Array> {
    const W = 1200;
    const H = 630;
    const c = document.createElement("canvas");
    c.width = W;
    c.height = H;
    const ctx = c.getContext("2d")!;
    await document.fonts.ready;

    ctx.fillStyle = "#12151a";
    ctx.fillRect(0, 0, W, H);

    // A treemap-like field of tiles on the right, in the app's kind colours.
    const tiles: [number, number, number, number, string][] = [
      [700, 0, 300, 400, "#338ced"],
      [1004, 0, 196, 250, "#e76624"],
      [1004, 254, 196, 146, "#00a888"],
      [700, 404, 160, 226, "#d28e05"],
      [864, 404, 136, 120, "#e24d8b"],
      [864, 528, 136, 102, "#9887ef"],
      [1004, 404, 196, 226, "#0aac23"],
    ];
    for (const [x, y, w, h, col] of tiles) {
      ctx.fillStyle = col;
      ctx.beginPath();
      ctx.roundRect(x + 4, y + 4, w - 8, h - 8, 10);
      ctx.fill();
    }
    const fade = ctx.createLinearGradient(640, 0, 900, 0);
    fade.addColorStop(0, "#12151a");
    fade.addColorStop(1, "rgba(18,21,26,0)");
    ctx.fillStyle = fade;
    ctx.fillRect(600, 0, 320, H);

    ctx.fillStyle = "#eceef2";
    ctx.font = '600 40px "IBM Plex Sans", sans-serif';
    ctx.fillText("I just freed", 72, 200);
    ctx.font = '600 150px "IBM Plex Sans", sans-serif';
    ctx.fillText(bytes(freed), 64, 350);
    ctx.fillStyle = "#a3aab6";
    ctx.font = '400 36px "IBM Plex Sans", sans-serif';
    ctx.fillText("of disk space with diskwise", 72, 420);
    ctx.font = '500 26px "IBM Plex Sans", sans-serif';
    ctx.fillText("Free and open source disk cleaner", 72, 560);

    const blob: Blob = await new Promise((r) => c.toBlob((b) => r(b!), "image/png"));
    return new Uint8Array(await blob.arrayBuffer());
  }

  async function save() {
    error = null;
    try {
      const data = await render();
      saved = await api.saveImage(data, "diskwise-freed.png");
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="share">
  <button class="btn" onclick={save}>Save a picture to share</button>
  {#if saved}<span class="faint">Saved.</span>{/if}
  {#if error}<span class="err">{error}</span>{/if}
</div>

<style>
  .share {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 8px;
    font-size: var(--fs-s);
  }
  .err {
    color: var(--danger);
  }
</style>
