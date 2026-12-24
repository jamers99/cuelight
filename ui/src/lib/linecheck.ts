// The line check: lights come up one at a time in cable order while someone
// watches. Starting it, and what to say about a light that didn't come on.
import { conn } from './connection.svelte';
import { dialogs } from './dialogs.svelte';
import type { DarkLight, Frame, Light, LineCheckState, State } from './types';

/** Something on stage would go dark for the check: a live cue, or any light up. */
export function stageInUse(st: State, frame: Frame | null): boolean {
  return st.current !== null || st.live.length > 0 || (frame?.lights.some((l) => l.intensity > 0) ?? false);
}

export async function startLineCheck() {
  const st = conn.state;
  if (!st) return;
  if (stageInUse(st, conn.frame)) {
    const ok = await dialogs.confirm('Start a line check?', {
      body: 'The stage goes dark, then each light comes up on its own at full. When it ends, the stage goes back to how it is now.',
      ok: 'Start',
    });
    if (!ok) return;
  }
  conn.send({ type: 'start_line_check' });
}

/** Where to look for a light the person marked. `lights` finds the names. */
export function hintText(d: DarkLight, lights: Light[]): string {
  const find = (id: string) => lights.find((l) => l.id === id);
  const name = (id: string) => `“${find(id)?.name ?? id}”`;
  switch (d.look_at) {
    case 'cable':
      return d.before === null
        ? "It's first on the cable. Check the cable going into it, both of that cable's plugs, and the output of the ENTTEC box."
        : `Check the cable going into it, both of that cable's plugs, and the output of ${name(d.before)}, the light before it.`;
    case 'light': {
      const l = find(d.light);
      const own = l ? `address (${l.address}), mode (${l.fixture.mode})` : 'address, mode';
      return `You didn't mark a light further along, so the signal seems to get past this one. Check the light's own ${own} and power.`;
    }
    case 'after':
      return `It's further along the cable than ${name(d.first)}, which you marked too. Sort that one out first.`;
  }
}

export function endedTitle(ended: NonNullable<LineCheckState['ended']>): string {
  return {
    finished: 'Line check done',
    stopped: 'Line check stopped',
    timed_out: 'Line check stopped after 10 minutes on hold',
  }[ended];
}
