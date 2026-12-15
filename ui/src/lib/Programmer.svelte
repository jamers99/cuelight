<script lang="ts">
  // Pick lights, set brightness and color, then record a cue. Changes here are
  // live on stage and clear on the next GO unless recorded.
  import { conn } from './connection.svelte';
  import { selection } from './selection.svelte';
  import { SWATCHES, css, fromHex, sameColor, toHex } from './color';
  import { hasColor, quickPicks } from './lights';
  import type { Rgb } from './types';

  const lights = $derived(conn.state?.show.lights ?? []);
  const info = $derived(conn.state?.info ?? {});
  const selected = $derived(lights.filter((l) => selection.has(l.id)));
  const levels = $derived(conn.frame?.levels ?? {});
  const first = $derived(selected[0] ? levels[selected[0].id] : undefined);
  const colorIds = $derived(selected.filter((l) => hasColor(l, info)).map((l) => l.id));
  const anyColor = $derived(colorIds.length > 0);
  const liveCount = $derived(conn.state?.live.length ?? 0);
  const current = $derived(conn.state?.current ?? null);
  const picks = $derived(quickPicks(lights, info));

  let cueName = $state('');

  function setIntensity(v: number) {
    if (!selected.length) return;
    conn.send({ type: 'set_live', lights: selected.map((l) => l.id), intensity: v });
  }

  function setColor(color: Rgb) {
    if (!colorIds.length) return;
    // Picking a color for a dark light also brings it up, which is what
    // people expect.
    const dark = colorIds.filter((id) => (levels[id]?.intensity ?? 0) < 0.01);
    conn.send({ type: 'set_live', lights: colorIds, color });
    if (dark.length) conn.send({ type: 'set_live', lights: dark, intensity: 1 });
  }

  function record() {
    conn.send({ type: 'record_cue', name: cueName.trim() || undefined });
    cueName = '';
  }

  const isPicked = (ids: string[]) =>
    ids.length > 0 && ids.length === selected.length && ids.every((id) => selection.has(id));
</script>

<section class="programmer panel">
  <div class="head">
    <h2>Set lights</h2>
    <span class="muted count">
      {#if selected.length === 0}
        Pick lights on the stage or with the buttons below
      {:else}
        {selected.length} picked: {selected.map((l) => l.name).join(', ')}
      {/if}
    </span>
  </div>

  <div class="picks">
    {#each picks as g}
      <button class:on={isPicked(g.ids)} onclick={() => selection.set(g.ids)} tabindex="-1">{g.name}</button>
    {/each}
    <button class="quiet" onclick={() => selection.clear()} disabled={!selected.length} tabindex="-1">None</button>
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
    <span class="pct num">{selected.length ? Math.round((first?.intensity ?? 0) * 100) + '%' : ''}</span>
    <button onclick={() => setIntensity(1)} disabled={!selected.length} tabindex="-1">Full</button>
    <button onclick={() => setIntensity(0)} disabled={!selected.length} tabindex="-1">Off</button>
  </div>

  <div class="row colors" class:disabled={!anyColor}>
    <span class="label">Color</span>
    <div class="swatches">
      {#each SWATCHES as s}
        <button
          class="swatch"
          class:picked={!!first && anyColor && sameColor(first.color, s.color)}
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
        aria-label="Any color"
        disabled={!anyColor}
        value={first ? toHex(first.color) : '#ffffff'}
        oninput={(e) => setColor(fromHex(e.currentTarget.value))}
      />
    </div>
    {#if selected.length && !anyColor}
      <span class="muted small">These lights are white only</span>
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
    <button class="quiet" onclick={() => conn.send({ type: 'clear_live' })} disabled={liveCount === 0} tabindex="-1">
      Undo live changes{liveCount ? ` (${liveCount})` : ''}
    </button>
  </div>
</section>

<style>
  .programmer {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: 12px;
    min-width: 0;
  }
  .head h2 {
    margin: 0;
    flex: none;
  }
  .count {
    font-size: var(--fs-sm);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .picks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .picks button {
    min-height: 28px;
    font-size: var(--fs-sm);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .row label,
  .label {
    width: 80px;
    color: var(--text-2);
  }
  #brightness {
    flex: 1;
    min-width: 8rem;
  }
  .pct {
    width: 3rem;
    text-align: right;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .swatch {
    width: 28px;
    height: 28px;
    min-height: 0;
    padding: 0;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px #0006;
  }
  .swatch:hover:not(:disabled) {
    background: inherit;
    transform: scale(1.08);
  }
  .swatch.picked {
    outline: 2px solid var(--text);
    outline-offset: 2px;
  }
  input[type='color'] {
    width: 36px;
    height: 28px;
    min-height: 0;
    padding: 2px;
  }
  .colors.disabled .swatch {
    opacity: 0.2;
  }
  .small {
    font-size: var(--fs-sm);
  }
  .cue-name {
    flex: 1;
    min-width: 10rem;
  }
</style>
