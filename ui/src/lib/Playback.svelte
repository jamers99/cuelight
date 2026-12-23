<script lang="ts">
  // Now and next, the fade bar, the GO and Back buttons, and the fade
  // override (every fade takes the picked time until it's turned off).
  import { conn } from './connection.svelte';
  import { overrideLabel, pad, seconds } from './format';

  let { compact = false }: { compact?: boolean } = $props();

  const st = $derived(conn.state);
  const cues = $derived(st?.show.cues ?? []);
  const current = $derived(st?.current ?? null);
  const next = $derived(st?.next ?? null);
  const fade = $derived(conn.frame?.fade ?? null);
  const override = $derived(st?.fade_override ?? null);
  const OVERRIDES = [null, 0, 2, 5, 10];

  // The fade meter's segments. The lit count only changes 24 times a fade,
  // so the segments don't re-render on every frame.
  const SEGMENTS = 24;
  const lit = $derived(fade ? Math.ceil(fade.progress * SEGMENTS) : 0);
</script>

<section class={['playback', { compact }]}>
  <div class="lcd display">
    <div class="now" data-testid="now">
      <span class="tag">Now</span>
      {#if current !== null && cues[current]}
        <span class="n">{pad(current + 1)}</span>
        <span class="title">{cues[current].name}</span>
      {:else}
        <span class="title dim">Before cue 1</span>
      {/if}
    </div>
    <div class="next" data-testid="next">
      <span class="tag">Next</span>
      {#if next !== null && cues[next]}
        <span class="n">{pad(next + 1)}</span>
        <span class="title">{cues[next].name}</span>
        <span class="fade-time">
          {seconds(cues[next].fade)}
          {#if override !== null}<span class="override-time">→ {overrideLabel(override)}</span>{/if}
        </span>
      {:else}
        <span class="title dim">End of the list</span>
      {/if}
    </div>
    <div class="meter" aria-hidden="true">
      {#each { length: SEGMENTS }, i}
        <span class={{ lit: i < lit }}></span>
      {/each}
    </div>
    <div class="remaining">{fade ? `${fade.remaining.toFixed(1)}s left` : ''}</div>
  </div>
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
  <div class={['override', { on: override !== null }]} role="group" aria-label="Fade override">
    <span class="label">Fade</span>
    {#each OVERRIDES as value (value)}
      <button
        class={{ sel: override === value, time: !!value }}
        aria-pressed={override === value}
        aria-label={value === null ? "Fade: each cue's own time" : `Fade override ${overrideLabel(value)}`}
        title={value === null ? "Each cue fades in its own saved time" : `Every fade takes ${overrideLabel(value)}`}
        onclick={() => conn.send({ type: 'set_fade_override', seconds: value })}
        tabindex="-1">{value === null ? 'Cue' : overrideLabel(value)}</button
      >
    {/each}
  </div>
</section>

<style>
  .playback {
    display: grid;
    gap: 12px;
  }
  .display {
    padding: 12px 14px 8px;
    display: grid;
    gap: 6px;
    font-family: var(--font-mono);
  }
  .now,
  .next {
    display: flex;
    align-items: baseline;
    gap: 12px;
    min-width: 0;
  }
  .tag {
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--lcd-dim);
    width: 40px;
    flex: none;
  }
  .now .title,
  .now .n {
    font-size: 19px;
    font-weight: 500;
  }
  .now .n {
    color: var(--lcd-go);
  }
  .next {
    color: var(--lcd-dim);
  }
  .next .n,
  .next .title {
    color: #a9bab0;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .dim {
    color: var(--lcd-dim);
  }
  .fade-time {
    margin-left: auto;
    font-size: var(--fs-xs);
  }
  .meter {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    gap: 3px;
    margin-top: 6px;
  }
  .meter span {
    height: 6px;
    border-radius: 1px;
    background: #1a2420;
  }
  .meter span.lit {
    background: var(--go-hover);
  }
  .remaining {
    font-size: 11px;
    color: var(--lcd-dim);
    text-align: right;
    min-height: 15px;
  }
  .buttons {
    display: grid;
    grid-template-columns: 1fr 2.4fr;
    gap: 10px;
  }
  .go {
    background: var(--go);
    color: var(--on-go);
    box-shadow: inset 0 1px 0 #5fd492, 0 3px 0 #0f4f2b;
    font-size: 30px;
    letter-spacing: 0.18em;
    min-height: 84px;
    border-radius: 6px;
  }
  .go:hover:not(:disabled) {
    background: var(--go-hover);
  }
  .back {
    font-size: 15px;
    min-height: 84px;
    border-radius: 6px;
  }
  .override {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .override .label {
    font-family: var(--font-label);
    font-size: var(--fs-xs);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
    margin-right: 6px;
  }
  .override.on .label,
  .override-time {
    color: var(--accent);
  }
  .override button {
    flex: 1;
    min-height: 30px;
    padding: 0 6px;
    font-size: var(--fs-xs);
    color: var(--text-2);
  }
  .override button.time {
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
    text-transform: none;
    letter-spacing: 0;
  }
  .override button.sel {
    background: var(--surface-3);
    color: var(--text);
  }
  .override.on button.sel {
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: inset 0 1px 0 #ff9461, 0 2px 0 #7a2a08;
  }
  .compact .override button {
    min-height: 40px;
  }
  .compact .go,
  .compact .back {
    min-height: 120px;
  }
  .compact .go {
    font-size: 40px;
  }
</style>
