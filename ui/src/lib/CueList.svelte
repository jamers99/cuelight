<script lang="ts">
  // Now / next shown large, GO and Back, then the cue list.
  import { conn } from './connection.svelte';

  let { editable = true }: { editable?: boolean } = $props();

  const st = $derived(conn.state);
  const cues = $derived(st?.show.cues ?? []);
  const current = $derived(st?.current ?? null);
  const next = $derived(st?.next ?? null);
  const fade = $derived(conn.frame?.fade ?? null);

  let renaming = $state<number | null>(null);
  let renameText = $state('');

  function startRename(i: number) {
    if (!editable) return;
    renaming = i;
    renameText = cues[i].name;
  }

  function finishRename(i: number) {
    if (renaming !== i) return;
    renaming = null;
    const name = renameText.trim();
    if (name && name !== cues[i].name) conn.send({ type: 'rename_cue', index: i, name });
  }

  function setFade(i: number, value: string) {
    const fade = Number(value);
    if (Number.isFinite(fade) && fade >= 0) conn.send({ type: 'set_cue_fade', index: i, fade });
  }

  function remove(i: number) {
    if (confirm(`Delete cue ${i + 1} (${cues[i].name})?`)) conn.send({ type: 'delete_cue', index: i });
  }

  function focusOnMount(el: HTMLInputElement) {
    el.focus();
    el.select();
  }

  // Keep the live cue in view.
  let listEl = $state<HTMLOListElement | null>(null);
  $effect(() => {
    if (current === null || !listEl) return;
    listEl.querySelector(`[data-index="${current}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  function fmt(s: number) {
    return Number.isInteger(s) ? `${s}s` : `${s.toFixed(1)}s`;
  }
</script>

<section class="playback panel">
  <div class="nownext">
    <div class="now" data-testid="now">
      <span class="tag">Now</span>
      {#if current !== null && cues[current]}
        <span class="num">{current + 1}</span>
        <span class="title">{cues[current].name}</span>
      {:else}
        <span class="title muted">Before cue 1</span>
      {/if}
    </div>
    <div class="next" data-testid="next">
      <span class="tag">Next</span>
      {#if next !== null && cues[next]}
        <span class="num">{next + 1}</span>
        <span class="title">{cues[next].name}</span>
        <span class="muted">{fmt(cues[next].fade)} fade</span>
      {:else}
        <span class="title muted">End of the list</span>
      {/if}
    </div>
  </div>

  <div class="progress" aria-hidden={!fade}>
    <div class="bar" style="width: {fade ? fade.progress * 100 : 0}%"></div>
    {#if fade}<span class="remaining">{fade.remaining.toFixed(1)}s</span>{/if}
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
</section>

<section class="cues panel">
  <h2>Cue list</h2>
  {#if cues.length === 0}
    <p class="muted empty">
      No cues yet. Click lights on the stage, set them up, then press <b>Record new cue</b>.
    </p>
  {/if}
  <ol bind:this={listEl}>
    {#each cues as cue, i (cue.id)}
      <li
        data-index={i}
        class:current={i === current}
        class:next={i === next}
      >
        <button class="num" onclick={() => conn.send({ type: 'goto_cue', index: i })} title="Go to this cue" tabindex="-1">
          {i + 1}
        </button>
        {#if renaming === i}
          <input
            class="rename"
            bind:value={renameText}
            use:focusOnMount
            onblur={() => finishRename(i)}
            onkeydown={(e) => {
              if (e.key === 'Enter') finishRename(i);
              if (e.key === 'Escape') renaming = null;
            }}
          />
        {:else}
          <span class="name" ondblclick={() => startRename(i)} role="textbox" tabindex="-1" aria-readonly={!editable}>
            {cue.name}
          </span>
        {/if}
        {#if editable}
          <label class="fade" title="Fade time in seconds">
            <input
              type="number"
              min="0"
              max="600"
              step="0.5"
              value={cue.fade}
              onchange={(e) => setFade(i, e.currentTarget.value)}
            />s
          </label>
          <span class="actions">
            <button onclick={() => conn.send({ type: 'update_cue', index: i })} title="Save what's on stage into this cue" tabindex="-1">Update</button>
            <button onclick={() => conn.send({ type: 'move_cue', from: i, to: i - 1 })} disabled={i === 0} title="Move up" tabindex="-1">↑</button>
            <button onclick={() => conn.send({ type: 'move_cue', from: i, to: i + 1 })} disabled={i === cues.length - 1} title="Move down" tabindex="-1">↓</button>
            <button onclick={() => remove(i)} title="Delete" class="del" tabindex="-1">✕</button>
          </span>
        {:else}
          <span class="muted">{fmt(cue.fade)}</span>
        {/if}
      </li>
    {/each}
  </ol>
</section>

<style>
  .playback {
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
  }
  .nownext {
    display: grid;
    gap: 0.5rem;
  }
  .now,
  .next {
    display: flex;
    align-items: baseline;
    gap: 0.6rem;
    min-width: 0;
  }
  .now .title {
    font-size: 1.9rem;
    font-weight: 700;
  }
  .now .num {
    font-size: 1.9rem;
    font-weight: 700;
    color: var(--go-hover);
  }
  .next .title,
  .next .num {
    font-size: 1.3rem;
    font-weight: 600;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--muted);
    width: 2.6rem;
    flex: none;
  }
  .progress {
    position: relative;
    height: 6px;
    background: var(--panel-2);
    border-radius: 3px;
  }
  .progress .bar {
    position: absolute;
    inset: 0 auto 0 0;
    background: var(--go);
    border-radius: 3px;
  }
  .remaining {
    position: absolute;
    right: 0;
    top: 8px;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .buttons {
    display: grid;
    grid-template-columns: 1fr 2.4fr;
    gap: 0.6rem;
    margin-top: 0.6rem;
  }
  .go {
    background: var(--go);
    border-color: var(--go);
    color: white;
    font-size: 2rem;
    font-weight: 800;
    padding: 0.6em;
    letter-spacing: 0.06em;
  }
  .go:hover:not(:disabled) {
    background: var(--go-hover);
    border-color: var(--go-hover);
  }
  .back {
    font-size: 1.1rem;
  }
  .cues {
    padding: 1rem;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .empty {
    margin: 0;
    line-height: 1.5;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow-y: auto;
  }
  li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.35rem 0.4rem;
    border-radius: 8px;
    border: 1px solid transparent;
  }
  li.current {
    background: #1a3a28;
    border-color: var(--go);
  }
  li.next {
    border-color: #3b4252;
    border-style: dashed;
  }
  .num {
    min-width: 2.2rem;
    padding: 0.2em 0.4em;
    font-variant-numeric: tabular-nums;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rename {
    flex: 1;
    min-width: 0;
  }
  .fade input {
    width: 4.2rem;
    padding: 0.2em 0.4em;
  }
  .fade {
    color: var(--muted);
    font-size: 0.9rem;
  }
  .actions {
    display: flex;
    gap: 0.25rem;
  }
  .actions button {
    padding: 0.2em 0.5em;
    font-size: 0.85rem;
  }
  .del:hover {
    color: var(--danger);
  }
</style>
