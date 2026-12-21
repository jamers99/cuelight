<script lang="ts">
  // Top-down sketch of the stage. Each light glows in the color and brightness
  // it is putting out (read back from the DMX values), with a soft pool of
  // light on the floor in front of it. Gradients only, no blur filters, so it
  // stays smooth in Tauri's WebKit.
  import { conn } from './connection.svelte';
  import { selection } from './selection.svelte';
  import { beamSpot, hasColor, groupNames } from './lights';
  import type { Light, SimLight } from './types';

  // pick: click to pick lights. place: drag lights to move them (setup).
  // view: look only (show mode). fill: take the height the parent gives it
  // (flex) instead of the drawing's own shape.
  let { mode = 'pick', fill = false }: { mode?: 'pick' | 'place' | 'view'; fill?: boolean } = $props();
  const editable = $derived(mode !== 'view');

  const W = 1000;
  const H = 540;
  const FLOOR_TOP = 30;
  const FLOOR_BOTTOM = 400;

  const stateLights = $derived(conn.state?.show.lights ?? []);
  const info = $derived(conn.state?.info ?? {});
  // While dragging a light or its beam, it follows the pointer before the
  // engine hears.
  type Drag = { id: string; what: 'light' | 'beam'; x: number; y: number; moved: boolean };
  let dragging = $state<Drag | null>(null);
  const lights = $derived(
    dragging
      ? stateLights.map((l) => {
          const d = dragging!;
          if (l.id !== d.id) return l;
          return d.what === 'light' ? { ...l, x: d.x, y: d.y } : { ...l, beam: { x: d.x, y: d.y } };
        })
      : stateLights,
  );
  let svgEl = $state<SVGSVGElement | null>(null);
  const sims = $derived(new Map((conn.frame?.lights ?? []).map((s) => [s.id, s])));
  const live = $derived(new Set(conn.state?.live ?? []));

  function sim(id: string): SimLight {
    return sims.get(id) ?? { id, r: 0, g: 0, b: 0, intensity: 0, strobe: false };
  }

  function pos(l: Light) {
    return { x: l.x * W, y: FLOOR_TOP + l.y * (FLOOR_BOTTOM - FLOOR_TOP) + 50 };
  }

  // Where the pool of light sits on the floor.
  function beamPos(l: Light) {
    const b = beamSpot(l);
    return { x: b.x * W, y: FLOOR_TOP + b.y * (FLOOR_BOTTOM - FLOOR_TOP) };
  }

  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

  function toStage(e: PointerEvent, what: Drag['what']) {
    const m = svgEl?.getScreenCTM();
    if (!svgEl || !m) return null;
    const pt = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
    // A light's circle sits 50 below its spot; a beam's spot is the pool itself.
    const lift = what === 'light' ? 50 : 0;
    return {
      x: clamp(pt.x / W, 0.03, 0.97),
      y: clamp((pt.y - lift - FLOOR_TOP) / (FLOOR_BOTTOM - FLOOR_TOP), 0, 1),
    };
  }

  function down(e: PointerEvent, l: Light, what: Drag['what'] = 'light') {
    if (mode !== 'place' || e.button !== 0) return;
    e.stopPropagation();
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    const start = what === 'light' ? { x: l.x, y: l.y } : beamSpot(l);
    if (what === 'beam') selection.set([l.id]);
    dragging = { id: l.id, what, ...start, moved: false };
  }

  function move(e: PointerEvent) {
    if (!dragging) return;
    const p = toStage(e, dragging.what);
    if (p) dragging = { ...dragging, ...p, moved: true };
  }

  const round = (v: number) => Math.round(v * 1000) / 1000;

  function up() {
    const d = dragging;
    dragging = null;
    if (!d?.moved) return;
    if (d.what === 'light') conn.send({ type: 'update_light', id: d.id, x: round(d.x), y: round(d.y) });
    else conn.send({ type: 'update_light', id: d.id, beam: { x: round(d.x), y: round(d.y) } });
  }

  function resetBeam(l: Light) {
    if (mode === 'place' && l.beam) conn.send({ type: 'update_light', id: l.id, reset_beam: true });
  }

  function rgb(s: SimLight) {
    return `rgb(${s.r}, ${s.g}, ${s.b})`;
  }

  function pick(e: MouseEvent, id: string) {
    if (!editable) return;
    if (mode === 'place') selection.set([id]);
    else selection.toggle(id, e.shiftKey || e.ctrlKey || e.metaKey);
  }

  // One bar per group, drawn under its lights.
  const bars = $derived(
    groupNames(lights)
      .map((g) => lights.filter((l) => l.group === g))
      .filter((ls) => ls.length > 1),
  );
</script>

<div class={['lcd screen', { fill }]}>
<svg bind:this={svgEl} viewBox="0 0 {W} {H}" class={['stage', { placing: mode === 'place' }]} role="img" aria-label="Stage view">
  <defs>
    {#each lights as l (l.id)}
      {const s = $derived(sim(l.id))}
      <radialGradient id="pool-{l.id}" cx="50%" cy="50%" r="50%">
        <stop offset="0%" stop-color={rgb(s)} stop-opacity={0.85 * s.intensity} />
        <stop offset="55%" stop-color={rgb(s)} stop-opacity={0.35 * s.intensity} />
        <stop offset="100%" stop-color={rgb(s)} stop-opacity="0" />
      </radialGradient>
      <radialGradient id="lens-{l.id}" cx="50%" cy="50%" r="50%">
        <stop offset="0%" stop-color="white" stop-opacity={s.intensity} />
        <stop offset="45%" stop-color={rgb(s)} stop-opacity={Math.min(1, 0.25 + s.intensity)} />
        <stop offset="100%" stop-color={rgb(s)} stop-opacity={0.15 + 0.5 * s.intensity} />
      </radialGradient>
    {/each}
  </defs>

  <!-- Stage floor -->
  <rect x="20" y={FLOOR_TOP} width={W - 40} height={FLOOR_BOTTOM - FLOOR_TOP} rx="4" class="floor" />
  <text x={W / 2} y={FLOOR_TOP + 24} class="mark upstage">Back of stage</text>
  <text x={W / 2} y={H - 8} class="mark">Audience</text>

  <!-- Pools of light on the floor, where each beam lands -->
  <g style="mix-blend-mode: screen">
    {#each lights as l (l.id)}
      {const b = $derived(beamPos(l))}
      {const wide = $derived(!hasColor(l, info))}
      <ellipse
        cx={b.x}
        cy={b.y}
        rx={wide ? 150 : 95}
        ry={wide ? 150 : 120}
        fill="url(#pool-{l.id})"
        class={{ strobe: sim(l.id).strobe }}
      />
    {/each}
  </g>

  <!-- In setup, a line from each light to where its beam lands -->
  {#if mode === 'place'}
    {#each lights as l (l.id)}
      {const p = $derived(pos(l))}
      {const b = $derived(beamPos(l))}
      <line x1={p.x} y1={p.y} x2={b.x} y2={b.y} class={['aim', { selected: selection.has(l.id) }]} />
    {/each}
  {/if}

  <!-- Stands or bars, one per group -->
  {#each bars as group}
    {const xs = $derived(group.map((l) => l.x * W))}
    {const y = $derived(group.reduce((sum, l) => sum + pos(l).y, 0) / group.length)}
    <line x1={Math.min(...xs) - 30} x2={Math.max(...xs) + 30} y1={y} y2={y} class="bar" />
  {/each}

  <!-- The lights -->
  {#each lights as l (l.id)}
    {const p = $derived(pos(l))}
    {const s = $derived(sim(l.id))}
    <!-- Names break at commas. Near an edge they also break at spaces, to
         stay narrow, and the label moves in just enough to stay on the
         stage. Half widths are estimated from the mono type (each letter is
         0.6em): 14px names, 12.5px "ch N · 100%" lines. -->
    {const half = $derived((ps: string[], addr: string) =>
      Math.max(addr.length * 12.5, ...ps.map((t) => t.length * 14)) * 0.3 + 4)}
    {const addr = $derived(`ch ${l.address} · 100%`)}
    {const byComma = $derived(l.name.split(', '))}
    {const commaHalf = $derived(half(byComma, addr))}
    {const parts = $derived(p.x < commaHalf || p.x > W - commaHalf ? l.name.split(/,? /) : byComma)}
    {const h = $derived(parts === byComma ? commaHalf : half(parts, addr))}
    {const tx = $derived(clamp(p.x, h, W - h) - p.x)}
    <g
      class={['light', { selected: selection.has(l.id), editable, dragging: dragging?.id === l.id }]}
      data-light={l.id}
      data-intensity={s.intensity.toFixed(3)}
      data-color="{s.r},{s.g},{s.b}"
      transform="translate({p.x} {p.y})"
      onclick={(e) => pick(e, l.id)}
      onpointerdown={(e) => down(e, l)}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={() => (dragging = null)}
      role="button"
      tabindex="-1"
      aria-label={l.name}
      onkeydown={() => {}}
    >
      <rect x="-28" y="-28" width="56" height="56" rx="10" class="ring" />
      <circle r="22" fill="url(#lens-{l.id})" class={['lens', { strobe: s.strobe }]} />
      {#if live.has(l.id)}
        <circle r="6" cx="22" cy="-22" class="live-dot" />
      {/if}
      <text y="50" class="name">
        {#each parts as part, i}
          <tspan x={tx} dy={i === 0 ? 0 : 16}>{part}</tspan>
        {/each}
      </text>
      <text x={tx} y={68 + (parts.length - 1) * 16} class="addr">ch {l.address} · {Math.round(s.intensity * 100)}%</text>
    </g>
  {/each}

  <!-- In setup, a handle on each beam to aim it -->
  {#if mode === 'place'}
    {#each lights as l (l.id)}
      {const b = $derived(beamPos(l))}
      <g
        class={['beam-handle', { selected: selection.has(l.id), set: !!l.beam, dragging: dragging?.id === l.id && dragging.what === 'beam' }]}
        data-beam={l.id}
        transform="translate({b.x} {b.y})"
        onpointerdown={(e) => down(e, l, 'beam')}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={() => (dragging = null)}
        ondblclick={() => resetBeam(l)}
        role="button"
        tabindex="-1"
        aria-label="Aim {l.name}"
        onkeydown={() => {}}
      >
        <title>Drag to aim {l.name}{l.beam ? '. Double-click to put it back.' : ''}</title>
        <circle r="18" class="hit" />
        <circle r="11" class="ring" />
        <line x1="-6" x2="6" y1="0" y2="0" />
        <line x1="0" x2="0" y1="-6" y2="6" />
      </g>
    {/each}
  {/if}
</svg>
</div>

<style>
  /* The display the stage is drawn on, with a dot grid like a plot. */
  .screen {
    position: relative;
    overflow: hidden;
    background-image: radial-gradient(circle, #1c2320 1.2px, transparent 1.6px);
    background-size: 20px 20px;
  }
  .fill {
    flex: 1;
    min-height: 240px;
  }
  .stage {
    width: 100%;
    height: auto;
    display: block;
    user-select: none;
  }
  .fill .stage {
    position: absolute;
    inset: 0;
    height: 100%;
  }
  .placing {
    touch-action: none;
  }
  .floor {
    fill: none;
    stroke: #26302b;
  }
  .mark {
    fill: var(--lcd-dim);
    font-family: var(--font-mono);
    font-size: 14px;
    text-anchor: middle;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .bar {
    stroke: #26302b;
    stroke-width: 5;
    stroke-linecap: round;
  }
  .light.editable {
    cursor: pointer;
  }
  .placing .light {
    cursor: grab;
  }
  .light.dragging {
    cursor: grabbing;
  }
  .aim {
    stroke: #3a3f48;
    stroke-width: 1.5;
    stroke-dasharray: 4 6;
  }
  .aim.selected {
    stroke: var(--accent);
    opacity: 0.7;
  }
  .beam-handle {
    cursor: grab;
  }
  .beam-handle.dragging {
    cursor: grabbing;
  }
  .beam-handle .hit {
    fill: transparent;
  }
  .beam-handle .ring {
    fill: #0b0c0fcc;
    stroke: #4a505a;
    stroke-width: 1.5;
  }
  .beam-handle line {
    stroke: var(--text-2);
    stroke-width: 1.5;
    stroke-linecap: round;
  }
  .beam-handle.selected .ring {
    stroke: var(--accent);
    stroke-width: 2;
  }
  .beam-handle.selected line {
    stroke: var(--accent);
  }
  .ring {
    fill: #1a1d1c;
    stroke: #333936;
    stroke-width: 2;
  }
  .light.selected .ring {
    stroke: var(--accent);
    stroke-width: 4;
  }
  .lens {
    stroke: #00000055;
  }
  .live-dot {
    fill: var(--warn);
    stroke: var(--lcd);
    stroke-width: 2;
  }
  .name {
    fill: var(--lcd-text);
    font-family: var(--font-mono);
    font-size: 14px;
    text-anchor: middle;
  }
  .light.selected .name {
    fill: #ffb08a;
  }
  .addr {
    fill: var(--lcd-dim);
    font-family: var(--font-mono);
    font-size: 12.5px;
    text-anchor: middle;
  }
  .strobe {
    animation: strobe 0.12s steps(2, jump-none) infinite;
  }
  @keyframes strobe {
    from {
      opacity: 1;
    }
    to {
      opacity: 0.1;
    }
  }
</style>
