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
    <span class="pct num">{Math.round(master * 100)}%</span>
  </label>
  <button
    class="blackout"
    class:active={blackout}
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
    flex-wrap: wrap;
    gap: 16px;
    padding: 10px 16px;
  }
  .master {
    flex: 1;
    min-width: 12rem;
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .label {
    color: var(--text-2);
  }
  input {
    flex: 1;
  }
  .pct {
    width: 3rem;
    text-align: right;
    color: var(--text);
  }
  .blackout {
    min-width: 9rem;
    font-weight: 600;
  }
  .blackout.active {
    background: var(--danger);
    color: white;
  }
  .blackout.active:hover {
    background: #ee5d62;
  }
</style>
