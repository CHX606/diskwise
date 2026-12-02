<script lang="ts">
  import { hierarchy, treemap, treemapSquarify, type HierarchyRectangularNode } from "d3-hierarchy";
  import type { View, ViewNode, Kind, Rect } from "$lib/types";
  import { readKindColors, textOn, mix, KIND_LABEL } from "$lib/kinds";
  import { bytes, count, percent } from "$lib/format";

  interface Props {
    view: View;
    selectedId: number | null;
    /** Rect (in this component's coordinates) the new view grows out of. */
    zoomFrom?: Rect | null;
    /** Id of the previous root; the new view zooms out from its rect. */
    zoomOutOf?: number | null;
    theme: string;
    onselect: (node: ViewNode | null) => void;
    onopen: (id: number, from: Rect) => void;
    onup: () => void;
  }

  let {
    view,
    selectedId,
    zoomFrom = null,
    zoomOutOf = null,
    theme,
    onselect,
    onopen,
    onup,
  }: Props = $props();

  type N = HierarchyRectangularNode<ViewNode>;

  let wrap: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let width = $state(0);
  let height = $state(0);
  let hovered = $state<N | null>(null);
  let mouse = $state({ x: 0, y: 0 });
  let nodes: N[] = [];
  let anim = { t: 1, from: null as null | { sx: number; sy: number; tx: number; ty: number } };
  const HEADER = 19;
  const reduceMotion =
    typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  function layout(v: View, w: number, h: number): N[] {
    const root = hierarchy<ViewNode>(v.root, (d) => (d.children.length ? d.children : null))
      .sum((d) => (d.children.length ? 0 : Math.max(d.size, 1)))
      .sort((a, b) => (b.value ?? 0) - (a.value ?? 0));
    const tm = treemap<ViewNode>()
      .tile(treemapSquarify.ratio(1.25))
      .size([w, h])
      .paddingInner(2)
      .paddingOuter((n) => (n.depth === 0 ? 0 : 3))
      .paddingTop((n) => {
        if (n.depth === 0) return 0;
        const big = n.x1 - n.x0 > 56 && n.y1 - n.y0 > HEADER * 2.2;
        return big ? HEADER : 3;
      });
    return tm(root).descendants();
  }

  function isContainer(n: N) {
    return !!n.children && n.children.length > 0;
  }

  /** Files: their kind colour. Folders drawn as one tile: a lighter tint of
      the kind that fills them most, so a folder of videos still reads as video. */
  function fillFor(n: N, colors: Record<Kind, string>, surface: string) {
    const d = n.data;
    if (d.kind === "dir") return mix(colors[d.dominant] ?? colors.other, surface, 0.42);
    return colors[d.kind] ?? colors.other;
  }

  function draw() {
    if (!canvas || !width || !height) return;
    const dpr = window.devicePixelRatio || 1;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const css = getComputedStyle(wrap);
    const colors = readKindColors(wrap);
    const surface = css.getPropertyValue("--surface").trim();
    const frame = css.getPropertyValue("--frame").trim();
    const text = css.getPropertyValue("--text").trim();
    const text2 = css.getPropertyValue("--text-2").trim();
    const focus = css.getPropertyValue("--focus").trim();

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = surface;
    ctx.fillRect(0, 0, width, height);

    if (anim.from && anim.t < 1) {
      const e = 1 - Math.pow(1 - anim.t, 3);
      const f = anim.from;
      const sx = f.sx + (1 - f.sx) * e;
      const sy = f.sy + (1 - f.sy) * e;
      const tx = f.tx * (1 - e);
      const ty = f.ty * (1 - e);
      ctx.setTransform(dpr * sx, 0, 0, dpr * sy, dpr * tx, dpr * ty);
      ctx.globalAlpha = 0.35 + 0.65 * e;
    }

    ctx.textBaseline = "middle";
    for (const n of nodes) {
      if (n.depth === 0) continue;
      const w = n.x1 - n.x0;
      const h = n.y1 - n.y0;
      if (w < 0.5 || h < 0.5) continue;
      if (isContainer(n)) {
        ctx.fillStyle = frame;
        roundRect(ctx, n.x0, n.y0, w, h, 4);
        ctx.fill();
        if (w > 56 && h > HEADER * 2.2) {
          ctx.font = `500 11.5px ${css.getPropertyValue("--font")}`;
          ctx.fillStyle = text;
          const sz = bytes(n.data.size);
          const label = fit(ctx, n.data.name, w - 16 - ctx.measureText(sz).width - 8);
          ctx.fillText(label, n.x0 + 7, n.y0 + HEADER / 2 + 1);
          ctx.fillStyle = text2;
          ctx.textAlign = "right";
          ctx.fillText(sz, n.x1 - 7, n.y0 + HEADER / 2 + 1);
          ctx.textAlign = "left";
        }
      } else {
        const fill = fillFor(n, colors, surface);
        ctx.fillStyle = fill;
        roundRect(ctx, n.x0, n.y0, w, h, Math.min(3, w / 3, h / 3));
        ctx.fill();
        if (n.data.id === null) hatch(ctx, n, surface);
        if (n.data.kind === "dir") folderTab(ctx, n, textOn(fill));
        if (w > 64 && h > 30) {
          ctx.fillStyle = textOn(fill);
          ctx.font = `500 12px ${css.getPropertyValue("--font")}`;
          ctx.fillText(fit(ctx, n.data.name, w - 14), n.x0 + 7, n.y0 + 13);
          ctx.globalAlpha *= 0.82;
          ctx.font = `400 11.5px ${css.getPropertyValue("--font")}`;
          ctx.fillText(bytes(n.data.size), n.x0 + 7, n.y0 + 28);
          ctx.globalAlpha = anim.from && anim.t < 1 ? ctx.globalAlpha / 0.82 : 1;
        }
      }
    }
    ctx.globalAlpha = 1;

    const outline = (n: N | null | undefined, color: string, lw: number) => {
      if (!n) return;
      ctx.strokeStyle = color;
      ctx.lineWidth = lw;
      roundRect(ctx, n.x0 + lw / 2, n.y0 + lw / 2, n.x1 - n.x0 - lw, n.y1 - n.y0 - lw, 4);
      ctx.stroke();
    };
    if (!anim.from || anim.t >= 1) {
      outline(hovered, text, 1.5);
      outline(
        nodes.find((n) => n.depth > 0 && n.data.id !== null && n.data.id === selectedId),
        focus,
        2.5,
      );
    }
  }

  /** A small folder tab in the corner marks tiles you can open. */
  function folderTab(ctx: CanvasRenderingContext2D, n: N, color: string) {
    const w = n.x1 - n.x0;
    const h = n.y1 - n.y0;
    if (w < 26 || h < 20) return;
    ctx.save();
    ctx.globalAlpha *= 0.55;
    ctx.fillStyle = color;
    const x = n.x1 - 18;
    const y = n.y0 + 7;
    ctx.beginPath();
    ctx.roundRect(x, y + 2, 11, 8, 1.5);
    ctx.roundRect(x, y, 5, 3, 1);
    ctx.fill();
    ctx.restore();
  }

  function hatch(ctx: CanvasRenderingContext2D, n: N, color: string) {
    ctx.save();
    ctx.beginPath();
    ctx.rect(n.x0, n.y0, n.x1 - n.x0, n.y1 - n.y0);
    ctx.clip();
    ctx.strokeStyle = color;
    ctx.globalAlpha = 0.28;
    ctx.lineWidth = 1;
    for (let x = n.x0 - (n.y1 - n.y0); x < n.x1; x += 6) {
      ctx.beginPath();
      ctx.moveTo(x, n.y1);
      ctx.lineTo(x + (n.y1 - n.y0), n.y0);
      ctx.stroke();
    }
    ctx.restore();
  }

  function roundRect(
    ctx: CanvasRenderingContext2D,
    x: number,
    y: number,
    w: number,
    h: number,
    r: number,
  ) {
    ctx.beginPath();
    ctx.roundRect(x, y, Math.max(0, w), Math.max(0, h), Math.max(0, r));
  }

  function fit(ctx: CanvasRenderingContext2D, s: string, max: number): string {
    if (max <= 8) return "";
    if (ctx.measureText(s).width <= max) return s;
    let lo = 0;
    let hi = s.length;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (ctx.measureText(s.slice(0, mid) + "…").width <= max) lo = mid;
      else hi = mid - 1;
    }
    return lo > 0 ? s.slice(0, lo) + "…" : "";
  }

  function hit(x: number, y: number): N | null {
    for (let i = nodes.length - 1; i >= 0; i--) {
      const n = nodes[i];
      if (n.depth > 0 && x >= n.x0 && x <= n.x1 && y >= n.y0 && y <= n.y1) return n;
    }
    return null;
  }

  /** The directory that a double-click on `n` should open. */
  function openTarget(n: N | null): N | null {
    let cur = n;
    while (cur && cur.depth > 0) {
      const d = cur.data;
      if (d.id !== null && d.kind === "dir") return cur;
      cur = cur.parent;
    }
    return null;
  }

  function rectOf(n: N): Rect {
    return { x: n.x0, y: n.y0, w: n.x1 - n.x0, h: n.y1 - n.y0 };
  }

  // Re-layout when the data or the size changes, and run the zoom animation.
  $effect(() => {
    const v = view;
    if (!width || !height) return;
    nodes = layout(v, width, height);
    hovered = null;
    let from: typeof anim.from = null;
    if (!reduceMotion && zoomFrom && zoomFrom.w > 0) {
      from = { sx: zoomFrom.w / width, sy: zoomFrom.h / height, tx: zoomFrom.x, ty: zoomFrom.y };
    } else if (!reduceMotion && zoomOutOf !== null) {
      const old = nodes.find((n) => n.data.id === zoomOutOf && n.depth > 0);
      if (old) {
        const r = rectOf(old);
        const sx = width / Math.max(r.w, 1);
        const sy = height / Math.max(r.h, 1);
        from = { sx, sy, tx: -r.x * sx, ty: -r.y * sy };
      }
    }
    if (from) {
      anim = { t: 0, from };
      const start = performance.now();
      const step = (now: number) => {
        anim.t = Math.min(1, (now - start) / 260);
        draw();
        if (anim.t < 1) requestAnimationFrame(step);
      };
      requestAnimationFrame(step);
    } else {
      anim = { t: 1, from: null };
      draw();
    }
  });

  // Redraw on hover/selection/theme changes.
  $effect(() => {
    void hovered;
    void selectedId;
    void theme;
    draw();
  });

  $effect(() => {
    const ro = new ResizeObserver(([e]) => {
      const r = e.contentRect;
      width = Math.floor(r.width);
      height = Math.floor(r.height);
      const dpr = window.devicePixelRatio || 1;
      canvas.width = width * dpr;
      canvas.height = height * dpr;
    });
    ro.observe(wrap);
    return () => ro.disconnect();
  });

  function pos(e: MouseEvent) {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  function onmove(e: MouseEvent) {
    const p = pos(e);
    mouse = p;
    const n = hit(p.x, p.y);
    if (n !== hovered) hovered = n;
  }

  function onclick(e: MouseEvent) {
    const p = pos(e);
    const n = hit(p.x, p.y);
    onselect(n && n.data.id !== null ? n.data : null);
  }

  function ondblclick(e: MouseEvent) {
    const p = pos(e);
    const target = openTarget(hit(p.x, p.y));
    if (target && target.data.id !== null) onopen(target.data.id, rectOf(target));
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Backspace" || (e.key === "ArrowUp" && (e.altKey || e.metaKey))) {
      e.preventDefault();
      onup();
    } else if (e.key === "Enter" && selectedId !== null) {
      const n = nodes.find((x) => x.data.id === selectedId && x.depth > 0);
      const t = n && openTarget(n);
      if (t && t.data.id !== null) onopen(t.data.id, rectOf(t));
    } else if (e.key === "Escape") {
      onselect(null);
    }
  }

  let tip = $derived.by(() => {
    if (!hovered) return null;
    const d = hovered.data;
    const share = view.root.size ? d.size / view.root.size : 0;
    const left = Math.min(mouse.x + 16, Math.max(0, width - 250));
    const top = mouse.y + 18 > height - 90 ? mouse.y - 92 : mouse.y + 18;
    return { d, share, left, top };
  });
</script>

<!-- The treemap is one composite widget (role=application) with its own keys.
     The "Largest here" list next to it is the plain keyboard/screen-reader path. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<div
  class="wrap"
  bind:this={wrap}
  tabindex="0"
  role="application"
  aria-label="Treemap of {view.path}. Double-click or press Enter to open a folder, Backspace to go up."
  {onkeydown}
>
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <canvas
    bind:this={canvas}
    style:width="{width}px"
    style:height="{height}px"
    aria-hidden="true"
    onmousemove={onmove}
    onmouseleave={() => (hovered = null)}
    {onclick}
    {ondblclick}
  ></canvas>
  {#if tip}
    <div class="tip" style:left="{tip.left}px" style:top="{tip.top}px">
      <div class="tip-name">{tip.d.name}</div>
      <div class="tip-size">
        {bytes(tip.d.size)} <span class="faint">· {percent(tip.share)} of this folder</span>
      </div>
      <div class="faint">
        {#if tip.d.kind === "dir"}
          {count(tip.d.items)} files · double-click to open
        {:else if tip.d.id === null}
          {count(tip.d.merged)} items too small to draw
        {:else}
          {KIND_LABEL[tip.d.kind]}
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    border-radius: var(--r-l);
    background: var(--surface);
  }
  canvas {
    display: block;
    cursor: default;
  }
  .wrap:focus-visible {
    outline-offset: -2px;
  }
  .tip {
    position: absolute;
    pointer-events: none;
    min-width: 180px;
    max-width: 260px;
    padding: 9px 11px;
    border-radius: var(--r-m);
    background: var(--panel);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-pop);
    font-size: var(--fs-s);
    line-height: 1.35;
    z-index: 5;
  }
  .tip-name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tip-size {
    margin: 2px 0;
  }
</style>
