<script lang="ts">
  // Mix a color three ways: warm to cool white, hue and strength, or the
  // red, green and blue mix itself. Every slider has - / + for small steps.
  import Slider from './Slider.svelte';
  import { conn } from './connection.svelte';
  import { dialogs } from './dialogs.svelte';
  import {
    KELVIN_MAX,
    KELVIN_MIN,
    SWATCHES,
    css,
    fromHex,
    fromHueStrength,
    fromKelvin,
    gradient,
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
    onpick: (c: Rgb) => void;
  }
  let { color, disabled, onpick }: Props = $props();

  type Mode = 'warmth' | 'color' | 'mix';
  let mode = $state<Mode>('warmth');

  // Slider positions are kept here so hue doesn't jump when strength hits 0
  // and warmth stays put when the color isn't a white.
  let hue = $state(30);
  let strength = $state(1);
  let kelvin = $state(1800);
  let shown = $state<Rgb>({ r: 255, g: 255, b: 255 });
  // When we last changed the color here. The stage echoes each change back a
  // moment later, so follow it only once the person has stopped moving.
  let pickedAt = 0;
  const SETTLE_MS = 800;

  // Follow the stage when the color changes from somewhere else.
  $effect(() => {
    if (!color || sameColor(color, shown)) return;
    if (performance.now() - pickedAt < SETTLE_MS) return;
    shown = color;
    const hs = toHueStrength(color);
    if (hs.strength > 0.01) hue = hs.hue;
    strength = hs.strength;
    const k = toKelvin(color);
    if (k !== null) kelvin = k;
  });

  // Send at most once a frame while dragging.
  let pending: Rgb | null = null;
  function pick(c: Rgb) {
    shown = c;
    pickedAt = performance.now();
    if (pending === null) requestAnimationFrame(flush);
    pending = c;
  }
  function flush() {
    if (pending) onpick(pending);
    pending = null;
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
    shown = c;
    const hs = toHueStrength(c);
    if (hs.strength > 0.01) hue = hs.hue;
    strength = hs.strength;
    const k = toKelvin(c);
    if (k !== null) kelvin = k;
    pick(c);
  }

  // Named colors saved on this computer, shared by every screen and show.
  const saved = $derived(conn.meta?.colors ?? []);
  let editing = $state(false);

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
    if (await dialogs.confirm(`Delete "${name}"?`, { ok: 'Delete', danger: true }))
      conn.send({ type: 'delete_color', name });
  }

  let hexText = $state('');
  $effect(() => {
    hexText = toHex(shown);
  });
  function typedHex() {
    if (/^#?[0-9a-f]{6}$/i.test(hexText.trim())) choose(fromHex(hexText));
    else hexText = toHex(shown);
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
  <div class="preview">
    <div class="chip" style="background: {css(shown)}"></div>
    <input
      class="hex mono"
      aria-label="Color code"
      {disabled}
      bind:value={hexText}
      onchange={typedHex}
      onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
    />
    <div class="modes" role="tablist">
      <button role="tab" aria-selected={mode === 'warmth'} class:on={mode === 'warmth'} onclick={() => (mode = 'warmth')} tabindex="-1">Warm / cool</button>
      <button role="tab" aria-selected={mode === 'color'} class:on={mode === 'color'} onclick={() => (mode = 'color')} tabindex="-1">Color</button>
      <button role="tab" aria-selected={mode === 'mix'} class:on={mode === 'mix'} onclick={() => (mode = 'mix')} tabindex="-1">R G B</button>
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
    <Slider label="Red" value={shown.r} min={0} max={255} nudge={5} track={channelTrack('r')} readout={String(shown.r)} {disabled} onchange={(v) => setChannel('r', v)} />
    <Slider label="Green" value={shown.g} min={0} max={255} nudge={5} track={channelTrack('g')} readout={String(shown.g)} {disabled} onchange={(v) => setChannel('g', v)} />
    <Slider label="Blue" value={shown.b} min={0} max={255} nudge={5} track={channelTrack('b')} readout={String(shown.b)} {disabled} onchange={(v) => setChannel('b', v)} />
  {/if}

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
    {#if !editing}
      <button class="quiet add" onclick={saveColor} {disabled} tabindex="-1">+ Save color</button>
    {/if}
    {#if saved.length}
      <button class="quiet edit" onclick={() => (editing = !editing)} tabindex="-1">{editing ? 'Done' : 'Edit'}</button>
    {/if}
  </div>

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
  </div>
</div>

<style>
  .mixer {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .preview {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .chip {
    width: 40px;
    height: 40px;
    border-radius: var(--radius-sm);
    box-shadow: inset 0 0 0 1px #0006;
    flex: none;
  }
  .hex {
    width: 6.5em;
  }
  .modes {
    display: flex;
    gap: 2px;
    background: var(--surface-2);
    border-radius: var(--radius-sm);
    padding: 2px;
    margin-left: auto;
  }
  .modes button {
    min-height: 30px;
    background: transparent;
    font-size: var(--fs-sm);
    padding: 0 10px;
  }
  .modes button.on {
    background: var(--surface-3);
    color: var(--text);
  }
  .saved {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .named {
    min-height: 36px;
    padding: 0 12px 0 6px;
    border-radius: 18px;
    gap: 8px;
  }
  .named .dot {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px #0006;
  }
  .named.picked {
    outline: 2px solid var(--text);
    outline-offset: 1px;
  }
  .named.editing {
    color: var(--danger);
  }
  .named .x {
    font-size: 18px;
    line-height: 1;
  }
  .add,
  .edit {
    min-height: 36px;
    color: var(--text-2);
  }
  .edit {
    margin-left: auto;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .swatch {
    width: 32px;
    height: 32px;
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
