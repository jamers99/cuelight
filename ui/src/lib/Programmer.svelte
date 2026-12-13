<script lang="ts">
  // Pick lights, set brightness and color, then record a cue. Changes here are
  // live on stage and clear on the next GO unless recorded.
  import { conn } from './connection.svelte';
  import { selection } from './selection.svelte';
  import { SWATCHES, css, fromHex, sameColor, toHex } from './color';
  import type { Light, Rgb } from './types';

  const lights = $derived(conn.state?.show.lights ?? []);
  const selected = $derived(lights.filter((l) => selection.has(l.id)));
  const levels = $derived(conn.frame?.levels ?? {});
  const first = $derived(selected[0] ? levels[selected[0].id] : undefined);
  const hasColor = (l: Light) => !/F-50Z|fresnel/i.test(l.fixture.model);
  const anyColor = $derived(selected.some(hasColor));
  const liveCount = $derived(conn.state?.live.length ?? 0);
  const current = $derived(conn.state?.current ?? null);

  let cueName = $state('');

  const groups = $derived([
    { name: 'All', ids: lights.map((l) => l.id) },
    { name: 'Fresnels', ids: lights.filter((l) => !hasColor(l)).map((l) => l.id) },
    { name: 'Color lights', ids: lights.filter(hasColor).map((l) => l.id) },
    { name: 'Left stand', ids: lights.filter((l) => l.x < 0.5).map((l) => l.id) },
    { name: 'Right stand', ids: lights.filter((l) => l.x >= 0.5).map((l) => l.id) },
  ]);

  function setIntensity(v: number) {
    if (!selected.length) return;
    conn.send({ type: 'set_live', lights: selected.map((l) => l.id), intensity: v });
  }

  function setColor(color: Rgb) {
    const ids = selected.filter(hasColor).map((l) => l.id);
    if (!ids.length) return;
    // Picking a color for a dark light also brings it up, which is what
    // people expect.
    const dark = ids.filter((id) => (levels[id]?.intensity ?? 0) < 0.01);
    conn.send({ type: 'set_live', lights: ids, color });
    if (dark.length) conn.send({ type: 'set_live', lights: dark, intensity: 1 });
  }

  function record() {
    conn.send({ type: 'record_cue', name: cueName.trim() || undefined });
    cueName = '';
  }
</script>

<section class="programmer panel">
  <div class="head">
    <h2>Set up lights</h2>
    <span class="muted count">
      {#if selected.length === 0}
        Click lights on the stage (Shift-click for more)
      {:else}
        {selected.length} picked: {selected.map((l) => l.name).join(', ')}
      {/if}
    </span>
  </div>

  <div class="groups">
    {#each groups as g}
      <button
        class:on={g.ids.length > 0 && g.ids.length === selected.length && g.ids.every((id) => selection.has(id))}
        onclick={() => selection.set(g.ids)}
        tabindex="-1">{g.name}</button
      >
    {/each}
    <button onclick={() => selection.clear()} disabled={!selected.length} tabindex="-1">None</button>
  </div>

  <div class="row">
    <label for="brightness">Brightness</label>
    <input
      id="brightness"
      type="range"
      min="0"
      max="1"
      step="0.01"
      disabled={!selected.length}
      value={first?.intensity ?? 0}
      oninput={(e) => setIntensity(Number(e.currentTarget.value))}
    />
    <span class="pct">{selected.length ? Math.round((first?.intensity ?? 0) * 100) + '%' : ''}</span>
    <button onclick={() => setIntensity(1)} disabled={!selected.length} tabindex="-1">Full</button>
    <button onclick={() => setIntensity(0)} disabled={!selected.length} tabindex="-1">Off</button>
  </div>

  <div class="row colors" class:disabled={!anyColor}>
    <span class="label">Color</span>
    {#each SWATCHES as s}
      <button
        class="swatch"
        class:on={!!first && anyColor && sameColor(first.color, s.color)}
        style="background: {css(s.color)}"
        title={s.name}
        aria-label={s.name}
        disabled={!anyColor}
        onclick={() => setColor(s.color)}
        tabindex="-1"
      ></button>
    {/each}
    <input
      type="color"
      title="Any color"
      disabled={!anyColor}
      value={first ? toHex(first.color) : '#ffffff'}
      oninput={(e) => setColor(fromHex(e.currentTarget.value))}
    />
    {#if selected.length && !anyColor}
      <span class="muted small">Fresnels are white only</span>
    {/if}
  </div>

  <div class="row record">
    <input
      class="cue-name"
      placeholder="Cue name (optional)"
      bind:value={cueName}
      onkeydown={(e) => e.key === 'Enter' && record()}
    />
    <button class="primary" onclick={record}>Record new cue</button>
    <button
      onclick={() => current !== null && conn.send({ type: 'update_cue', index: current })}
      disabled={current === null || liveCount === 0}
      tabindex="-1"
      title="Save these changes into the live cue">Update cue {current !== null ? current + 1 : ''}</button
    >
    <button onclick={() => conn.send({ type: 'clear_live' })} disabled={liveCount === 0} tabindex="-1">
      Undo live changes{liveCount ? ` (${liveCount})` : ''}
    </button>
  </div>
</section>

<style>
  .programmer {
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: 1rem;
  }
  .head h2 {
    margin: 0;
  }
  .count {
    font-size: 0.9rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .groups {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .groups button {
    padding: 0.3em 0.75em;
    font-size: 0.9rem;
  }
  .groups button.on {
    border-color: var(--accent);
    color: #b8cdff;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .row label,
  .label {
    width: 5.5rem;
    color: var(--muted);
  }
  #brightness {
    flex: 1;
    min-width: 8rem;
  }
  .pct {
    width: 3rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .swatch {
    width: 2rem;
    height: 2rem;
    padding: 0;
    border-radius: 50%;
    border: 2px solid #00000066;
  }
  .swatch.on {
    outline: 3px solid var(--accent);
    outline-offset: 2px;
  }
  input[type='color'] {
    width: 2.6rem;
    height: 2rem;
    padding: 0.1rem;
  }
  .colors.disabled .swatch {
    opacity: 0.25;
  }
  .small {
    font-size: 0.85rem;
  }
  .cue-name {
    flex: 1;
    min-width: 10rem;
  }
</style>
