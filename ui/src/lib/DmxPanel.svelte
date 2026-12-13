<script lang="ts">
  // Raw channel values, for checking addresses.
  import { conn } from './connection.svelte';

  const lights = $derived(conn.state?.show.lights ?? []);
  function owner(ch: number) {
    return lights.find((l) => ch >= l.address && ch < l.address + 9)?.name ?? '';
  }
</script>

<section class="dmx panel">
  <h2>DMX values</h2>
  <div class="grid">
    {#each conn.dmx as v, i}
      <div class="cell" class:lit={v > 0} title="{owner(i + 1)} channel {i + 1}">
        <span class="ch">{i + 1}</span>
        <span class="v" data-channel={i + 1}>{v}</span>
      </div>
    {/each}
  </div>
</section>

<style>
  .dmx {
    padding: 1rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(3.2rem, 1fr));
    gap: 4px;
  }
  .cell {
    background: var(--panel-2);
    border-radius: 6px;
    padding: 0.2rem 0.3rem;
    display: flex;
    flex-direction: column;
    align-items: center;
    font-variant-numeric: tabular-nums;
  }
  .cell.lit {
    background: #23304a;
  }
  .ch {
    font-size: 0.7rem;
    color: var(--muted);
  }
  .v {
    font-weight: 600;
  }
</style>
