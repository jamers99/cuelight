<script lang="ts">
  // The cue list: jump to a cue, rename, set fades, reorder, delete.
  import { conn } from './connection.svelte';
  import { dialogs } from './dialogs.svelte';
  import Icon from './Icon.svelte';
  import { pad, seconds } from './format';

  let { editable = true }: { editable?: boolean } = $props();

  const st = $derived(conn.state);
  const cues = $derived(st?.show.cues ?? []);
  const current = $derived(st?.current ?? null);
  const next = $derived(st?.next ?? null);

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

  async function remove(i: number) {
    const cue = cues[i];
    if (await dialogs.confirm(`Delete cue ${i + 1}?`, { body: cue.name, ok: 'Delete', danger: true })) {
      conn.send({ type: 'delete_cue', index: i });
    }
  }

  function focusOnMount(el: HTMLInputElement) {
    el.focus();
    el.select();
  }

  // Keep the live cue in view. Scroll only the list: scrollIntoView would
  // also scroll the page, and on a phone that can push GO off the screen.
  let listEl = $state<HTMLOListElement | null>(null);
  $effect(() => {
    if (current === null || !listEl) return;
    const row = listEl.querySelector(`[data-index="${current}"]`);
    if (!row) return;
    const r = row.getBoundingClientRect();
    const box = listEl.getBoundingClientRect();
    if (r.top < box.top) listEl.scrollTop -= box.top - r.top;
    else if (r.bottom > box.bottom) listEl.scrollTop += r.bottom - box.bottom;
  });
</script>

<section class="cues panel">
  <div class="head"><h2>Cue list</h2><h2>Fade</h2></div>
  <div class="lcd screen">
    {#if cues.length === 0}
      <p class="empty">
        No cues yet. Pick lights on the stage, set them up, then press <b>Record new cue</b>.
      </p>
    {/if}
    <ol bind:this={listEl}>
      {#each cues as cue, i (cue.id)}
        <li data-index={i} class:current={i === current} class:next={i === next} class:tap={!editable}>
          <!-- Running the show (not editable), this button covers the whole
               row, so a tap anywhere on it goes to the cue. -->
          <button
            class="num bare"
            onclick={() => conn.send({ type: 'goto_cue', index: i })}
            onmousedown={(e) => e.preventDefault()}
            title="Go to this cue"
            aria-label={editable ? undefined : `Go to cue ${i + 1}, ${cue.name}`}
            tabindex="-1"
          >
            {pad(i + 1)}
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
            <span
              class="name"
              ondblclick={() => startRename(i)}
              role="textbox"
              tabindex="-1"
              aria-readonly={!editable}
              title={editable ? 'Double-click to rename' : ''}
            >
              {cue.name}
            </span>
          {/if}
          {#if i === current}<span class="tag">Live</span>{:else if i === next}<span class="tag">Next</span>{/if}
          {#if editable}
            <span class="actions">
              <button class="icon" onclick={() => conn.send({ type: 'update_cue', index: i })} title="Save what's on stage into this cue" tabindex="-1">Update</button>
              <button class="icon" onclick={() => conn.send({ type: 'move_cue', from: i, to: i - 1 })} disabled={i === 0} title="Move up" aria-label="Move up" tabindex="-1"><Icon name="up" size={14} /></button>
              <button class="icon" onclick={() => conn.send({ type: 'move_cue', from: i, to: i + 1 })} disabled={i === cues.length - 1} title="Move down" aria-label="Move down" tabindex="-1"><Icon name="down" size={14} /></button>
              <button class="icon danger" onclick={() => remove(i)} title="Delete" aria-label="Delete" tabindex="-1"><Icon name="x" size={14} /></button>
            </span>
            <label class="fade" title="Fade time in seconds">
              <input
                type="number"
                min="0"
                max="600"
                step="0.5"
                value={cue.fade}
                aria-label="Fade for cue {i + 1}"
                onchange={(e) => setFade(i, e.currentTarget.value)}
              />s
            </label>
          {:else}
            <span class="fade">{seconds(cue.fade)}</span>
          {/if}
        </li>
      {/each}
    </ol>
  </div>
</section>

<style>
  .cues {
    padding: 12px 14px 14px;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .head {
    display: flex;
    justify-content: space-between;
  }
  .screen {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 6px;
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
  }
  .empty {
    margin: 8px 10px;
    line-height: 1.5;
    color: var(--lcd-dim);
    font-family: var(--font);
  }
  .empty b {
    color: var(--lcd-text);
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
    gap: 10px;
    min-height: 32px;
    padding: 0 6px 0 2px;
    border-radius: 2px;
    color: #8fa197;
  }
  li:hover {
    background: #161c19;
  }
  li.tap {
    position: relative;
    min-height: 40px;
  }
  li.tap .num::after {
    content: '';
    position: absolute;
    inset: 0;
  }
  li.tap:active {
    background: #ffffff10;
  }
  li.next {
    color: var(--lcd-text);
  }
  /* The live cue: green type on a dim green band, readable with the
     screen turned down in a dark booth, without a bright block of color. */
  li.current {
    background: #132a1c;
    color: var(--lcd-go);
    box-shadow: inset 3px 0 0 var(--lcd-go);
  }
  li.current:hover {
    background: #17331f;
  }
  .num {
    min-width: 34px;
    min-height: 26px;
    padding: 0 6px;
  }
  li:not(.tap) .num:hover {
    background: #ffffff14;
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
    min-height: 26px;
  }
  .tag {
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .fade {
    color: inherit;
    font-size: var(--fs-xs);
    width: 4.2rem;
    text-align: right;
    flex: none;
  }
  .fade input {
    width: 3.4rem;
    min-height: 24px;
    padding: 0 6px;
    background: transparent;
    box-shadow: none;
    color: inherit;
    font-size: var(--fs-xs);
    text-align: right;
    border-radius: 3px;
    -moz-appearance: textfield;
    appearance: textfield;
  }
  .fade input::-webkit-inner-spin-button,
  .fade input::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }
  /* The same inset editor as every other field, shown when you point at
     the row or type in it. */
  li:hover .fade input,
  .fade input:focus {
    background: #050706;
    box-shadow:
      inset 0 1px 3px #000,
      0 0 0 1px #2c3530;
  }
  .actions {
    display: none;
    gap: 3px;
  }
  li:hover .actions,
  li:focus-within .actions {
    display: flex;
  }
  /* A touch screen has no hover, so the row keys stay out. */
  @media (hover: none) {
    .actions {
      display: flex;
    }
  }
  .actions button {
    min-height: 24px;
    padding: 0 7px;
    font-size: 11px;
    color: var(--text);
  }
  .actions .danger {
    color: var(--danger);
  }
</style>
