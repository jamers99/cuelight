<script lang="ts">
  // Top-down sketch of the stage. Each light glows in the color and brightness
  // it is putting out (read back from the DMX values), with a soft pool of
  // light on the floor in front of it. Gradients only, no blur filters, so it
  // stays smooth in Tauri's WebKit.
  import { conn } from './connection.svelte';
  import { selection } from './selection.svelte';
  import type { Light, SimLight } from './types';

  let { editable = true }: { editable?: boolean } = $props();

  const W = 1000;
  const H = 540;
  const FLOOR_TOP = 30;
  const FLOOR_BOTTOM = 400;

  const lights = $derived(conn.state?.show.lights ?? []);
  const sims = $derived(new Map((conn.frame?.lights ?? []).map((s) => [s.id, s])));
  const live = $derived(new Set(conn.state?.live ?? []));

  function sim(id: string): SimLight {
    return sims.get(id) ?? { id, r: 0, g: 0, b: 0, intensity: 0, strobe: false };
  }

  function pos(l: Light) {
    return { x: l.x * W, y: FLOOR_TOP + l.y * (FLOOR_BOTTOM - FLOOR_TOP) + 50 };
  }

  function isFresnel(l: Light) {
    return /F-50Z|fresnel/i.test(l.fixture.model);
  }

  function rgb(s: SimLight) {
    return `rgb(${s.r}, ${s.g}, ${s.b})`;
  }

  function pick(e: MouseEvent, id: string) {
    if (!editable) return;
    selection.toggle(id, e.shiftKey || e.ctrlKey || e.metaKey);
  }
</script>

<svg viewBox="0 0 {W} {H}" class="stage" role="img" aria-label="Stage view">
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
      {@const fres = isFresnel(l)}
      <ellipse
        cx={p.x + (0.5 - l.x) * 120}
        cy={p.y - 190}
        rx={fres ? 150 : 95}
        ry={fres ? 150 : 120}
        fill="url(#pool-{l.id})"
        class:strobe={sim(l.id).strobe}
      />
    {/each}
  </g>

  <!-- Stands -->
  {#each [0, 1] as side}
    {@const group = lights.filter((l) => (side === 0 ? l.x < 0.5 : l.x >= 0.5))}
    {#if group.length}
      {@const xs = group.map((l) => l.x * W)}
      <line
        x1={Math.min(...xs) - 30}
        x2={Math.max(...xs) + 30}
        y1={pos(group[0]).y}
        y2={pos(group[0]).y}
        class="bar"
      />
    {/if}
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
      data-light={l.id}
      data-intensity={s.intensity.toFixed(3)}
      data-color="{s.r},{s.g},{s.b}"
      transform="translate({p.x} {p.y})"
      onclick={(e) => pick(e, l.id)}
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
  .floor {
    fill: #14161c;
    stroke: #262b36;
  }
  .label {
    fill: var(--muted);
    font-size: 15px;
    text-anchor: middle;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .bar {
    stroke: #3a4050;
    stroke-width: 6;
    stroke-linecap: round;
  }
  .light.editable {
    cursor: pointer;
  }
  .ring {
    fill: #0b0c10;
    stroke: #3a4050;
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
    stroke: #0b0c10;
    stroke-width: 2;
  }
  .name {
    fill: var(--text);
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
