<script lang="ts">
  // A big, thumb-friendly slider with a colored track and - / + buttons for
  // small steps, so colors can be nudged on a phone without fiddly dragging.
  interface Props {
    label: string;
    value: number;
    min: number;
    max: number;
    step?: number;
    /** How far - and + move it. */
    nudge?: number;
    /** CSS background for the track. */
    track: string;
    /** What to show after the slider; empty for nothing. */
    readout?: string;
    disabled?: boolean;
    /** Wrap around at the ends (for hue). */
    wrap?: boolean;
    onchange: (v: number) => void;
  }
  let {
    label,
    value,
    min,
    max,
    step = 1,
    nudge = step,
    track,
    readout = '',
    disabled = false,
    wrap = false,
    onchange,
  }: Props = $props();

  function bump(by: number) {
    let v = value + by;
    if (wrap) v = min + ((((v - min) % (max - min)) + (max - min)) % (max - min));
    else v = Math.max(min, Math.min(max, v));
    onchange(v);
  }
</script>

<div class={['slider', { disabled }]}>
  <div class="top">
    <span class="label">{label}</span>
    {#if readout}<span class="readout num">{readout}</span>{/if}
  </div>
  <div class="line">
    <button class="nudge" aria-label="{label} down" {disabled} onclick={() => bump(-nudge)} tabindex="-1">−</button>
    <input
      type="range"
      aria-label={label}
      {min}
      {max}
      {step}
      {value}
      {disabled}
      style="--track: {track}"
      oninput={(e) => onchange(Number(e.currentTarget.value))}
    />
    <button class="nudge" aria-label="{label} up" {disabled} onclick={() => bump(nudge)} tabindex="-1">+</button>
  </div>
</div>

<style>
  .slider {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .top {
    display: flex;
    justify-content: space-between;
    font-size: var(--fs-sm);
  }
  .readout {
    font-family: var(--font-mono);
    font-size: var(--fs-xs);
    color: var(--text-2);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .nudge {
    width: 34px;
    height: 34px;
    min-height: 0;
    padding: 0;
    flex: none;
    font-family: var(--font-mono);
    font-size: 18px;
  }
  /* A colored track you can see the color on; the global fader fill is off. */
  input[type='range'] {
    flex: 1;
    min-width: 0;
    height: 30px;
    margin: 0;
    background: var(--track);
    border-radius: 4px;
    box-shadow: inset 0 0 0 1px #0007, 0 1px 0 #2a2b2e;
  }
  input[type='range']::-webkit-slider-runnable-track {
    height: 100%;
    background: transparent;
  }
  input[type='range']::-moz-range-track,
  input[type='range']::-moz-range-progress {
    background: transparent;
  }
  input[type='range']::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    margin-top: 0;
    width: 14px;
    height: 30px;
    border-radius: 3px;
    background: transparent;
    border: 3px solid #fff;
    box-shadow:
      0 0 0 1px #000a,
      inset 0 0 0 1px #000a;
  }
  input[type='range']::-moz-range-thumb {
    width: 8px;
    height: 24px;
    border-radius: 3px;
    background: transparent;
    border: 3px solid #fff;
    box-shadow:
      0 0 0 1px #000a,
      inset 0 0 0 1px #000a;
  }
  .disabled {
    opacity: 0.35;
  }
</style>
