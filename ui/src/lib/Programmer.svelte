<script lang="ts">
  // Pick lights, set brightness and color, then record a cue. Changes here are
  // live on stage and clear on the next GO unless recorded.
  import { conn } from './connection.svelte';
  import { selection } from './selection.svelte';
  import ColorMixer from './ColorMixer.svelte';
  import { hasColor, quickPicks } from './lights';
  import type { Rgb } from './types';

  const lights = $derived(conn.state?.show.lights ?? []);
  const info = $derived(conn.state?.info ?? {});
  const selected = $derived(lights.filter((l) => selection.has(l.id)));
  const levels = $derived(conn.frame?.levels ?? {});
  const first = $derived(selected[0] ? levels[selected[0].id] : undefined);
  const colorIds = $derived(selected.filter((l) => hasColor(l, info)).map((l) => l.id));
  const anyColor = $derived(colorIds.length > 0);
  // The color controls follow the first picked light that can change color,
  // so a white-only light in the pick doesn't pull them back to white.
  const firstColor = $derived(colorIds.length ? levels[colorIds[0]]?.color : undefined);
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

  <div class="colors">
    <span class="label">Color</span>
    {#if selected.length && !anyColor}
      <span class="muted small">These lights are white only</span>
    {/if}
    <ColorMixer color={firstColor} disabled={!anyColor} onpick={setColor} />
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
  .colors {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .small {
    font-size: var(--fs-sm);
  }
  .cue-name {
    flex: 1;
    min-width: 10rem;
  }
</style>
