<script lang="ts">
  // Master fader and blackout. Both act on every light's brightness, and fades
  // keep running underneath a blackout. Blackout cuts unless the fade override
  // is on; then it fades in that time, shown on the key.
  import { conn } from './connection.svelte';
  import { overrideLabel } from './format';

  const master = $derived(conn.state?.master ?? 1);
  const blackout = $derived(conn.state?.blackout ?? false);
  const override = $derived(conn.state?.fade_override ?? null);
</script>

<section class="live">
  <label class="master">
    <span class="label">Master</span>
    <input
      type="range"
      min="0"
      max="1"
      step="0.01"
      value={master}
      style="--fill: {master * 100}%"
      oninput={(e) => conn.send({ type: 'set_master', value: Number(e.currentTarget.value) })}
      aria-label="Master"
    />
    <span class="pct mono">{Math.round(master * 100)}</span>
  </label>
  <button
    class={['blackout led', { active: blackout }]}
    onclick={() => conn.send({ type: 'set_blackout', on: !blackout })}
    tabindex="-1"
    aria-pressed={blackout}
  >
    {blackout ? 'Blackout is ON' : 'Blackout'}
    {#if override !== null}<span class="time">{overrideLabel(override)}</span>{/if}
  </button>
</section>

<style>
  .live {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 14px;
  }
  .master {
    flex: 1;
    min-width: 11rem;
    display: flex;
    align-items: center;
    gap: 12px;
  }
  input {
    flex: 1;
    min-width: 0;
  }
  .pct {
    flex: none;
    width: 2.2rem;
    text-align: right;
    color: var(--text);
  }
  .blackout {
    min-width: 8rem;
    flex: none;
  }
  .time {
    font-family: var(--font-mono);
    font-weight: 500;
    text-transform: none;
    letter-spacing: 0;
    color: var(--accent);
  }
  .blackout.active .time {
    color: inherit;
  }
  .blackout.active {
    background: var(--danger);
    color: #1c0402;
    box-shadow: inset 0 1px 0 #ff8a80, 0 2px 0 #7a1a12;
  }
  .blackout.active::before {
    background: #fff3f0;
  }
  .blackout.active:hover:not(:disabled) {
    background: #ff6e64;
  }
</style>
