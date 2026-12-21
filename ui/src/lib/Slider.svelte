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

<div class="slider" class:disabled>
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
  .label {
    color: var(--text-2);
  }
  .readout {
    color: var(--muted);
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .nudge {
    width: 36px;
    height: 36px;
    min-height: 0;
    padding: 0;
    flex: none;
    font-size: 18px;
    border-radius: 50%;
  }
  input[type='range'] {
    flex: 1;
    min-width: 0;
    height: 32px;
    margin: 0;
    -webkit-appearance: none;
    appearance: none;
    background: var(--track);
    border-radius: 16px;
    box-shadow: inset 0 0 0 1px #0005;
    touch-action: none;
    cursor: pointer;
  }
  input[type='range']::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: #fff0;
    border: 3px solid #fff;
    box-shadow:
      0 0 0 1px #000a,
      inset 0 0 0 1px #000a;
  }
  input[type='range']::-moz-range-thumb {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: transparent;
    border: 3px solid #fff;
    box-shadow:
      0 0 0 1px #000a,
      inset 0 0 0 1px #000a;
  }
  input[type='range']::-moz-range-track {
    background: transparent;
  }
  .disabled {
    opacity: 0.35;
  }
</style>
