<script lang="ts">
  import { conn } from './connection.svelte';

  let { showDmx = $bindable(false) }: { showDmx?: boolean } = $props();

  const meta = $derived(conn.meta);
  const st = $derived(conn.state);
  const showMode = $derived(meta?.show_mode ?? false);

  let menu = $state<null | 'file' | 'output'>(null);

  function ask(question: string, start = '') {
    const answer = prompt(question, start);
    return answer?.trim() || null;
  }

  function saveAs() {
    menu = null;
    const name = ask('Save the show as:', meta?.show_file ?? '');
    if (name) conn.send({ type: 'save_as', name });
  }

  function newShow() {
    menu = null;
    const name = ask('Name for the new show (same lights, empty cue list):');
    if (name) conn.send({ type: 'new_show', name });
  }

  function open(name: string) {
    menu = null;
    conn.send({ type: 'open', name });
  }

  function rename() {
    if (showMode) return;
    const name = ask('Show name:', st?.show.name ?? '');
    if (name) conn.send({ type: 'set_show_name', name });
  }

  function setOutput(output: 'sim' | 'enttec') {
    menu = null;
    conn.send({ type: 'set_output', output });
  }

  function toggleShowMode() {
    conn.send({ type: 'set_show_mode', on: !showMode });
  }
</script>

<svelte:window onclick={(e) => {
  if (!(e.target as HTMLElement).closest('.menu-wrap')) menu = null;
}} />

<header class="top">
  <div class="title">
    <button class="show-name" onclick={rename} title="Rename the show" tabindex="-1">
      {st?.show.name ?? 'Lights'}
    </button>
    {#if meta}
      <span class="saved muted" data-testid="saved">
        {#if meta.last_save_error}
          <span class="err">Not saved</span>
        {:else if meta.unsaved}
          Saving…
        {:else}
          Saved
        {/if}
      </span>
    {/if}
  </div>

  {#if !showMode}
    <div class="menu-wrap">
      <button onclick={() => (menu = menu === 'file' ? null : 'file')} tabindex="-1">File ▾</button>
      {#if menu === 'file'}
        <div class="menu panel">
          <button onclick={() => { menu = null; conn.send({ type: 'save' }); }}>Save now <span class="muted">Ctrl+S</span></button>
          <button onclick={saveAs}>Save as…</button>
          <button onclick={newShow}>New show…</button>
          {#if meta && meta.shows.length}
            <div class="sep muted">Open</div>
            {#each meta.shows as name}
              <button onclick={() => open(name)} class:here={name === meta.show_file}>{name}</button>
            {/each}
          {/if}
        </div>
      {/if}
    </div>
    <button onclick={() => conn.send({ type: 'undo' })} disabled={!st?.can_undo} title="Undo (Ctrl+Z)" tabindex="-1">Undo</button>
    <button onclick={() => conn.send({ type: 'redo' })} disabled={!st?.can_redo} title="Redo (Ctrl+Shift+Z)" tabindex="-1">Redo</button>
    <button onclick={() => (showDmx = !showDmx)} class:on={showDmx} tabindex="-1">DMX values</button>
  {/if}

  <div class="spacer"></div>

  {#if !conn.connected}
    <span class="pill bad">Reconnecting to the engine…</span>
  {/if}

  <div class="menu-wrap">
    <button
      class="pill"
      class:bad={meta && !meta.output_status.ok}
      class:enttec={meta?.output === 'enttec' && meta.output_status.ok}
      title={meta?.output_status.detail ?? ''}
      onclick={() => (menu = menu === 'output' ? null : 'output')}
      tabindex="-1"
      data-testid="output"
    >
      ● {meta?.output_status.text ?? '…'}
    </button>
    {#if menu === 'output'}
      <div class="menu panel right">
        <button onclick={() => setOutput('sim')} class:here={meta?.output === 'sim'}>Simulator only</button>
        <button onclick={() => setOutput('enttec')} class:here={meta?.output === 'enttec'}>ENTTEC DMX USB Pro</button>
        {#if meta?.output_status.detail}
          <p class="detail muted">{meta.output_status.detail}</p>
        {/if}
      </div>
    {/if}
  </div>

  <button class="mode" class:show={showMode} onclick={toggleShowMode} tabindex="-1" title="Show mode hides editing and keeps the screen awake">
    {showMode ? 'Show mode' : 'Program mode'}
  </button>
</header>

<style>
  .top {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.6rem 1rem;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 0.6rem;
    margin-right: 0.8rem;
  }
  .show-name {
    font-size: 1.15rem;
    font-weight: 700;
    background: none;
    border: none;
    padding: 0.2em 0.3em;
  }
  .saved {
    font-size: 0.85rem;
  }
  .err {
    color: var(--danger);
  }
  .spacer {
    flex: 1;
  }
  .on {
    border-color: var(--accent);
  }
  .menu-wrap {
    position: relative;
  }
  .menu {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    min-width: 14rem;
    padding: 0.4rem;
    gap: 2px;
    box-shadow: 0 10px 30px #0008;
  }
  .menu.right {
    left: auto;
    right: 0;
  }
  .menu button {
    text-align: left;
    background: none;
    border: none;
    display: flex;
    justify-content: space-between;
  }
  .menu button:hover {
    background: var(--panel-2);
  }
  .menu .here {
    color: #b8cdff;
  }
  .sep {
    font-size: 0.75rem;
    text-transform: uppercase;
    padding: 0.4rem 0.9rem 0.1rem;
  }
  .detail {
    margin: 0.3rem 0.6rem;
    font-size: 0.85rem;
    max-width: 22rem;
    white-space: pre-wrap;
  }
  .pill {
    border-radius: 999px;
    font-size: 0.9rem;
    color: #b8f0cc;
    border-color: #2e5b40;
  }
  .pill.enttec {
    color: #9fe3ff;
    border-color: #2b5870;
  }
  .pill.bad {
    color: #ffc9a8;
    border-color: #7a4a2a;
  }
  span.pill {
    padding: 0.45em 0.9em;
    border: 1px solid;
  }
  .mode.show {
    background: var(--danger);
    border-color: var(--danger);
    color: white;
    font-weight: 700;
  }
</style>
