<script lang="ts">
  // Shown over the stage while the show has no lights, like on a first run.
  // Without onsetup (the phone layout) it only says where to set them up.
  import { conn } from './connection.svelte';

  let { onsetup, onagents }: { onsetup?: () => void; onagents?: () => void } = $props();
</script>

<div class="empty-stage" data-testid="empty-stage">
  <p class="title">No lights yet</p>
  {#if onsetup}
    <p class="muted">Add the lights on your stage, then make scenes and cues with them.</p>
    <div class="actions">
      <button class="primary" onclick={onsetup}>Set up lights</button>
      {#if onagents}
        <button class="quiet" onclick={onagents}>Let an agent do it</button>
      {/if}
    </div>
  {:else}
    <p class="muted">
      {conn.remote ? 'Set up the lights on the laptop.' : 'Make the window wider to set up the lights.'}
    </p>
  {/if}
</div>

<style>
  .empty-stage {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 16px;
    text-align: center;
  }
  p {
    margin: 0;
  }
  .title {
    font-size: var(--fs-lg);
    font-weight: 600;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    margin-top: 8px;
  }
</style>
