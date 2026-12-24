<script lang="ts">
  // The line check while it runs, then what was marked. Every screen shows it,
  // so any of them can carry on or stop it if the one that started it is gone.
  import { conn } from './connection.svelte';
  import { endedTitle, hintText, startLineCheck } from './linecheck';

  let { compact = false }: { compact?: boolean } = $props();

  const st = $derived(conn.state);
  const check = $derived(st?.line_check ?? null);
  const lights = $derived(st?.show.lights ?? []);
  const light = $derived(lights.find((l) => l.id === check?.light));
  const marked = $derived(!!check?.dark.some((d) => d.light === check.light));
  const last = $derived(!!check && check.position === check.count);
  const nameOf = (id: string) => lights.find((l) => l.id === id)?.name ?? id;

  // Things that would otherwise make a good light look dead, or the check
  // look wrong.
  const notes = $derived.by(() => {
    const out: string[] = [];
    if (!st || !check) return out;
    const status = conn.meta?.output_status;
    if (conn.meta?.output === 'sim') out.push('The output is on Simulator, so nothing reaches the real lights.');
    else if (status && !status.ok) out.push(`The lights may not be getting anything: ${status.text}.`);
    if (st.blackout) out.push("Blackout is on. The check shows through it, and it's still on afterwards.");
    if (st.master < 1) out.push(`Master is at ${Math.round(st.master * 100)}%. The check ignores it.`);
    if (check.skipped.length)
      out.push(`Left out, because the app can't bring them up: ${check.skipped.map(nameOf).join('; ')}.`);
    return out;
  });

  function step(back: boolean) {
    if (check) conn.send({ type: 'step_line_check', from: check.light, back });
  }

  function mark(dark: boolean) {
    if (check) conn.send({ type: 'mark_line_check', light: check.light, dark });
  }
</script>

{#snippet found()}
  {#if check?.dark.length}
    <ul class="dark" aria-label="Lights that didn't come on">
      {#each check.dark as d (d.light)}
        <li><b>{nameOf(d.light)}</b> {hintText(d, lights)}</li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#if check && check.ended === null}
  <section class={['line-check panel', { compact }]} aria-label="Line check">
    <div class="lcd display" data-testid="line-check">
      <span class="tag">Line check · {check.position} of {check.count}{check.held ? ' · paused' : ''}</span>
      <span class="name">{light?.name ?? check.light}</span>
      <span class="addr">DMX address {light?.address ?? '—'}</span>
    </div>
    <div class="keys">
      <button onclick={() => step(true)} disabled={check.position === 1} tabindex="-1">Previous</button>
      <button
        class={['led', { on: check.held }]}
        onclick={() => conn.send({ type: 'hold_line_check', on: !check.held })}
        tabindex="-1">{check.held ? 'Carry on' : 'Pause'}</button
      >
      <button onclick={() => step(false)} tabindex="-1">{last ? 'Finish' : 'Next'}</button>
      {#if marked}
        <button class="wide" onclick={() => mark(false)} tabindex="-1">It's on now</button>
      {:else}
        <button class="wide primary" onclick={() => mark(true)} tabindex="-1">This one didn't light</button>
      {/if}
      <button class="wide danger" onclick={() => conn.send({ type: 'stop_line_check' })} tabindex="-1">Stop</button>
    </div>
    <div class="below">
      {@render found()}
      <p class="muted">Watch the lights: the app can't tell whether one comes on.</p>
      {#each notes as n}<p class="note">{n}</p>{/each}
    </div>
  </section>
{:else if check?.ended}
  <section class={['line-check over panel', { compact }]} aria-label="Line check">
    <div class="below">
      <h3>{endedTitle(check.ended)}</h3>
      {#if check.dark.length}
        <p class="muted">You marked {check.dark.length === 1 ? 'this light' : `these ${check.dark.length} lights`} as not coming on.</p>
      {:else}
        <p class="muted">You didn't mark any lights.</p>
      {/if}
      {@render found()}
      {#if check.ended !== 'stopped'}<p class="muted">The stage went back to how it was.</p>{/if}
    </div>
    <div class="keys">
      <!-- The last light has no next one to buy time, so it can still be
           marked here. -->
      {#if check.ended === 'finished' && !marked}
        <button class="wide" onclick={() => mark(true)} tabindex="-1">The last one didn't light</button>
      {/if}
      <button onclick={startLineCheck} tabindex="-1">Check again</button>
      <button class="primary" onclick={() => conn.send({ type: 'close_line_check' })} tabindex="-1">Close</button>
    </div>
  </section>
{/if}

<style>
  .line-check {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(24rem, auto);
    gap: 12px 14px;
    padding: 12px 14px;
    flex: none;
  }
  .display {
    display: grid;
    align-content: center;
    gap: 4px;
    padding: 12px 16px;
    font-family: var(--font-mono);
  }
  .tag {
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--lcd-dim);
  }
  .name {
    font-size: var(--fs-2xl);
    font-weight: 500;
    line-height: 1.2;
    overflow-wrap: anywhere;
  }
  .addr {
    font-size: var(--fs-lg);
  }
  .keys {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 8px;
    align-content: center;
  }
  .keys button {
    grid-column: span 2;
    min-height: 40px;
  }
  .keys button.wide {
    grid-column: span 3;
  }
  .below {
    grid-column: 1 / -1;
    display: grid;
    gap: 6px;
    font-size: var(--fs-sm);
  }
  .over {
    align-items: start;
  }
  .over .below {
    grid-column: auto;
  }
  .over .keys {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  p {
    margin: 0;
  }
  .note {
    color: var(--warn);
  }
  .dark {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
    /* On a laptop a long list scrolls, so the stage stays in view. */
    max-height: 30vh;
    overflow-y: auto;
  }
  .compact .dark {
    max-height: none;
  }
  .dark li {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--accent-soft);
    font-size: var(--fs);
  }
  .dark b {
    display: block;
    font-weight: 600;
  }
  /* A phone, held in one hand next to the lights. */
  .compact {
    grid-template-columns: minmax(0, 1fr);
  }
  .compact .display {
    min-height: 9rem;
  }
  .compact .keys button {
    min-height: 56px;
  }
  .compact .keys button.wide {
    grid-column: 1 / -1;
  }
  .compact.over .keys button {
    flex: 1;
    min-height: 48px;
  }
  @media (max-width: 860px) {
    .line-check {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
