<script lang="ts">
  // Master fader and blackout. Both act on every light's brightness, and fades
  // keep running underneath a blackout.
  import { conn } from './connection.svelte';

  const master = $derived(conn.state?.master ?? 1);
  const blackout = $derived(conn.state?.blackout ?? false);
</script>

<section class="live panel">
  <label class="master">
    <span class="label">Master</span>
    <input
      type="range"
      min="0"
      max="1"
      step="0.01"
      value={master}
      oninput={(e) => conn.send({ type: 'set_master', value: Number(e.currentTarget.value) })}
      aria-label="Master"
    />
    <span class="pct">{Math.round(master * 100)}%</span>
  </label>
  <button
    class="blackout"
    class:on={blackout}
    onclick={() => conn.send({ type: 'set_blackout', on: !blackout })}
    tabindex="-1"
    aria-pressed={blackout}
  >
    {blackout ? 'Blackout is ON' : 'Blackout'}
  </button>
</section>

<style>
  .live {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.8rem 1rem;
  }
  .master {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 0.8rem;
  }
  .label {
    color: var(--muted);
  }
  input {
    flex: 1;
  }
  .pct {
    width: 3rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  .blackout {
    min-width: 9rem;
    font-weight: 700;
  }
  .blackout.on {
    background: var(--danger);
    border-color: var(--danger);
    color: white;
    animation: pulse 1.2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.7;
    }
  }
</style>
