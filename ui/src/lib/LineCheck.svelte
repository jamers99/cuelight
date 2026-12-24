<script lang="ts">
  // The preshow check, one light at a time, then the results. Every screen
  // shows it, so any of them can answer or stop it.
  import { conn } from './connection.svelte';
  import { hintText, startLineCheck } from './linecheck';

  let { compact = false }: { compact?: boolean } = $props();

  const st = $derived(conn.state);
  const check = $derived(st?.line_check ?? null);
  const lights = $derived(st?.show.lights ?? []);
  const light = $derived(lights.find((l) => l.id === check?.light));
  const notOn = $derived(check?.answers.filter((a) => !a.works).length ?? 0);
  const nameOf = (id: string) => lights.find((l) => l.id === id)?.name ?? id;

  // Things that would otherwise make a good light look dead, or the check
  // look wrong.
  const notes = $derived.by(() => {
    const out: string[] = [];
    if (!st || !check) return out;
    if (check.light) {
      const status = conn.meta?.output_status;
      if (conn.meta?.output === 'sim') out.push('The output is on Simulator, so nothing reaches the real lights.');
      else if (status && !status.ok) out.push(`The lights may not be getting anything: ${status.text}.`);
      if (st.blackout) out.push("Blackout is on. The check shows through it, and it's still on afterwards.");
      if (st.master < 1) out.push(`Master is at ${Math.round(st.master * 100)}%. The check ignores it.`);
    }
    if (check.skipped.length)
      out.push(`Left out, because the app can't bring them up: ${check.skipped.map(nameOf).join('; ')}.`);
    return out;
  });

  const send = (type: 'previous_line_check' | 'stop_line_check') => conn.send({ type });
  // Says which light it's for, so a double tap can't answer the next one too.
  const answer = (works: boolean) => check?.light && conn.send({ type: 'answer_line_check', light: check.light, works });
</script>

{#if check?.light}
  <section class={['line-check panel', { compact }]} aria-label="Preshow check">
    <div class="lcd display" data-testid="line-check">
      <span class="tag">Preshow check · {check.position} of {check.count}</span>
      <span class="name">{light?.name ?? check.light}</span>
      <span class="addr">DMX address {light?.address ?? '—'}</span>
    </div>
    <div class="keys">
      <button class="answer primary" onclick={() => answer(true)} tabindex="-1">Yes, it's on</button>
      <button class="answer" onclick={() => answer(false)} tabindex="-1">No</button>
      <button onclick={() => send('previous_line_check')} disabled={check.position === 1} tabindex="-1">Previous</button>
      <button class="danger" onclick={() => send('stop_line_check')} tabindex="-1">Stop</button>
    </div>
    {#if notes.length}
      <div class="below">
        {#each notes as n}<p class="note">{n}</p>{/each}
      </div>
    {/if}
  </section>
{:else if check}
  <section class={['line-check over panel', { compact }]} aria-label="Preshow check">
    <div class="below">
      <h3>Preshow check done</h3>
      <p class="muted">
        {notOn ? `${notOn} of ${check.count} didn't come on.` : `All ${check.count} came on.`}
        The stage went back to how it was.
      </p>
      <ul class="results" aria-label="Results">
        {#each check.answers as a (a.light)}
          <li class={{ dark: !a.works }}>
            <span class="row"><b>{nameOf(a.light)}</b><span class="said">{a.works ? 'On' : 'Not on'}</span></span>
            {#if !a.works}<span class="hint">{hintText(a, lights)}</span>{/if}
          </li>
        {/each}
      </ul>
      {#each notes as n}<p class="note">{n}</p>{/each}
    </div>
    <div class="keys">
      <button onclick={() => send('previous_line_check')} tabindex="-1">Previous</button>
      <button onclick={startLineCheck} tabindex="-1">Check again</button>
      <button class="primary" onclick={() => send('stop_line_check')} tabindex="-1">Close</button>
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
    grid-template-columns: repeat(2, 1fr);
    gap: 8px;
    align-content: center;
  }
  .keys button {
    min-height: 40px;
  }
  .keys .answer {
    min-height: 56px;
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
  .results {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 4px;
    /* On a laptop a long list scrolls, so the stage stays in view. */
    max-height: 30vh;
    overflow-y: auto;
  }
  .compact .results {
    max-height: none;
  }
  .results li {
    display: grid;
    gap: 2px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    font-size: var(--fs);
  }
  .results li.dark {
    background: var(--accent-soft);
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 10px;
  }
  .row b {
    font-weight: 600;
  }
  .said {
    font-family: var(--font-mono);
    color: var(--muted);
  }
  .dark .said {
    color: var(--accent);
  }
  .hint {
    font-size: var(--fs-sm);
  }
  /* A phone, held in one hand next to the lights. */
  .compact {
    grid-template-columns: minmax(0, 1fr);
  }
  .compact .display {
    min-height: 9rem;
  }
  .compact .keys button {
    min-height: 48px;
  }
  .compact .keys .answer {
    min-height: 72px;
  }
  .compact.over .keys button {
    flex: 1;
  }
  @media (max-width: 860px) {
    .line-check {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
