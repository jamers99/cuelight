<script lang="ts">
  // Mix a color three ways: warm to cool white, hue and strength, or the
  // red, green and blue mix itself. Every slider has - / + for small steps.
  import { untrack } from 'svelte';
  import Slider from './Slider.svelte';
  import { Echoes } from './echoes';
  import { conn } from './connection.svelte';
  import { dialogs } from './dialogs.svelte';
  import {
    KELVIN_MAX,
    KELVIN_MIN,
    SWATCHES,
    css,
    fromHueStrength,
    fromKelvin,
    gradient,
    parseHex,
    sameColor,
    toHex,
    toHueStrength,
    toKelvin,
  } from './color';
  import type { Rgb } from './types';

  interface Props {
    /** The color of the first picked light, or undefined if none. */
    color: Rgb | undefined;
    disabled: boolean;
    /** Shown beside the Mix key, for example why color is off. */
    note?: string;
    onpick: (c: Rgb) => void;
  }
  let { color, disabled, note, onpick }: Props = $props();

  type Mode = 'warmth' | 'color' | 'mix';
  let mode = $state<Mode>('warmth');
  const MODES: [Mode, string][] = [
    ['warmth', 'Warm / cool'],
    ['color', 'Color'],
    ['mix', 'R G B'],
  ];
  const CHANNELS = [
    ['r', 'Red'],
    ['g', 'Green'],
    ['b', 'Blue'],
  ] as const;

  // Slider positions are kept here so hue doesn't jump when strength hits 0
  // and warmth stays put when the color isn't a white.
  let hue = $state(30);
  let strength = $state(1);
  let kelvin = $state(1800);
  let shown = $state<Rgb>({ r: 255, g: 255, b: 255 });
  /** Show this color, moving only the sliders that don't already make it. */
  function sync(c: Rgb) {
    shown = c;
    if (!sameColor(fromHueStrength(hue, strength), c)) {
      const hs = toHueStrength(c);
      if (hs.strength > 0.01) hue = hs.hue;
      strength = hs.strength;
    }
    if (!sameColor(fromKelvin(kelvin), c)) {
      const k = toKelvin(c);
      if (k !== null) kelvin = k;
    }
  }

  // Follow the stage when its color changes from somewhere else, but not when
  // it is only showing a color sent from here (that would pull a drag back).
  const echoes = new Echoes();
  $effect(() => {
    const c = color;
    if (c && echoes.fromElsewhere(c)) untrack(() => sync(c));
  });

  // Send at most once a frame while dragging.
  let queued: Rgb | null = null;
  function pick(c: Rgb) {
    shown = c;
    if (queued === null) requestAnimationFrame(flush);
    queued = c;
  }
  function flush() {
    if (queued) {
      echoes.sent(queued);
      onpick(queued);
    }
    queued = null;
  }

  function setKelvin(k: number) {
    kelvin = k;
    pick(fromKelvin(k));
  }
  function setHue(h: number) {
    hue = h;
    pick(fromHueStrength(h, strength));
  }
  function setStrength(s: number) {
    strength = s;
    pick(fromHueStrength(hue, s));
  }
  function setChannel(ch: 'r' | 'g' | 'b', v: number) {
    pick({ ...shown, [ch]: v });
  }
  function choose(c: Rgb) {
    sync(c);
    pick(c);
  }

  // Named colors saved on this computer, shared by every screen and show.
  const saved = $derived(conn.meta?.colors ?? []);
  let editing = $state(false);
  // The sliders fold away so the record buttons stay in view.
  let mixing = $state(false);

  async function saveColor() {
    const c = shown;
    const name = await dialogs.ask('Save this color', { placeholder: 'Name, like Candle', ok: 'Save' });
    if (!name) return;
    const same = saved.find((s) => s.name.toLowerCase() === name.toLowerCase());
    if (same && !(await dialogs.confirm(`Replace "${same.name}"?`, { body: 'It will change to this color.', ok: 'Replace' })))
      return;
    conn.send({ type: 'save_color', name, color: c });
  }

  async function deleteColor(name: string) {
    if (!(await dialogs.confirm(`Delete "${name}"?`, { ok: 'Delete', danger: true }))) return;
    conn.send({ type: 'delete_color', name });
    // With none left there is nothing to edit, and Done would be hidden.
    if (saved.length <= 1) editing = false;
  }

  function typedHex(input: HTMLInputElement) {
    const c = parseHex(input.value);
    if (c) choose(c);
    else input.value = toHex(shown);
  }

  const warmTrack = gradient([1500, 2200, 3000, 4000, 5000, 6500, 8000].map(fromKelvin));
  const hueTrack = gradient([0, 60, 120, 180, 240, 300, 360].map((h) => fromHueStrength(h, 1)));
  const strengthTrack = $derived(gradient([fromHueStrength(hue, 0), fromHueStrength(hue, 1)]));
  const channelTrack = (ch: 'r' | 'g' | 'b') =>
    gradient([
      { ...shown, [ch]: 0 },
      { ...shown, [ch]: 255 },
    ]);

  function kelvinName(k: number): string {
    if (k < 2100) return 'Candle';
    if (k < 2800) return 'Tungsten, warm';
    if (k < 3600) return 'Warm white';
    if (k < 4800) return 'Neutral';
    if (k < 6000) return 'Cool white';
    return 'Daylight';
  }
</script>

<div class="mixer" class:off={disabled}>
  <div class="swatches">
    {#each SWATCHES as s}
      <button
        class="swatch"
        class:picked={!!color && !disabled && sameColor(color, s.color)}
        style="background: {css(s.color)}"
        title={s.name}
        aria-label={s.name}
        {disabled}
        onclick={() => choose(s.color)}
        tabindex="-1"
      ></button>
    {/each}
    {#if note}<span class="note">{note}</span>{/if}
    <button class="led mix-key" class:on={mixing} onclick={() => (mixing = !mixing)} aria-expanded={mixing} tabindex="-1">Mix</button>
  </div>

  {#if saved.length}
    <div class="saved">
      {#each saved as s (s.name)}
        <button
          class="named"
          class:picked={!editing && !!color && !disabled && sameColor(color, s.color)}
          class:editing
          disabled={!editing && disabled}
          onclick={() => (editing ? deleteColor(s.name) : choose(s.color))}
          aria-label={editing ? `Delete ${s.name}` : s.name}
          tabindex="-1"
        >
          <span class="dot" style="background: {css(s.color)}"></span>
          {s.name}
          {#if editing}<span class="x" aria-hidden="true">×</span>{/if}
        </button>
      {/each}
      <button class="quiet edit" onclick={() => (editing = !editing)} tabindex="-1">{editing ? 'Done' : 'Edit'}</button>
    </div>
  {/if}

  {#if mixing}
    <div class="mixing">
      <div class="preview">
        <div class="chip" style="background: {css(shown)}"></div>
        <input
          class="hex"
          aria-label="Color code"
          {disabled}
          value={toHex(shown)}
          onchange={(e) => typedHex(e.currentTarget)}
          onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
        />
        <button class="quiet add" onclick={saveColor} {disabled} tabindex="-1">+ Save color</button>
        <div class="modes" role="tablist">
          {#each MODES as [m, label]}
            <button role="tab" aria-selected={mode === m} class="led" class:on={mode === m} onclick={() => (mode = m)} tabindex="-1">{label}</button>
          {/each}
        </div>
      </div>

      {#if mode === 'warmth'}
        <Slider
          label="Candle ↔ Daylight"
          value={kelvin}
          min={KELVIN_MIN}
          max={KELVIN_MAX}
          step={50}
          nudge={100}
          track={warmTrack}
          readout="{kelvinName(kelvin)} · {kelvin}K"
          {disabled}
          onchange={setKelvin}
        />
      {:else if mode === 'color'}
        <Slider label="Hue" value={hue} min={0} max={360} step={1} nudge={3} track={hueTrack} wrap {disabled} onchange={setHue} />
        <Slider
          label="Strength"
          value={strength}
          min={0}
          max={1}
          step={0.01}
          nudge={0.05}
          track={strengthTrack}
          readout="{Math.round(strength * 100)}%"
          {disabled}
          onchange={setStrength}
        />
      {:else}
        {#each CHANNELS as [ch, label]}
          <Slider {label} value={shown[ch]} min={0} max={255} nudge={5} track={channelTrack(ch)} readout={String(shown[ch])} {disabled} onchange={(v) => setChannel(ch, v)} />
        {/each}
      {/if}
    </div>
  {/if}
</div>

<style>
  .mixer {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .swatch {
    width: 34px;
    height: 34px;
    min-height: 0;
    padding: 0;
    border-radius: var(--radius-sm);
    box-shadow:
      inset 0 -3px 0 #00000040,
      0 2px 0 var(--shadow);
  }
  .swatch:hover:not(:disabled) {
    background: inherit;
    filter: brightness(1.08);
  }
  .swatch.picked {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .mix-key,
  .note {
    margin-left: auto;
  }
  .note {
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .note + .mix-key {
    margin-left: 4px;
  }
  .saved {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .named {
    min-height: 32px;
    padding: 0 12px 0 5px;
    gap: 8px;
    font-family: var(--font);
    font-weight: 500;
    font-size: var(--fs-sm);
    letter-spacing: 0;
    text-transform: none;
  }
  .named .dot {
    width: 22px;
    height: 22px;
    border-radius: 3px;
    box-shadow: inset 0 0 0 1px #0006;
  }
  .named.picked {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .named.editing {
    color: var(--danger);
  }
  .named .x {
    font-size: 18px;
    line-height: 1;
  }
  .edit {
    margin-left: auto;
    min-height: 32px;
  }
  .mixing {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px;
    border-radius: var(--radius-sm);
    background: #191a1c;
    box-shadow: inset 0 1px 3px #0008;
  }
  .preview {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .chip {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-sm);
    box-shadow: inset 0 0 0 1px #0006;
    flex: none;
  }
  .hex {
    width: 6.5em;
  }
  .add {
    min-height: 34px;
  }
  .modes {
    display: flex;
    gap: 6px;
    margin-left: auto;
  }
  .off .chip,
  .off .named .dot,
  .off .swatch {
    opacity: 0.25;
  }
  @media (max-width: 520px) {
    .modes {
      margin-left: 0;
      width: 100%;
    }
    .modes button {
      flex: 1;
      min-height: 38px;
    }
  }
</style>
