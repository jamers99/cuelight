<script lang="ts">
  // The preshow check, then its results. It lives on the server, so every
  // screen shows the same one and any of them can answer or stop it.
  import { conn } from './connection.svelte';
  import { hintText } from './linecheck';

  const check = $derived(conn.state?.check ?? null);
  const lights = $derived(conn.state?.show.lights ?? []);
  const up = $derived(check?.lights[check.answers.length]);
  const light = $derived(lights.find((l) => l.id === up));
  const nameOf = (id: string) => lights.find((l) => l.id === id)?.name ?? id;
  // Names its light, so a double tap can't answer the next one too.
  const answer = (works: boolean) => up && conn.send({ type: 'answer_check', light: up, works });
</script>

{#if check}
  <section class="check panel" aria-label="Preshow check">
    {#if up}
      <div class="lcd" data-testid="line-check">
        <span class="label">Preshow check · {check.answers.length + 1} of {check.lights.length}</span>
        <b>{light?.name ?? up}</b>
        <span>DMX address {light?.address}</span>
      </div>
      {#if conn.meta?.output === 'sim'}<p>The output is on Simulator, so nothing reaches the real lights.</p>{/if}
      <div class="keys">
        <button class="primary" onclick={() => answer(true)} tabindex="-1">Yes, it's on</button>
        <button onclick={() => answer(false)} tabindex="-1">No</button>
        <button onclick={() => conn.send({ type: 'previous_check' })} disabled={!check.answers.length} tabindex="-1">Previous</button>
        <button class="danger" onclick={() => conn.send({ type: 'stop_check' })} tabindex="-1">Stop</button>
      </div>
    {:else}
      <h3>Preshow check done</h3>
      <ul aria-label="Results">
        {#each check.lights as id, i (id)}
          <li>
            <b>{nameOf(id)}</b><span class="said">{check.answers[i] ? 'On' : 'Not on'}</span>
            {#if !check.answers[i]}<span class="muted">{hintText(i, check, lights, conn.state?.cable_order ?? [])}</span>{/if}
          </li>
        {/each}
      </ul>
      <button class="primary" onclick={() => conn.send({ type: 'stop_check' })} tabindex="-1">Close</button>
    {/if}
  </section>
{/if}

<style>
  .check {
    display: grid;
    gap: 10px;
    padding: 12px 14px;
  }
  .lcd {
    display: grid;
    gap: 4px;
    padding: 12px 16px;
    font-family: var(--font-mono);
  }
  .lcd b {
    font-size: var(--fs-2xl);
    font-weight: 500;
  }
  .keys {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr));
    gap: 8px;
  }
  button {
    min-height: 48px;
  }
  p {
    margin: 0;
    color: var(--warn);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
    max-height: 40vh;
    overflow-y: auto;
  }
  li {
    display: grid;
    grid-template-columns: 1fr auto;
  }
  li:has(.muted) .said {
    color: var(--accent);
  }
  li .muted {
    grid-column: 1 / -1;
    font-size: var(--fs-sm);
  }
  /* A phone, held in one hand next to the lights. */
  @media (max-width: 700px) {
    .keys {
      grid-template-columns: 1fr 1fr;
    }
    .keys button {
      min-height: 64px;
    }
  }
</style>
