<script lang="ts">
  // Fixture setup: find lights in the library, add them, give them a start
  // channel, a name and a group, and drag them to where they hang.
  import { conn } from './connection.svelte';
  import { dialogs } from './dialogs.svelte';
  import { selection } from './selection.svelte';
  import { channelRange, groupNames } from './lights';
  import { pad } from './format';
  import { findFixture, modeLabel, searchFixtures } from './fixtures';
  import Icon from './Icon.svelte';
  import Stage from './Stage.svelte';
  import type { FixtureSummary } from './types';

  const lights = $derived(conn.state?.show.lights ?? []);
  const info = $derived(conn.state?.info ?? {});
  const problems = $derived(conn.state?.patch_problems ?? []);
  const groups = $derived(groupNames(lights));
  const cable = $derived(
    (conn.state?.cable_order ?? []).flatMap((id) => lights.find((l) => l.id === id) ?? []),
  );
  const ownOrder = $derived(!!conn.state?.show.cable_order?.length);
  const editing = $derived(selection.ids.length === 1 ? lights.find((l) => l.id === selection.ids[0]) : undefined);

  // Library search
  let query = $state('');
  let results = $state<FixtureSummary[]>([]);
  let searching = $state(false);
  let searchError = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    const q = query;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      searching = true;
      try {
        results = await searchFixtures(q.trim());
        searchError = null;
      } catch (e) {
        searchError = (e as Error).message;
      } finally {
        searching = false;
      }
    }, 180);
    return () => clearTimeout(timer);
  });

  // The add form
  let chosen = $state<FixtureSummary | null>(null);
  let mode = $state('');
  let count = $state(1);
  let name = $state('');
  let group = $state('');
  let address = $state<number | null>(null);

  function choose(f: FixtureSummary) {
    chosen = f;
    mode = f.modes[0]?.name ?? '';
    count = 1;
    name = '';
    address = null;
  }

  const chosenMode = $derived(chosen?.modes.find((m) => m.name === mode));

  function add() {
    if (!chosen || !mode) return;
    const n = Math.max(1, Math.min(64, Math.round(count) || 1));
    conn.send({
      type: 'add_light',
      manufacturer: chosen.manufacturer,
      model: chosen.model,
      mode,
      count: n,
      name: name.trim() || undefined,
      group: group.trim() || undefined,
      address: address && address > 0 ? address : undefined,
    });
    chosen = null;
  }

  // Editing a light
  let editModes = $state<FixtureSummary | undefined>(undefined);
  $effect(() => {
    const l = editing;
    editModes = undefined;
    if (!l) return;
    let live = true;
    findFixture(l.fixture.manufacturer, l.fixture.model).then((f) => live && (editModes = f));
    return () => {
      live = false;
    };
  });

  function update(fields: { name?: string; address?: number; mode?: string; group?: string; reset_beam?: boolean }) {
    if (editing) conn.send({ type: 'update_light', id: editing.id, ...fields });
  }

  // If the engine refuses a change (like an overlap), put the box back to
  // what the light really has.
  function settle(el: HTMLInputElement | HTMLSelectElement, current: () => string | undefined) {
    setTimeout(() => {
      const v = current();
      if (v !== undefined && document.activeElement !== el) el.value = v;
    }, 700);
  }

  function moveOnCable(from: number, to: number) {
    const order = cable.map((l) => l.id);
    order.splice(to, 0, ...order.splice(from, 1));
    conn.send({ type: 'set_cable_order', lights: order });
  }

  async function remove() {
    const l = editing;
    if (!l) return;
    const yes = await dialogs.confirm(`Remove ${l.name}?`, {
      body: 'It comes out of every cue too. Undo brings it back.',
      ok: 'Remove',
      danger: true,
    });
    if (yes) {
      conn.send({ type: 'remove_light', id: l.id });
      selection.clear();
    }
  }
</script>

<div class="patch">
  <div class="main">
    <section class="panel stage-wrap" aria-label="Stage">
      <h2>Stage</h2>
      <Stage mode="place" />
      <p class="hint muted">Drag lights to where they hang, and drag the + to aim each beam. Click a light to edit it.</p>
    </section>

    <section class="panel list">
      <h2>Lights ({lights.length})</h2>
      {#if problems.length}
        <ul class="problems">
          {#each problems as p}<li>{p}</li>{/each}
        </ul>
      {/if}
      {#if lights.length === 0}
        <p class="muted">No lights yet. Find yours in the library on the right and add them.</p>
      {:else}
        <table>
          <thead>
            <tr class="label"><th>Name</th><th>Fixture</th><th>Channels</th><th>Group</th></tr>
          </thead>
          <tbody>
            {#each [...lights].sort((a, b) => a.address - b.address) as l (l.id)}
              <tr class={{ sel: editing?.id === l.id }} onclick={() => selection.set([l.id])} data-patch={l.id}>
                <td>{l.name}</td>
                <td class="fixture">
                  {l.fixture.model}
                  <span class="muted">{l.fixture.mode}</span>
                  {#if info[l.id] && !info[l.id].known}<span class="bad">not in library</span>{/if}
                </td>
                <td class="num">{channelRange(l, info)}</td>
                <td class="muted">{l.group ?? ''}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>

    {#if lights.length > 1}
      <section class="panel list" aria-label="Cable order">
        <div class="cable-head">
          <h2>Cable order</h2>
          {#if ownOrder}
            <button class="quiet small-btn" onclick={() => conn.send({ type: 'set_cable_order', lights: [] })}>Go by address</button>
          {/if}
        </div>
        <p class="muted small">
          The order the DMX cable reaches the lights, starting at the ENTTEC box. The preshow check follows it.
          {#if !ownOrder}It goes by address until you change it.{/if}
        </p>
        <ol class="lcd cable">
          {#each cable as l, i (l.id)}
            <li data-cable={l.id}>
              <span class="n">{pad(i + 1)}</span>
              <span class="cable-name">{l.name}</span>
              <span class="ch">ch {l.address}</span>
              <button class="icon" onclick={() => moveOnCable(i, i - 1)} disabled={i === 0} title="Move up" aria-label="Move {l.name} up" tabindex="-1"><Icon name="up" size={14} /></button>
              <button class="icon" onclick={() => moveOnCable(i, i + 1)} disabled={i === cable.length - 1} title="Move down" aria-label="Move {l.name} down" tabindex="-1"><Icon name="down" size={14} /></button>
            </li>
          {/each}
        </ol>
      </section>
    {/if}
  </div>

  <div class="side">
    {#if editing}
      {const l = $derived(editing)}
      <section class="panel form" aria-label="Edit light">
        <div class="form-head">
          <h3>{l.name}</h3>
          <button class="quiet icon" onclick={() => selection.clear()} aria-label="Done"><Icon name="x" /></button>
        </div>
        <p class="muted small">{l.fixture.manufacturer} {l.fixture.model}</p>
        {#key l.id}
          <label>
            Name
            <input
              value={l.name}
              onchange={(e) => {
                const el = e.currentTarget;
                if (el.value.trim()) update({ name: el.value.trim() });
                settle(el, () => editing?.name);
              }}
            />
          </label>
          <div class="pair">
            <label>
              Start channel
              <input
                type="number"
                min="1"
                max="512"
                value={l.address}
                onchange={(e) => {
                  const el = e.currentTarget;
                  const v = Number(el.value);
                  if (v >= 1 && v <= 512) update({ address: v });
                  settle(el, () => (editing ? String(editing.address) : undefined));
                }}
              />
            </label>
            <label>
              Group
              <input
                list="patch-groups"
                value={l.group ?? ''}
                placeholder="None"
                onchange={(e) => update({ group: e.currentTarget.value.trim() })}
              />
            </label>
          </div>
          <label>
            Mode
            <select
              value={l.fixture.mode}
              onchange={(e) => {
                const el = e.currentTarget;
                update({ mode: el.value });
                settle(el, () => editing?.fixture.mode);
              }}
              disabled={!editModes}
            >
              {#if editModes}
                {#each editModes.modes as m}<option value={m.name}>{modeLabel(m)}</option>{/each}
              {:else}
                <option value={l.fixture.mode}>{l.fixture.mode}</option>
              {/if}
            </select>
          </label>
          <p class="muted small">Uses channels {channelRange(l, info)}. Set the light's own address to {l.address}.</p>
          {#if l.beam}
            <p class="muted small beam-row">
              The beam is aimed by hand.
              <button class="quiet small-btn" onclick={() => update({ reset_beam: true })}>Put it back</button>
            </p>
          {/if}
        {/key}
        <div class="row">
          <button class="danger" onclick={remove}><Icon name="trash" size={14} />Remove</button>
        </div>
      </section>
    {/if}

    <section class="panel form add" aria-label="Add lights">
      {#if chosen}
        <div class="form-head">
          <h3>Add {chosen.model}</h3>
          <button class="quiet icon" onclick={() => (chosen = null)} aria-label="Back to search"><Icon name="x" /></button>
        </div>
        <p class="muted small">{chosen.manufacturer} · {chosen.kind}</p>
        <label>
          Mode
          <select bind:value={mode}>
            {#each chosen.modes as m}<option value={m.name}>{modeLabel(m)}</option>{/each}
          </select>
        </label>
        {#if chosenMode && !chosenMode.has_color && !chosenMode.has_dimmer}
          <p class="note small">This mode has no brightness or color channels, so the simple controls won't move it.</p>
        {/if}
        <div class="pair">
          <label>
            How many
            <input type="number" min="1" max="64" bind:value={count} />
          </label>
          <label>
            Start channel
            <input type="number" min="1" max="512" bind:value={address} placeholder="Next free" />
          </label>
        </div>
        <label>
          Name
          <input bind:value={name} placeholder={chosen.model} />
        </label>
        <label>
          Group
          <input list="patch-groups" bind:value={group} placeholder="None, or like Front truss" />
        </label>
        <button class="primary" onclick={add}>
          Add {count > 1 ? `${count} lights` : 'light'}
        </button>
      {:else}
        <h2>Add lights</h2>
        <div class="lcd search">
          <Icon name="search" size={15} />
          <input bind:value={query} placeholder="Search by maker or model, like chauvet slimpar" aria-label="Search fixtures" />
        </div>
        {#if searchError}
          <p class="bad small">{searchError}</p>
        {/if}
        <ul class={['results', { dim: searching }]}>
          {#each results as f (f.manufacturer + '/' + f.model)}
            <li>
              <button class="quiet result" onclick={() => choose(f)}>
                <span class="model">{f.model}</span>
                <span class="muted small">{f.manufacturer} · {f.kind}{f.built_in ? ' · checked' : ''}</span>
              </button>
            </li>
          {:else}
            {#if !searching}<li class="muted small none">Nothing matches. Try fewer words.</li>{/if}
          {/each}
        </ul>
        <p class="muted small">From the QLC+ fixture library. Missing yours? Use a similar one with the same channels.</p>
      {/if}
    </section>
  </div>

  <datalist id="patch-groups">
    {#each groups as g}<option value={g}></option>{/each}
  </datalist>
</div>

<style>
  .patch {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1.6fr) minmax(20rem, 1fr);
    gap: var(--gap);
    padding: var(--gap);
  }
  .main,
  .side {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    min-height: 0;
    overflow-y: auto;
  }
  .stage-wrap {
    padding: 12px 14px 10px;
  }
  .hint {
    margin: 10px 2px 0;
    font-size: var(--fs-sm);
  }
  .list {
    padding: 12px 14px 14px;
  }
  .problems {
    margin: 0 0 12px;
    padding: 8px 10px 8px 28px;
    background: var(--warn-soft);
    color: var(--warn);
    border-radius: var(--radius-sm);
    font-size: var(--fs-sm);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  /* The header row is a .label; th only needs its weight back. */
  th {
    text-align: left;
    font-weight: inherit;
    padding: 0 8px 6px;
  }
  td {
    padding: 7px 8px;
    border-top: 1px solid var(--line);
    box-shadow: inset 0 1px 0 #26272a;
  }
  td.num {
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
  }
  tbody tr {
    cursor: pointer;
  }
  tbody tr:hover {
    background: var(--surface-2);
  }
  tr.sel {
    background: var(--accent-soft);
  }
  .fixture .muted {
    margin-left: 6px;
    font-size: var(--fs-sm);
  }
  .bad {
    color: var(--danger);
    font-size: var(--fs-sm);
    margin-left: 6px;
  }
  .cable-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }
  .cable {
    list-style: none;
    margin: 10px 0 0;
    padding: 6px;
    font-family: var(--font-mono);
    font-size: var(--fs-sm);
  }
  .cable li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 32px;
    padding: 0 6px;
  }
  .cable .n,
  .cable .ch {
    color: var(--lcd-dim);
  }
  .cable-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cable button {
    min-height: 24px;
    color: var(--text);
  }
  .form {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .form-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .form-head + .small {
    margin-top: -8px;
  }
  .form label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--fs-sm);
    min-width: 0;
  }
  .form label input,
  .form label select {
    color: var(--text);
    width: 100%;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .beam-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .small-btn {
    padding: 4px 10px;
    font-size: var(--fs-xs);
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .icon {
    padding: 0 8px;
  }
  p {
    margin: 0;
  }
  .small {
    font-size: var(--fs-sm);
  }
  .note {
    color: var(--warn);
  }
  /* One display with the icon inside it, like the other inputs. */
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-left: 10px;
    color: var(--lcd-dim);
  }
  .search:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .search input {
    flex: 1;
    min-width: 0;
    background: none;
    box-shadow: none;
    padding-left: 0;
  }
  .search input:focus-visible {
    outline: none;
  }
  .results {
    list-style: none;
    margin: 0 -8px;
    padding: 0;
    max-height: 26rem;
    overflow-y: auto;
  }
  .results.dim {
    opacity: 0.6;
  }
  .result {
    width: 100%;
    flex-direction: column;
    align-items: flex-start;
    gap: 0;
    padding: 6px 8px;
    min-height: 0;
    text-align: left;
    white-space: normal;
  }
  .model {
    font-weight: 500;
  }
  .none {
    padding: 6px 8px;
  }
  @media (max-width: 1000px) {
    .patch {
      grid-template-columns: 1fr;
      overflow-y: auto;
    }
    .main,
    .side {
      overflow: visible;
    }
  }
</style>
