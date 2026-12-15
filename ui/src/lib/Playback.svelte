<script lang="ts">
  // Now and next, the fade bar, and the GO and Back buttons.
  import { conn } from './connection.svelte';

  let { compact = false }: { compact?: boolean } = $props();

  const st = $derived(conn.state);
  const cues = $derived(st?.show.cues ?? []);
  const current = $derived(st?.current ?? null);
  const next = $derived(st?.next ?? null);
  const fade = $derived(conn.frame?.fade ?? null);

  function fmt(s: number) {
    return Number.isInteger(s) ? `${s}s` : `${s.toFixed(1)}s`;
  }
</script>

<section class="playback panel" class:compact>
  <div class="now" data-testid="now">
    <span class="tag">Now</span>
    {#if current !== null && cues[current]}
      <span class="n num">{current + 1}</span>
      <span class="title">{cues[current].name}</span>
    {:else}
      <span class="title muted">Before cue 1</span>
    {/if}
  </div>
  <div class="next" data-testid="next">
    <span class="tag">Next</span>
    {#if next !== null && cues[next]}
      <span class="n num">{next + 1}</span>
      <span class="title">{cues[next].name}</span>
      <span class="muted fade-time">{fmt(cues[next].fade)}</span>
    {:else}
      <span class="title muted">End of the list</span>
    {/if}
  </div>

  <div class="progress" aria-hidden={!fade}>
    <div class="bar" style="width: {fade ? fade.progress * 100 : 0}%"></div>
  </div>
  <div class="remaining muted num">{fade ? `${fade.remaining.toFixed(1)}s left` : ''}</div>

  <div class="buttons">
    <button
      class="back"
      onclick={() => conn.send({ type: 'back' })}
      disabled={current === null}
      tabindex="-1"
      title="Back (B)">Back</button
    >
    <button
      class="go"
      onclick={() => conn.send({ type: 'go' })}
      disabled={next === null}
      tabindex="-1"
      title="GO (space bar)">GO</button
    >
  </div>
</section>

<style>
  .playback {
    padding: 16px;
    display: grid;
    gap: 6px;
  }
  .now,
  .next {
    display: flex;
    align-items: baseline;
    gap: 10px;
    min-width: 0;
  }
  .tag {
    font-size: var(--fs-xs);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    width: 36px;
    flex: none;
  }
  .now .title,
  .now .n {
    font-size: var(--fs-xl);
    font-weight: 600;
  }
  .now .n {
    color: var(--go-hover);
  }
  .next .title,
  .next .n {
    font-size: var(--fs-lg);
    color: var(--text-2);
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .fade-time {
    margin-left: auto;
    font-size: var(--fs-sm);
  }
  .progress {
    margin-top: 8px;
    height: 4px;
    background: var(--surface-3);
    border-radius: 2px;
    overflow: hidden;
  }
  .progress .bar {
    height: 100%;
    background: var(--go);
  }
  .remaining {
    font-size: var(--fs-xs);
    text-align: right;
    min-height: 16px;
  }
  .buttons {
    display: grid;
    grid-template-columns: 1fr 2.4fr;
    gap: 8px;
  }
  .go {
    background: var(--go);
    color: white;
    font-size: 28px;
    font-weight: 700;
    letter-spacing: 0.08em;
    min-height: 76px;
    border-radius: var(--radius);
  }
  .go:hover:not(:disabled) {
    background: var(--go-hover);
  }
  .back {
    font-size: var(--fs-lg);
    min-height: 76px;
    border-radius: var(--radius);
  }
  .compact .go,
  .compact .back {
    min-height: 120px;
  }
  .compact .go {
    font-size: 40px;
  }
</style>
