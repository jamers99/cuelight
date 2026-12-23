<script lang="ts">
  // The Program / Show switch, at the top of every screen.
  import { conn } from './connection.svelte';
  import { dialogs } from './dialogs.svelte';

  const showMode = $derived(conn.meta?.show_mode ?? false);

  async function toggle() {
    const on = !showMode;
    // Phones and tablets ask before leaving show mode, in case of a stray tap.
    if (!on && conn.remote) {
      const ok = await dialogs.confirm('Leave show mode?', {
        body: 'Editing comes back on every screen.',
        ok: 'Leave show mode',
        cancelFirst: true,
      });
      if (!ok) return;
    }
    conn.send({ type: 'set_show_mode', on });
  }
</script>

<button
  class="mode"
  onclick={toggle}
  tabindex="-1"
  title="Show mode hides editing and keeps the screen awake"
  aria-label={showMode ? 'Show mode is on, switch to program mode' : 'Program mode, switch to show mode'}
>
  <span class={{ sel: !showMode }}><span class={['lamp', { on: !showMode }]}></span>Program</span>
  <span class={['show', { sel: showMode }]}><span class={['lamp', { on: showMode }]}></span>Show</span>
</button>

<style>
  .mode {
    padding: 0;
    gap: 6px;
    background: transparent;
    box-shadow: none;
    min-height: 32px;
    flex: none;
  }
  .mode:hover:not(:disabled) {
    background: transparent;
  }
  .mode:active:not(:disabled) {
    transform: none;
    box-shadow: none;
  }
  .mode > span {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 32px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    box-shadow: var(--key-edge);
    color: var(--muted);
  }
  .mode:hover > span:not(.sel) {
    background: var(--surface-3);
  }
  .mode > span.sel {
    color: var(--text);
  }
  .mode span.show.sel {
    color: #ffd2cc;
  }
  .show .lamp.on {
    background: var(--danger);
  }
</style>
