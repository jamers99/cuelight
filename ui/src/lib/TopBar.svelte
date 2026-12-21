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
    if (name) conn.send({ type: 'rename_show', name });
  }

  // Not really deleted: the file is set aside as .bak, out of the Open list.
  async function deleteShow(name: string) {
    menu = null;
    if (showMode || !meta) return;
    // The server skips shows that won't open, so don't name the next one.
    let then = '';
    if (name === meta.show_file) {
      const others = meta.shows.some((n) => n !== name);
      then = others ? ' Another show opens next.' : ' A new show opens next, with the same lights.';
    }
    const ok = await dialogs.confirm(`Delete “${name}”?`, {
      body: `It leaves the Open list, but its file stays in the shows folder with .bak on the end, so it can be brought back.${then}`,
      ok: 'Delete',
      danger: true,
    });
    if (ok) conn.send({ type: 'delete_show', name });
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
      <span class="saved label" data-testid="saved">
        {#if meta.last_save_error}
          <span class="lamp bad"></span><span class="err">Not saved</span>
        {:else if meta.unsaved}
          <span class="lamp busy"></span>Saving…
        {:else}
          <span class="lamp ok"></span>Saved
        {/if}
      </span>
    {/if}
  </div>

  {#if !showMode}
    <nav class="tabs" aria-label="Screens">
      <button class="led" class:on={view === 'cues'} onclick={() => (view = 'cues')} tabindex="-1">Cues</button>
      <button class="led" class:on={view === 'fixtures'} onclick={() => (view = 'fixtures')} tabindex="-1">Fixtures</button>
    </nav>

    <div class="tools">
      <div class="menu-wrap">
        <button onclick={() => (menu = menu === 'file' ? null : 'file')} tabindex="-1">
          File <Icon name="chevron" size={13} />
        </button>
        {#if menu === 'file'}
          <div class="menu panel">
            <button class="quiet" onclick={() => { menu = null; conn.send({ type: 'save' }); }}>Save now <span class="muted">Ctrl+S</span></button>
            <button class="quiet" onclick={saveAs}>Save as…</button>
            <button class="quiet" onclick={newShow}>New show…</button>
            {#if meta && meta.shows.length}
              <div class="sep">Open</div>
              {#each meta.shows as name}
                <div class="show-row">
                  <button class="quiet" onclick={() => open(name)} class:here={name === meta.show_file}>{name}</button>
                  {#if !conn.remote}
                    <button class="quiet icon del" onclick={() => deleteShow(name)} title="Delete “{name}”" aria-label="Delete “{name}”"><Icon name="trash" size={13} /></button>
                  {/if}
                </div>
              {/each}
            {/if}
            {#if !conn.remote}
              <div class="rule"></div>
              <button class="quiet" onclick={() => { menu = null; conn.send({ type: 'open_shows_folder' }); }}>Open shows folder</button>
            {/if}
          </div>
        {/if}
      </div>
      <button class="icon" onclick={() => conn.send({ type: 'undo' })} disabled={!st?.can_undo} title="Undo (Ctrl+Z)" aria-label="Undo" tabindex="-1"><Icon name="undo" size={15} /></button>
      <button class="icon" onclick={() => conn.send({ type: 'redo' })} disabled={!st?.can_redo} title="Redo (Ctrl+Shift+Z)" aria-label="Redo" tabindex="-1"><Icon name="redo" size={15} /></button>
      {#if view === 'cues'}
        <button class="led dmx-btn" class:on={showDmx} onclick={() => (showDmx = !showDmx)} tabindex="-1">DMX values</button>
      {/if}
    </div>
  {/if}

  <div class="spacer"></div>

  {#if !conn.connected}
    <span class="status-text bad"><span class="lamp bad"></span>Reconnecting…</span>
  {/if}

  {#if onconnect}
    <button
      class="led connect"
      class:on={remoteOn || agentsOn}
      class:busy={meta?.agents.busy}
      onclick={onconnect}
      tabindex="-1"
      title="Phones, tablets and AI agents"
      aria-label="Connect phones, tablets and agents"
      data-testid="connect"
    >
      Connect
      {#if remoteOn && meta?.remote.devices}<span class="lcd count">{meta.remote.devices}</span>{/if}
    </button>
  {/if}

  <div class="menu-wrap">
    <button
      class="lcd status"
      class:bad={meta && !meta.output_status.ok}
      class:live={meta?.output === 'enttec' && meta.output_status.ok}
      title={meta?.output_status.detail ?? ''}
      onclick={() => (menu = menu === 'output' ? null : 'output')}
      disabled={conn.remote}
      tabindex="-1"
      data-testid="output"
    >
      <span class="lamp"></span>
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
    <span class:sel={!showMode}><span class="lamp" class:on={!showMode}></span>Program</span>
    <span class:sel={showMode} class="show"><span class="lamp" class:on={showMode}></span>Show</span>
  </button>
</header>

<style>
  .top {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    background: #1b1c1e;
    box-shadow: 0 1px 0 #0b0c0d;
    flex-wrap: wrap;
    position: relative;
    z-index: 5;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-right: 10px;
    min-width: 0;
  }
  .show-name {
    display: block;
    max-width: 16rem;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: var(--fs-lg);
    font-weight: 600;
    color: var(--text);
    padding: 0 6px;
  }
  .saved {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .err {
    color: var(--danger);
  }
  .lamp.ok {
    background: var(--go-hover);
  }
  .lamp.busy {
    background: var(--warn);
  }
  .lamp.bad {
    background: var(--danger);
  }
  .tabs,
  .tools {
    display: flex;
    gap: 6px;
  }
  .tabs {
    margin-right: 6px;
  }
  .icon {
    padding: 0 9px;
  }
  .spacer {
    flex: 1;
  }
  .menu-wrap {
    position: relative;
  }
  .menu {
    position: absolute;
    top: calc(100% + 8px);
    left: 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    min-width: 14rem;
    padding: 4px;
    gap: 1px;
    background: var(--surface-2);
    box-shadow: var(--module-edge), 0 10px 28px #000a;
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
  .show-row {
    display: flex;
    gap: 1px;
  }
  .show-row > button:first-child {
    flex: 1;
    min-width: 0;
  }
  .menu .del {
    color: var(--muted);
    padding: 0 9px;
  }
  .menu .del:hover:not(:disabled) {
    color: var(--danger);
  }
  .rule {
    height: 1px;
    margin: 4px 8px;
    background: var(--line-strong);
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
    font-family: var(--font-mono);
    font-weight: 400;
    font-size: var(--fs-xs);
    letter-spacing: 0.02em;
    min-height: 32px;
  }
  .status:hover:not(:disabled) {
    background: #141917;
  }
  .status:active:not(:disabled) {
    transform: none;
    box-shadow: var(--lcd-edge);
  }
  .status:disabled {
    opacity: 1;
  }
  .status .lamp {
    background: var(--lcd-dim);
  }
  .status.live .lamp {
    background: var(--go-hover);
  }
  .status.bad .lamp {
    background: var(--warn);
  }
  .status-text {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    font-size: var(--fs-sm);
  }
  .status-text.bad {
    color: var(--warn);
  }
  .connect.busy::before {
    background: var(--warn);
  }
  .count {
    border-radius: 3px;
    padding: 0 5px;
    font-family: var(--font-mono);
    font-weight: 400;
  }
  .mode {
    padding: 0;
    gap: 6px;
    background: transparent;
    box-shadow: none;
    min-height: 32px;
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
  @media (max-width: 1000px) {
    .dmx-btn,
    .saved {
      display: none;
    }
    .title {
      margin-right: 0;
    }
  }
</style>
