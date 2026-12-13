<script lang="ts">
  import { onMount } from 'svelte';
  import { conn } from './lib/connection.svelte';
  import { hotkeyFor, isTyping } from './lib/keys';
  import TopBar from './lib/TopBar.svelte';
  import Stage from './lib/Stage.svelte';
  import CueList from './lib/CueList.svelte';
  import LivePanel from './lib/LivePanel.svelte';
  import Programmer from './lib/Programmer.svelte';
  import DmxPanel from './lib/DmxPanel.svelte';

  let showDmx = $state(false);
  const showMode = $derived(conn.meta?.show_mode ?? false);
  const meta = $derived(conn.meta);

  onMount(() => conn.start());

  const isSpace = (e: KeyboardEvent) => e.key === ' ' || e.code === 'Space';

  // Space is GO. Handle it before any focused button can, on key down and key
  // up, so a focused button never gets pressed by it too.
  function onKeyDown(e: KeyboardEvent) {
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
    if (isSpace(e) && !isTyping(e.target)) e.preventDefault();
  }
</script>

<svelte:window onkeydowncapture={onKeyDown} onkeyupcapture={onKeyUp} />

<div class="app" class:show-mode={showMode}>
  <TopBar bind:showDmx />

  {#if meta?.resumed}
    <div class="banner warn" role="status">
      <span>{meta.resumed}</span>
      <button onclick={() => conn.send({ type: 'dismiss_resumed' })}>OK, carry on</button>
      <button onclick={() => conn.send({ type: 'start_from_top' })}>Fade out and start from the top</button>
    </div>
  {/if}
  {#if meta?.last_save_error}
    <div class="banner bad" role="alert">{meta.last_save_error}</div>
  {/if}
  {#if meta?.show_mode_problem}
    <div class="banner warn" role="status">{meta.show_mode_problem}. Keep an eye on the screen lock.</div>
  {/if}
  {#if conn.error}
    <div class="toast" role="alert">{conn.error}</div>
  {/if}

  {#if !conn.state}
    <div class="loading muted">Connecting to the engine…</div>
  {:else}
    <main>
      <div class="left">
        <section class="stage-wrap panel">
          <Stage editable={!showMode} />
        </section>
        <LivePanel />
        {#if !showMode}
          <Programmer />
        {/if}
        {#if showDmx && !showMode}
          <DmxPanel />
        {/if}
      </div>
      <div class="right">
        <CueList editable={!showMode} />
      </div>
    </main>
  {/if}
</div>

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
    gap: 0.8rem;
    padding: 0.8rem;
  }
  .left,
  .right {
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
    min-height: 0;
    overflow-y: auto;
  }
  .stage-wrap {
    padding: 0.4rem;
  }
  .loading {
    margin: auto;
    font-size: 1.2rem;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: 0.8rem;
    padding: 0.6rem 1rem;
    border-bottom: 1px solid var(--line);
  }
  .banner span {
    flex: 1;
  }
  .banner.warn {
    background: #3a2c10;
  }
  .banner.bad {
    background: #3d1517;
  }
  .toast {
    position: fixed;
    bottom: 1.2rem;
    left: 50%;
    transform: translateX(-50%);
    background: #3d1517;
    border: 1px solid var(--danger);
    padding: 0.7rem 1.1rem;
    border-radius: 10px;
    z-index: 50;
    box-shadow: 0 10px 30px #0008;
  }
  @media (max-width: 900px) {
    main {
      grid-template-columns: 1fr;
    }
  }
</style>
