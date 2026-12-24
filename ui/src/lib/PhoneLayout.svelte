<script lang="ts">
  // Narrow screens (phones): GO and the cues first, the stage on its own tab.
  import { conn } from './connection.svelte';
  import Icon from './Icon.svelte';
  import Playback from './Playback.svelte';
  import LivePanel from './LivePanel.svelte';
  import Stage from './Stage.svelte';
  import Programmer from './Programmer.svelte';
  import CueList from './CueList.svelte';
  import EmptyStage from './EmptyStage.svelte';
  import LineCheck from './LineCheck.svelte';
  import ModeSwitch from './ModeSwitch.svelte';
  import { startLineCheck } from './linecheck';

  const showMode = $derived(conn.meta?.show_mode ?? false);
  const check = $derived(conn.state?.line_check ?? null);
  let tab = $state<'run' | 'stage'>('run');
</script>

<div class="phone">
  <header>
    <span class="name">{conn.state?.show.name ?? 'Cuelight'}</span>
    {#if !conn.connected}
      <span class="warn"><Icon name="dot" size={10} /> Reconnecting…</span>
    {/if}
    <ModeSwitch />
  </header>

  <div class="body">
    {#if check}<LineCheck compact />{/if}
    {#if check && check.ended === null}
      <!-- Just the check while it runs: a stray tap on GO would end it. -->
    {:else if tab === 'run'}
      <section class="panel run" aria-label="Playback">
        <Playback compact />
        <LivePanel />
      </section>
      <CueList editable={false} />
    {:else}
      <section class="panel stage" aria-label="Stage">
        <Stage mode={showMode ? 'view' : 'pick'} />
        {#if conn.state?.show.lights.length === 0 && !showMode}<EmptyStage />{/if}
      </section>
      {#if !showMode}
        <button
          class="led check"
          onclick={startLineCheck}
          disabled={!conn.state?.show.lights.length}>Line check</button
        >
        <Programmer />
      {/if}
    {/if}
  </div>

  <nav aria-label="Phone screens">
    <button class={{ sel: tab === 'run' }} onclick={() => (tab = 'run')}>Run</button>
    <button class={{ sel: tab === 'stage' }} onclick={() => (tab = 'stage')}>Stage</button>
  </nav>
</div>

<style>
  .phone {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
  }
  .name {
    flex: 1;
    min-width: 0;
    font-weight: 600;
    font-size: var(--fs-lg);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .warn {
    color: var(--warn);
    font-size: var(--fs-sm);
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .run {
    padding: 10px;
    display: grid;
    gap: 10px;
    flex: none;
  }
  .stage {
    position: relative;
    padding: 10px;
  }
  .check {
    flex: none;
    min-height: 44px;
  }
  /* The cue list fills what's left and scrolls on its own. */
  .body > :global(.cues) {
    min-height: 12rem;
  }
  nav {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    border-top: 1px solid var(--line);
    background: var(--surface);
    padding-bottom: env(safe-area-inset-bottom);
  }
  nav button {
    background: none;
    border-radius: 0;
    min-height: 52px;
    color: var(--muted);
  }
  nav button.sel {
    color: var(--text);
    box-shadow: inset 0 2px 0 var(--accent);
  }
</style>
