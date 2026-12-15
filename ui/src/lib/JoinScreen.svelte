<script lang="ts">
  // A phone or tablet's first visit: type the code shown on the laptop.
  import { codeFromHash, conn } from './connection.svelte';

  let code = $state('');
  const ready = $derived(code.replace(/\D/g, '').length === 6);

  // Scanning the QR code again while this page is open only changes the hash.
  function onHash() {
    const c = codeFromHash(location.hash);
    if (!c) return;
    history.replaceState(null, '', location.pathname);
    conn.join(c);
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (ready && !conn.joining) conn.join(code.replace(/\D/g, ''));
  }
</script>

<svelte:window onhashchange={onHash} />

<div class="wrap">
  <form class="card panel" onsubmit={submit}>
    <h3>Join the lights</h3>
    <p class="muted">
      {#if conn.session?.remote_on === false}
        The laptop has phone and tablet access turned off. Turn it on under Connect, then type the code shown there.
      {:else}
        Type the 6-digit code shown on the laptop under Connect.
      {/if}
    </p>
    <input
      class="code mono"
      bind:value={code}
      inputmode="numeric"
      autocomplete="one-time-code"
      maxlength="7"
      placeholder="000000"
      aria-label="Join code"
    />
    {#if conn.joinError}
      <p class="err">{conn.joinError}</p>
    {/if}
    <button class="primary" type="submit" disabled={!ready || conn.joining}>
      {conn.joining ? 'Joining…' : 'Join'}
    </button>
  </form>
</div>

<style>
  .wrap {
    min-height: 100%;
    display: grid;
    place-items: center;
    padding: 20px;
  }
  .card {
    width: min(22rem, 100%);
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  h3 {
    font-size: var(--fs-xl);
  }
  p {
    margin: 0;
  }
  .code {
    font-size: var(--fs-2xl);
    text-align: center;
    letter-spacing: 0.2em;
    min-height: 56px;
  }
  .err {
    color: var(--danger);
  }
  button {
    min-height: 44px;
  }
</style>
