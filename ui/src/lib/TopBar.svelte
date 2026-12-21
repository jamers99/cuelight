<script lang="ts">
  import { conn } from './connection.svelte';
  import { dialogs } from './dialogs.svelte';
  import Icon from './Icon.svelte';

  let {
    showDmx = $bindable(false),
    view = $bindable('cues'),
    onconnect,
  }: { showDmx?: boolean; view?: 'cues' | 'fixtures'; onconnect?: () => void } = $props();

  const meta = $derived(conn.meta);
  const st = $derived(conn.state);
  const showMode = $derived(meta?.show_mode ?? false);
  const remoteOn = $derived(meta?.remote.on ?? false);
  const agentsOn = $derived(meta?.agents.on ?? false);

  let menu = $state<null | 'file' | 'output'>(null);

  async function saveAs() {
    menu = null;
    const name = await dialogs.ask('Save the show as', { value: meta?.show_file ?? '', ok: 'Save' });
    if (name) conn.send({ type: 'save_as', name });
  }

  // A new show keeps the open show's lights unless unticked: usually it's
  // the same stage.
  async function newShow() {
    menu = null;
    const count = st?.show.lights.length ?? 0;
    const opts = { placeholder: 'Name, like Christmas Eve', ok: 'Make it' };
    if (!count) {
      const name = await dialogs.ask('New show', opts);
      if (name) conn.send({ type: 'new_show', name, keep_lights: false });
      return;
    }
    const lights = count === 1 ? '1 light' : `${count} lights`;
    const answer = await dialogs.askWithCheck('New show', {
      ...opts,
      check: { label: `Use the ${lights} from “${st?.show.name}”`, value: true },
    });
    if (answer) conn.send({ type: 'new_show', name: answer.text, keep_lights: answer.checked });
  }

  function open(name: string) {
    menu = null;
    conn.send({ type: 'open', name });
  }

  async function rename() {
    if (showMode) return;
    const name = await dialogs.ask('Show name', { value: st?.show.name ?? '', ok: 'Rename' });
    if (name) conn.send({ type: 'set_show_name', name });
  }

  function setOutput(output: 'sim' | 'enttec') {
    menu = null;
    conn.send({ type: 'set_output', output });
  }
</script>

<svelte:window
  onclick={(e) => {
    if (!(e.target as HTMLElement).closest('.menu-wrap')) menu = null;
  }}
/>

<header class="top">
  <div class="title">
    <button class="show-name quiet" onclick={rename} title="Rename the show" tabindex="-1">
      {st?.show.name ?? 'Cuelight'}
    </button>
    {#if meta}
      <span class="saved" data-testid="saved">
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
    <nav class="tabs" aria-label="Screens">
      <button class:sel={view === 'cues'} onclick={() => (view = 'cues')} tabindex="-1">Cues</button>
      <button class:sel={view === 'fixtures'} onclick={() => (view = 'fixtures')} tabindex="-1">Fixtures</button>
    </nav>

    <div class="tools">
      <div class="menu-wrap">
        <button class="quiet" onclick={() => (menu = menu === 'file' ? null : 'file')} tabindex="-1">
          File <Icon name="chevron" size={14} />
        </button>
        {#if menu === 'file'}
          <div class="menu panel">
            <button class="quiet" onclick={() => { menu = null; conn.send({ type: 'save' }); }}>Save now <span class="muted">Ctrl+S</span></button>
            <button class="quiet" onclick={saveAs}>Save as…</button>
            <button class="quiet" onclick={newShow}>New show…</button>
            {#if meta && meta.shows.length}
              <div class="sep">Open</div>
              {#each meta.shows as name}
                <button class="quiet" onclick={() => open(name)} class:here={name === meta.show_file}>{name}</button>
              {/each}
            {/if}
          </div>
        {/if}
      </div>
      <button class="quiet" onclick={() => conn.send({ type: 'undo' })} disabled={!st?.can_undo} title="Undo (Ctrl+Z)" tabindex="-1">Undo</button>
      <button class="quiet" onclick={() => conn.send({ type: 'redo' })} disabled={!st?.can_redo} title="Redo (Ctrl+Shift+Z)" tabindex="-1">Redo</button>
      {#if view === 'cues'}
        <button class="quiet dmx-btn" class:on={showDmx} onclick={() => (showDmx = !showDmx)} tabindex="-1">DMX values</button>
      {/if}
    </div>
  {/if}

  <div class="spacer"></div>

  {#if !conn.connected}
    <span class="status bad"><Icon name="dot" size={10} />Reconnecting…</span>
  {/if}

  {#if onconnect}
    <button
      class="quiet connect"
      onclick={onconnect}
      tabindex="-1"
      title="Phones, tablets and AI agents"
      aria-label="Connect phones, tablets and agents"
      data-testid="connect"
    >
      {#if remoteOn || agentsOn}
        <span class="dot-on" class:busy={meta?.agents.busy}></span>
      {/if}
      Connect
      {#if remoteOn && meta?.remote.devices}<span class="count num">{meta.remote.devices}</span>{/if}
    </button>
  {/if}

  <div class="menu-wrap">
    <button
      class="quiet status"
      class:bad={meta && !meta.output_status.ok}
      class:live={meta?.output === 'enttec' && meta.output_status.ok}
      title={meta?.output_status.detail ?? ''}
      onclick={() => (menu = menu === 'output' ? null : 'output')}
      disabled={conn.remote}
      tabindex="-1"
      data-testid="output"
    >
      <Icon name="dot" size={10} />
      {meta?.output_status.text ?? '…'}
    </button>
    {#if menu === 'output'}
      <div class="menu panel right">
        <button class="quiet" onclick={() => setOutput('sim')} class:here={meta?.output === 'sim'}>Simulator only</button>
        <button class="quiet" onclick={() => setOutput('enttec')} class:here={meta?.output === 'enttec'}>ENTTEC DMX USB Pro</button>
        {#if meta?.output_status.detail}
          <p class="detail muted">{meta.output_status.detail}</p>
        {/if}
      </div>
    {/if}
  </div>

  <button
    class="mode"
    onclick={() => conn.send({ type: 'set_show_mode', on: !showMode })}
    tabindex="-1"
    title="Show mode hides editing and keeps the screen awake"
    aria-label={showMode ? 'Show mode is on, switch to program mode' : 'Program mode, switch to show mode'}
  >
    <span class:sel={!showMode}>Program</span>
    <span class:sel={showMode} class="show">Show</span>
  </button>
</header>

<style>
  .top {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
    flex-wrap: wrap;
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin-right: 8px;
    min-width: 0;
  }
  .show-name {
    display: block;
    max-width: 16rem;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: var(--fs-lg);
    font-weight: 600;
    padding: 0 6px;
  }
  .saved {
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .err {
    color: var(--danger);
  }
  .tabs {
    display: flex;
    background: var(--bg);
    border-radius: var(--radius-sm);
    padding: 2px;
    margin-right: 6px;
  }
  .tabs button {
    min-height: 28px;
    background: transparent;
    color: var(--muted);
  }
  .tabs button.sel {
    background: var(--surface-3);
    color: var(--text);
  }
  .tools {
    display: flex;
    gap: 2px;
  }
  .spacer {
    flex: 1;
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
    padding: 4px;
    gap: 1px;
    background: var(--surface-2);
    border-color: var(--line-strong);
    box-shadow: 0 8px 24px #0006;
  }
  .menu.right {
    left: auto;
    right: 0;
  }
  .menu button {
    justify-content: space-between;
  }
  .menu button:hover:not(:disabled) {
    background: var(--surface-3);
  }
  .menu .here {
    color: var(--accent);
  }
  .sep {
    font-size: var(--fs-xs);
    color: var(--muted);
    padding: 8px 12px 2px;
  }
  .detail {
    margin: 4px 10px;
    font-size: var(--fs-sm);
    max-width: 22rem;
    white-space: pre-wrap;
  }
  .status {
    font-size: var(--fs-sm);
    color: var(--text-2);
    gap: 6px;
  }
  .status :global(svg) {
    color: var(--muted);
  }
  .status.live :global(svg) {
    color: var(--go-hover);
  }
  .status.bad :global(svg) {
    color: var(--warn);
  }
  span.status {
    display: inline-flex;
    align-items: center;
    padding: 0 8px;
  }
  .connect {
    font-size: var(--fs-sm);
    color: var(--text-2);
    gap: 5px;
  }
  .dot-on {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
  }
  .count {
    background: var(--surface-3);
    border-radius: 9px;
    padding: 0 6px;
    font-size: var(--fs-xs);
    color: var(--text);
  }
  .dot-on.busy {
    background: var(--warn);
  }
  .mode {
    padding: 2px;
    gap: 0;
    background: var(--bg);
    min-height: 32px;
  }
  .mode:hover:not(:disabled) {
    background: var(--bg);
  }
  .mode span {
    padding: 4px 10px;
    border-radius: 4px;
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .mode span.sel {
    background: var(--surface-3);
    color: var(--text);
  }
  @media (max-width: 1000px) {
    .dmx-btn,
    .saved {
      display: none;
    }
    .title {
      margin-right: 0;
    }
  }
  .mode span.show.sel {
    background: var(--danger);
    color: white;
    font-weight: 600;
  }
</style>
