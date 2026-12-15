<script lang="ts">
  // Top-down sketch of the stage. Each light glows in the color and brightness
  // it is putting out (read back from the DMX values), with a soft pool of
  // light on the floor in front of it. Gradients only, no blur filters, so it
  // stays smooth in Tauri's WebKit.
  import { conn } from './connection.svelte';
  import { selection } from './selection.svelte';
  import { hasColor, groupNames } from './lights';
  import type { Light, SimLight } from './types';

  // pick: click to pick lights. place: drag lights to move them (setup).
  // view: look only (show mode).
  let { mode = 'pick' }: { mode?: 'pick' | 'place' | 'view' } = $props();
  const editable = $derived(mode !== 'view');

  const W = 1000;
  const H = 540;
  const FLOOR_TOP = 30;
  const FLOOR_BOTTOM = 400;

  const stateLights = $derived(conn.state?.show.lights ?? []);
  const info = $derived(conn.state?.info ?? {});
  // While dragging, the light follows the pointer before the engine hears.
  let dragging = $state<{ id: string; x: number; y: number; moved: boolean } | null>(null);
  const lights = $derived(
    dragging ? stateLights.map((l) => (l.id === dragging!.id ? { ...l, x: dragging!.x, y: dragging!.y } : l)) : stateLights,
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

  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

  function toStage(e: PointerEvent) {
    const m = svgEl?.getScreenCTM();
    if (!svgEl || !m) return null;
    const pt = new DOMPoint(e.clientX, e.clientY).matrixTransform(m.inverse());
    return {
      x: clamp(pt.x / W, 0.03, 0.97),
      y: clamp((pt.y - 50 - FLOOR_TOP) / (FLOOR_BOTTOM - FLOOR_TOP), 0, 1),
    };
  }

  function down(e: PointerEvent, l: Light) {
    if (mode !== 'place' || e.button !== 0) return;
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    dragging = { id: l.id, x: l.x, y: l.y, moved: false };
  }

  function move(e: PointerEvent) {
    if (!dragging) return;
    const p = toStage(e);
    if (p) dragging = { ...dragging, ...p, moved: true };
  }

  function up() {
    const d = dragging;
    dragging = null;
    if (d?.moved) {
      conn.send({ type: 'update_light', id: d.id, x: Math.round(d.x * 1000) / 1000, y: Math.round(d.y * 1000) / 1000 });
    }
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

<svg bind:this={svgEl} viewBox="0 0 {W} {H}" class="stage" class:placing={mode === 'place'} role="img" aria-label="Stage view">
  <defs>
    {#each lights as l (l.id)}
      {@const s = sim(l.id)}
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
  <rect x="20" y={FLOOR_TOP} width={W - 40} height={FLOOR_BOTTOM - FLOOR_TOP} rx="14" class="floor" />
  <text x={W / 2} y={FLOOR_TOP + 24} class="label upstage">Back of stage</text>
  <text x={W / 2} y={H - 8} class="label">Audience</text>

  <!-- Pools of light on the floor, aimed upstage from each light -->
  <g style="mix-blend-mode: screen">
    {#each lights as l (l.id)}
      {@const p = pos(l)}
      {@const wide = !hasColor(l, info)}
      <ellipse
        cx={p.x + (0.5 - l.x) * 120}
        cy={Math.max(FLOOR_TOP + 110, p.y - 190)}
        rx={wide ? 150 : 95}
        ry={wide ? 150 : 120}
        fill="url(#pool-{l.id})"
        class:strobe={sim(l.id).strobe}
      />
    {/each}
  </g>

  <!-- Stands or bars, one per group -->
  {#each bars as group}
    {@const xs = group.map((l) => l.x * W)}
    {@const y = group.reduce((sum, l) => sum + pos(l).y, 0) / group.length}
    <line x1={Math.min(...xs) - 30} x2={Math.max(...xs) + 30} y1={y} y2={y} class="bar" />
  {/each}

  <!-- The lights -->
  {#each lights as l (l.id)}
    {@const p = pos(l)}
    {@const s = sim(l.id)}
    {@const parts = l.name.split(', ')}
    <g
      class="light"
      class:selected={selection.has(l.id)}
      class:editable
      class:dragging={dragging?.id === l.id}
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
      <circle r="30" class="ring" />
      <circle r="22" fill="url(#lens-{l.id})" class="lens" class:strobe={s.strobe} />
      {#if live.has(l.id)}
        <circle r="6" cx="22" cy="-22" class="live-dot" />
      {/if}
      <text y="50" class="name">
        {#each parts as part, i}
          <tspan x="0" dy={i === 0 ? 0 : 16}>{part}</tspan>
        {/each}
      </text>
      <text y={68 + (parts.length - 1) * 16} class="addr">ch {l.address} · {Math.round(s.intensity * 100)}%</text>
    </g>
  {/each}
</svg>

<style>
  .stage {
    width: 100%;
    height: auto;
    display: block;
    user-select: none;
  }
  .placing {
    touch-action: none;
  }
  .floor {
    fill: #121317;
    stroke: var(--line);
  }
  .label {
    fill: var(--muted);
    font-size: 15px;
    text-anchor: middle;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .bar {
    stroke: #2c3038;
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
  .ring {
    fill: #0b0c0f;
    stroke: #30343c;
    stroke-width: 2;
  }
  .light.selected .ring {
    stroke: var(--accent);
    stroke-width: 3;
  }
  .lens {
    stroke: #00000055;
  }
  .live-dot {
    fill: var(--warn);
    stroke: #0b0c0f;
    stroke-width: 2;
  }
  .name {
    fill: var(--text-2);
    font-size: 14px;
    text-anchor: middle;
  }
  .addr {
    fill: var(--muted);
    font-size: 13px;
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
