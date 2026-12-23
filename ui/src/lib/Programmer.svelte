<script lang="ts">
  // Pick lights, set brightness and color, then record a cue. Changes here are
  // live on stage and clear on the next GO unless recorded.
  import { conn } from './connection.svelte';
  import { updateCue } from './cues';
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
  // Whole percent, so the fader's fill only restyles when the number changes,
  // not on every frame of a fade.
  const level = $derived(selected.length ? Math.round((first?.intensity ?? 0) * 100) : null);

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

<section class="programmer panel" aria-label="Set lights">
  <div class="row">
    <span class="label" title={selected.map((l) => l.name).join(', ')}>Pick{selected.length ? ` · ${selected.length}` : ''}</span>
    <div class="picks">
      {#each picks as g}
        <button class={['led', { on: isPicked(g.ids) }]} onclick={() => selection.set(g.ids)} tabindex="-1">{g.name}</button>
      {/each}
      <button class="led" onclick={() => selection.clear()} disabled={!selected.length} tabindex="-1">None</button>
    </div>
  </div>
  <div class="row">
    <label class="label" for="brightness">Brightness</label>
    <input
      id="brightness"
      type="range"
      min="0"
      max="1"
      step="0.01"
      disabled={!selected.length}
      value={first?.intensity ?? 0}
      style="--fill: {level ?? 0}%"
      oninput={(e) => setIntensity(Number(e.currentTarget.value))}
    />
    <span class="lcd readout mono">{level ?? '—'}</span>
    <button onclick={() => setIntensity(1)} disabled={!selected.length} tabindex="-1">Full</button>
    <button onclick={() => setIntensity(0)} disabled={!selected.length} tabindex="-1">Off</button>
  </div>
  <div class="row top">
    <span class="label">Color</span>
    <ColorMixer
      color={firstColor}
      disabled={!anyColor}
      note={selected.length && !anyColor ? 'White only' : undefined}
      onpick={setColor}
    />
  </div>
  <div class="record">
    <input
      class="cue-name"
      placeholder="New cue name (optional)"
      aria-label="New cue name"
      bind:value={cueName}
      onkeydown={(e) => e.key === 'Enter' && record()}
    />
    <button class="primary" onclick={record}>Record new cue</button>
    <button
      onclick={() => current !== null && updateCue(current)}
      disabled={current === null || liveCount === 0}
      tabindex="-1"
      title="Save these changes into the live cue">Update cue {current !== null ? current + 1 : ''}</button
    >
    <button class="undo" onclick={() => conn.send({ type: 'clear_live' })} disabled={liveCount === 0} tabindex="-1">
      Undo{liveCount ? ` ${liveCount}` : ''} {liveCount === 1 ? 'change' : 'changes'}
    </button>
  </div>
</section>

<style>
  .programmer {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .row {
    display: grid;
    grid-template-columns: 92px minmax(0, 1fr) auto auto auto;
    align-items: center;
    gap: 10px;
  }
  .row.top {
    grid-template-columns: 92px minmax(0, 1fr);
    align-items: start;
  }
  .row.top .label {
    padding-top: 10px;
  }
  .picks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    grid-column: span 4;
  }
  .picks button {
    padding: 0 10px;
    letter-spacing: 0.03em;
  }
  .readout {
    width: 3.4rem;
    min-height: 32px;
    display: grid;
    place-items: center;
    font-size: 15px;
  }
  .record {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 14px;
    box-shadow: inset 0 1px 0 var(--line), inset 0 2px 0 #2a2b2e;
  }
  .record button {
    min-height: 38px;
  }
  .cue-name {
    flex: 1;
    min-width: 10rem;
    min-height: 38px;
  }
  .undo:not(:disabled) {
    color: var(--warn);
  }
  @media (max-width: 700px) {
    .row {
      grid-template-columns: 1fr auto auto auto;
    }
    .row > .label {
      grid-column: 1 / -1;
    }
    .row.top {
      grid-template-columns: 1fr;
    }
    .picks {
      grid-column: 1 / -1;
    }
  }
</style>
