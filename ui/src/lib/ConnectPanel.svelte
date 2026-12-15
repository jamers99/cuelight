<script lang="ts">
  // Laptop only: let phones and tablets join, and let agents on this laptop
  // connect over MCP to set up shows.
  import { conn } from './connection.svelte';
  import { dialogs } from './dialogs.svelte';
  import Icon from './Icon.svelte';
  import Toggle from './Toggle.svelte';
  import { FIREWALL_HINT_AFTER_MS, firewallSteps, portOf } from './firewall';

  let { onclose }: { onclose: () => void } = $props();

  const remote = $derived(conn.meta?.remote);
  const agents = $derived(conn.meta?.agents);
  let copied = $state(false);
  let firewallCopied = $state(false);

  // Nothing from the network a while after turning the remote on: the laptop
  // can't see its own firewall, so suggest it.
  let waited = $state(false);
  const waiting = $derived(!!remote?.on && !remote.reached && !remote.devices);
  $effect(() => {
    if (!waiting) {
      waited = false;
      return;
    }
    const t = setTimeout(() => (waited = true), FIREWALL_HINT_AFTER_MS);
    return () => clearTimeout(t);
  });
  const firewall = $derived(remote?.firewall ? firewallSteps(remote.firewall, portOf(remote.urls[0])) : null);

  async function copy(text: string, done: (v: boolean) => void) {
    try {
      await navigator.clipboard.writeText(text);
      done(true);
      setTimeout(() => done(false), 1500);
    } catch {
      conn.showError("Couldn't copy. Select the command and copy it yourself.");
    }
  }

  async function newToken() {
    const yes = await dialogs.confirm('Make a new agent token?', {
      body: 'Agents set up with the old one will stop working until you connect them again.',
      ok: 'New token',
    });
    if (yes) conn.send({ type: 'new_agent_token' });
  }

  async function forget() {
    const yes = await dialogs.confirm('Forget joined phones and tablets?', {
      body: 'They will need the code again.',
      ok: 'Forget them',
    });
    if (yes) conn.send({ type: 'forget_devices' });
  }

  function time(ms: number) {
    return new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  }

  function plural(n: number, one: string, many: string) {
    return `${n} ${n === 1 ? one : many}`;
  }
</script>

<div class="backdrop" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onclose()}>
  <aside class="drawer panel" aria-label="Connect">
    <header>
      <h3>Connect</h3>
      <button class="quiet icon" onclick={onclose} aria-label="Close"><Icon name="x" /></button>
    </header>

    {#if remote}
      <section>
        <div class="switch-row">
          <div>
            <div class="title">Phones and tablets</div>
            <div class="muted small">Run the show from a phone or tablet on the same Wi-Fi.</div>
          </div>
          <Toggle on={remote.on} label="Phones and tablets" onchange={(on) => conn.send({ type: 'set_remote', on })} />
        </div>

        {#if remote.on}
          {#if remote.problem}
            <p class="note warn">{remote.problem}</p>
          {/if}
          {#if remote.urls.length && remote.join_code}
            <div class="join">
              <img class="qr" src="/api/remote/qr.svg?c={remote.join_code}" alt="QR code to join" width="148" height="148" />
              <div class="how">
                <p>Scan with the phone's camera, or open</p>
                <p class="mono url">{remote.urls[0]}</p>
                <p>and type the code</p>
                <p class="code mono" data-testid="join-code">{remote.join_code}</p>
              </div>
            </div>
          {/if}
          {#if remote.locked_out}
            <p class="note warn">Too many wrong codes. Turn this off and on again for a new code.</p>
          {/if}
          <div class="devices">
            <span class="muted">{remote.devices ? plural(remote.devices, 'device has joined', 'devices have joined') : 'No devices yet'}</span>
            {#if remote.devices}
              <button class="quiet" onclick={forget}>Forget them</button>
            {/if}
          </div>
          {#if waited && firewall}
            <div class="note warn firewall" data-testid="firewall-hint">
              <p><strong>Phone page staying blank?</strong> This computer's firewall is probably blocking it.</p>
              <details>
                <summary>How to fix</summary>
                <ul>
                  {#each firewall.steps as step}
                    <li>{step}</li>
                  {/each}
                </ul>
                {#if firewall.command}
                  <p>{firewall.command.label}</p>
                  <div class="command">
                    <code>{firewall.command.text}</code>
                    <button
                      class="quiet icon"
                      onclick={() => copy(firewall.command!.text, (v) => (firewallCopied = v))}
                      aria-label="Copy"
                      title="Copy"
                    >
                      {#if firewallCopied}<span class="small">Copied</span>{:else}<Icon name="copy" />{/if}
                    </button>
                  </div>
                {/if}
                <p>{firewall.also}</p>
              </details>
            </div>
          {/if}
        {/if}
      </section>
    {/if}

    {#if agents}
      <section>
        <div class="switch-row">
          <div>
            <div class="title">AI agents</div>
            <div class="muted small">Let Claude Code on this laptop set up fixtures, scenes and cues.</div>
          </div>
          <Toggle on={agents.on} label="AI agents" onchange={(on) => conn.send({ type: 'set_agents', on })} />
        </div>

        {#if agents.on && agents.connect_command}
          <p class="small">Run this once in a terminal on this laptop:</p>
          <div class="command">
            <code>{agents.connect_command}</code>
            <button class="quiet icon" onclick={() => copy(agents.connect_command!, (v) => (copied = v))} aria-label="Copy" title="Copy">
              {#if copied}<span class="small">Copied</span>{:else}<Icon name="copy" />{/if}
            </button>
          </div>
          <p class="muted small">
            Then ask it something like “set up a Christmas show for our four lights”. Agents can only look while
            show mode is on.
          </p>
          <div class="row">
            <button class="quiet" onclick={newToken}>New token</button>
          </div>
        {/if}

        {#if agents.activity.length}
          <h2>Recent agent changes</h2>
          <ul class="activity">
            {#each agents.activity.slice(0, 12) as a}
              <li><span class="muted num">{time(a.at)}</span> {a.text}</li>
            {/each}
          </ul>
        {/if}
      </section>
    {/if}

    {#if conn.meta}
      <section class="controller">
        <div class="title">Controller</div>
        {#if conn.meta.controller}
          <p class="small"><span class="dot"></span>{conn.meta.controller} connected</p>
        {:else}
          <p class="muted small">
            Plug in {conn.meta.controllers.length === 1 ? `an ${conn.meta.controllers[0]}` : 'a controller'} to run the
            show from its pads and faders.
          </p>
        {/if}
        {#if conn.meta.controller_help.length}
          <details>
            <summary class="small">What the pads and faders do</summary>
            <ul class="small">
              {#each conn.meta.controller_help as h}
                <li><strong>{h.label}:</strong> {h.text}</li>
              {/each}
            </ul>
            <p class="muted small">
              A fader only takes over once it reaches the level it controls, so touching one never makes a light jump.
            </p>
          </details>
        {/if}
        {#if conn.meta.controllers.length > 1}
          <p class="muted small">Known controllers: {conn.meta.controllers.join(', ')}.</p>
        {/if}
        {#each conn.meta.controller_problems as problem}
          <p class="warn small">Controller profile left out: {problem}</p>
        {/each}
      </section>
    {/if}
  </aside>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: #0007;
    z-index: 60;
    display: flex;
    justify-content: flex-end;
  }
  .drawer {
    width: min(27rem, 100%);
    height: 100%;
    border-radius: 0;
    border-width: 0 0 0 1px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 16px;
    border-bottom: 1px solid var(--line);
  }
  section {
    padding: 18px 16px;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .switch-row {
    display: flex;
    align-items: center;
    gap: 16px;
    justify-content: space-between;
  }
  .title {
    font-weight: 600;
  }
  .small {
    font-size: var(--fs-sm);
  }
  p {
    margin: 0;
  }
  .note {
    font-size: var(--fs-sm);
    padding: 8px 10px;
    border-radius: var(--radius-sm);
  }
  .firewall p {
    margin: 0 0 6px;
  }
  .firewall summary {
    cursor: pointer;
  }
  .firewall ul {
    margin: 6px 0 8px;
    padding-left: 18px;
  }
  .firewall li + li {
    margin-top: 4px;
  }
  .firewall .command {
    margin-bottom: 8px;
  }
  .warn {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .join {
    display: flex;
    gap: 16px;
    align-items: center;
  }
  .qr {
    background: white;
    border-radius: 8px;
    padding: 6px;
    flex: none;
  }
  .how {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .url {
    color: var(--text);
  }
  .code {
    font-size: var(--fs-2xl);
    letter-spacing: 0.12em;
    color: var(--text);
    margin-top: 2px;
  }
  .devices {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: var(--fs-sm);
  }
  .command {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 8px 8px 8px 10px;
  }
  .command code {
    flex: 1;
    word-break: break-all;
    font-size: var(--fs-xs);
    color: var(--text-2);
    user-select: all;
  }
  .icon {
    padding: 0 8px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  h2 {
    margin: 4px 0 0;
  }
  .controller ul {
    margin: 0.5rem 0;
    padding-left: 1.1rem;
  }
  .controller li + li {
    margin-top: 0.3rem;
  }
  .controller summary {
    cursor: pointer;
  }
  .dot {
    display: inline-block;
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    background: var(--go);
    margin-right: 0.45rem;
    vertical-align: middle;
  }
  .activity {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--fs-sm);
  }
  .activity span {
    margin-right: 6px;
  }
</style>
