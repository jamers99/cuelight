<script lang="ts">
  import { dialogs } from './dialogs.svelte';

  const req = $derived(dialogs.current);
  let text = $state('');
  let checked = $state(false);

  $effect(() => {
    if (req) {
      text = req.value ?? '';
      checked = req.check?.value ?? false;
    }
  });

  function focus(el: HTMLElement) {
    el.focus();
    if (el instanceof HTMLInputElement) el.select();
  }

  function ok() {
    dialogs.finish(req?.kind === 'ask' ? text : '', checked);
  }
</script>

{#if req}
  <div class="backdrop" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && dialogs.finish(null)}>
    <div
      role="dialog"
      aria-modal="true"
      aria-label={req.title}
      class="frame"
      tabindex="-1"
      onkeydown={(e) => e.key === 'Escape' && dialogs.finish(null)}
    >
    <form
      class="dialog panel"
      aria-label={req.title}
      onsubmit={(e) => {
        e.preventDefault();
        ok();
      }}
    >
      <h3>{req.title}</h3>
      {#if req.body}<p class="body">{req.body}</p>{/if}
      {#if req.kind === 'ask'}
        <input bind:value={text} placeholder={req.placeholder ?? ''} {@attach focus} />
        {#if req.check}
          <label class="check">
            <input type="checkbox" bind:checked />
            {req.check.label}
          </label>
        {/if}
      {/if}
      <div class="buttons">
        <!-- A question starts on Cancel, so a Space (GO) or Enter out of
             habit doesn't replace or delete anything. -->
        <button
          type="button"
          class="quiet"
          onclick={() => dialogs.finish(null)}
          {@attach req.kind === 'confirm' ? focus : undefined}>Cancel</button
        >
        {#if req.kind === 'ask'}
          <button type="submit" class="primary">{req.ok}</button>
        {:else}
          <button type="submit" class={req.danger ? 'solid-danger' : 'primary'}>{req.ok}</button>
        {/if}
      </div>
    </form>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: #0009;
    display: grid;
    place-items: center;
    z-index: 100;
    padding: 16px;
  }
  .frame {
    width: min(26rem, 100%);
  }
  .dialog {
    width: 100%;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    background: var(--surface-2);
    border-color: var(--line-strong);
  }
  .body {
    margin: 0;
    color: var(--text-2);
  }
  input {
    width: 100%;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-2);
  }
  .check input {
    width: auto;
    margin: 0;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .solid-danger {
    background: var(--danger);
    color: white;
    font-weight: 600;
  }
</style>
