<script lang="ts">
  import { onMount } from 'svelte';
  import { conn } from './lib/connection.svelte';
  import { dialogs } from './lib/dialogs.svelte';
  import { hotkeyFor, isTyping } from './lib/keys';
  import TopBar from './lib/TopBar.svelte';
  import Stage from './lib/Stage.svelte';
  import Playback from './lib/Playback.svelte';
  import CueList from './lib/CueList.svelte';
  import LivePanel from './lib/LivePanel.svelte';
  import Programmer from './lib/Programmer.svelte';
  import DmxPanel from './lib/DmxPanel.svelte';
  import Patch from './lib/Patch.svelte';
  import ConnectPanel from './lib/ConnectPanel.svelte';
  import JoinScreen from './lib/JoinScreen.svelte';
  import PhoneLayout from './lib/PhoneLayout.svelte';
  import Dialog from './lib/Dialog.svelte';
  import LineCheck from './lib/LineCheck.svelte';
  import EmptyStage from './lib/EmptyStage.svelte';

  let showDmx = $state(false);
  let view = $state<'cues' | 'fixtures'>('cues');
  let connectOpen = $state(false);
  let width = $state(1200);
  const showMode = $derived(conn.meta?.show_mode ?? false);
  const meta = $derived(conn.meta);
  const phone = $derived(width < 700);
  const laptop = $derived(!!conn.session && !conn.remote);
  const agentBusy = $derived(laptop && !!meta?.agents.on && !!meta?.agents.busy);
  const checking = $derived(!!conn.state?.line_check && conn.state.line_check.ended === null);
  const noLights = $derived(conn.state?.show.lights.length === 0);

  // Show mode is for running the show, so it always shows the cues.
  $effect(() => {
    if (showMode) view = 'cues';
  });

  onMount(() => conn.start());

  const isSpace = (e: KeyboardEvent) => e.key === ' ' || e.code === 'Space';

  // Space is GO. Handle it before any focused button can, on key down and key
  // up, so a focused button never gets pressed by it too.
  function onKeyDown(e: KeyboardEvent) {
    if (dialogs.open || connectOpen || !conn.state) return;
    const action = hotkeyFor(e);
    if (!action) {
      // A held-down Space outside a text box still mustn't press buttons.
      if (isSpace(e) && !isTyping(e.target)) e.preventDefault();
      return;
    }
    e.preventDefault();
    switch (action) {
      case 'go':
        conn.send({ type: 'go' });
        break;
      case 'back':
        conn.send({ type: 'back' });
        break;
      case 'undo':
        if (!showMode) conn.send({ type: 'undo' });
        break;
      case 'redo':
        if (!showMode) conn.send({ type: 'redo' });
        break;
      case 'save':
        conn.send({ type: 'save' });
        break;
    }
  }

  function onKeyUp(e: KeyboardEvent) {
    if (dialogs.open || connectOpen) return;
    if (isSpace(e) && !isTyping(e.target)) e.preventDefault();
  }
</script>

<svelte:window bind:innerWidth={width} onkeydowncapture={onKeyDown} onkeyupcapture={onKeyUp} />

{#if conn.needsCode}
  <JoinScreen />
{:else if phone && conn.state}
  <PhoneLayout />
{:else}
  <div class={['app', { 'show-mode': showMode }]}>
    <TopBar bind:showDmx bind:view onconnect={laptop ? () => (connectOpen = true) : undefined} />

    {#if meta?.resumed}
      <div class="banner warn" role="status">
        <span>{meta.resumed}</span>
        <button onclick={() => conn.send({ type: 'dismiss_resumed' })}>OK, carry on</button>
        <button class="quiet" onclick={() => conn.send({ type: 'start_from_top' })}>Fade out and start from the top</button>
      </div>
    {/if}
    {#if meta?.open_problem}
      <div class="banner bad" role="alert" data-testid="open-problem">
        <span>{meta.open_problem}</span>
        <button onclick={() => conn.send({ type: 'dismiss_open_problem' })}>OK</button>
      </div>
    {/if}
    {#if meta?.last_save_error}
      <div class="banner bad" role="alert">{meta.last_save_error}</div>
    {/if}
    {#if agentBusy}
      <div class="banner info" role="status" data-testid="agent-busy">
        <span>An agent is changing the show{meta?.agents.activity[0] ? `: ${meta.agents.activity[0].text}` : '.'}</span>
        <button onclick={() => conn.send({ type: 'set_agents', on: false })}>Stop agents</button>
      </div>
    {/if}

    {#if conn.state?.line_check}
      <div class="check"><LineCheck /></div>
    {/if}

    {#if !conn.state}
      <div class="loading muted">Connecting to the lights…</div>
    {:else if view === 'fixtures' && !showMode}
      <Patch />
    {:else}
      <main>
        <div class="left">
          <section class="stage-wrap panel" aria-label="Stage">
            <h2>Stage</h2>
            <Stage mode={showMode ? 'view' : 'pick'} fill={width > 1000} />
            {#if noLights && !showMode}
              <EmptyStage
                onsetup={() => (view = 'fixtures')}
                onagents={laptop ? () => (connectOpen = true) : undefined}
              />
            {/if}
          </section>
          <!-- The lights can't be changed during a line check. -->
          {#if !showMode && !checking}
            <Programmer />
          {/if}
          {#if showDmx && !showMode}
            <DmxPanel />
          {/if}
        </div>
        <div class="right">
          <section class="playback-wrap panel" aria-label="Playback">
            <h2>Playback</h2>
            <Playback />
            <LivePanel />
          </section>
          <CueList editable={!showMode} />
        </div>
      </main>
    {/if}
  </div>
{/if}

{#if conn.error}
  <div class="toast" role="alert">{conn.error}</div>
{/if}
{#if connectOpen && laptop}
  <ConnectPanel onclose={() => (connectOpen = false)} />
{/if}
<Dialog />

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  main {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.7fr) minmax(22rem, 1fr);
    gap: var(--gap);
    padding: var(--gap);
  }
  .left,
  .right {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    min-height: 0;
    overflow-y: auto;
  }
  .stage-wrap,
  .playback-wrap {
    padding: 12px 14px 14px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .stage-wrap h2,
  .playback-wrap h2 {
    margin: 0;
  }
  /* The stage takes the height that's left, so the record buttons stay in
     view on a laptop and the stage grows in show mode. */
  .stage-wrap {
    position: relative;
    flex: 1 0 auto;
    min-height: 300px;
  }
  .check {
    padding: var(--gap) var(--gap) 0;
  }
  .loading {
    margin: auto;
    font-size: var(--fs-lg);
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-sm);
  }
  .banner span {
    flex: 1;
  }
  .banner.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .banner.bad {
    background: var(--danger-soft);
    color: #ff9a9d;
  }
  .banner.info {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .banner button {
    color: var(--text);
  }
  .toast {
    position: fixed;
    bottom: 20px;
    left: 50%;
    transform: translateX(-50%);
    background: var(--surface-2);
    border: 1px solid var(--danger);
    color: var(--text);
    padding: 10px 16px;
    border-radius: var(--radius);
    z-index: 120;
    max-width: calc(100% - 32px);
    box-shadow: 0 8px 24px #0006;
  }
  @media (max-width: 1000px) {
    main {
      grid-template-columns: 1fr;
      overflow-y: auto;
    }
    .left,
    .right {
      overflow: visible;
    }
    .right {
      order: -1;
    }
    .stage-wrap {
      min-height: 0;
    }
  }
</style>
