<script lang="ts">
  // The cue list: jump to a cue, rename, set fades, reorder, delete.
  import { conn } from './connection.svelte';
  import { dialogs } from './dialogs.svelte';
  import Icon from './Icon.svelte';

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

<section class="cues panel">
  <h2>Cues</h2>
  {#if cues.length === 0}
    <p class="muted empty">
      No cues yet. Pick lights on the stage, set them up, then press <b>Record new cue</b>.
    </p>
  {/if}
  <ol bind:this={listEl}>
    {#each cues as cue, i (cue.id)}
      <li data-index={i} class:current={i === current} class:next={i === next}>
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
            <button class="quiet" onclick={() => conn.send({ type: 'update_cue', index: i })} title="Save what's on stage into this cue" tabindex="-1">Update</button>
            <button class="quiet icon" onclick={() => conn.send({ type: 'move_cue', from: i, to: i - 1 })} disabled={i === 0} title="Move up" aria-label="Move up" tabindex="-1"><Icon name="up" /></button>
            <button class="quiet icon" onclick={() => conn.send({ type: 'move_cue', from: i, to: i + 1 })} disabled={i === cues.length - 1} title="Move down" aria-label="Move down" tabindex="-1"><Icon name="down" /></button>
            <button class="quiet icon danger" onclick={() => remove(i)} title="Delete" aria-label="Delete" tabindex="-1"><Icon name="x" /></button>
          </span>
        {:else}
          <span class="muted fade-ro">{fmt(cue.fade)}</span>
        {/if}
      </li>
    {/each}
  </ol>
</section>

<style>
  .cues {
    padding: 16px;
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
    margin: 0 -6px;
    padding: 0;
    overflow-y: auto;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 6px;
    border-radius: var(--radius-sm);
    box-shadow: inset 3px 0 0 transparent;
  }
  li:hover {
    background: var(--surface-2);
  }
  li.current {
    background: #1f9d5517;
    box-shadow: inset 3px 0 0 var(--go);
  }
  li.next {
    box-shadow: inset 3px 0 0 var(--line-strong);
  }
  .num {
    min-width: 34px;
    padding: 0 6px;
    background: transparent;
    color: var(--text-2);
  }
  li.current .num {
    color: var(--go-hover);
    font-weight: 600;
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
  .fade {
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .fade input {
    width: 60px;
    min-height: 28px;
    padding: 0 6px;
    margin-right: 2px;
  }
  .actions {
    display: flex;
    gap: 2px;
    opacity: 0.55;
  }
  li:hover .actions,
  li.current .actions {
    opacity: 1;
  }
  .actions button {
    min-height: 28px;
    padding: 0 8px;
    font-size: var(--fs-sm);
  }
  .actions .icon {
    padding: 0 6px;
  }
</style>
