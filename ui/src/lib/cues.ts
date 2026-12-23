// Cue edits that ask first: replacing a cue's look and deleting a cue. Used
// by the cue list and by the light controls, on the laptop and on phones.
import { conn } from './connection.svelte';
import { dialogs } from './dialogs.svelte';
import type { Cue } from './types';

/** What Update asks before it replaces cue `index` with what's on stage. */
export function updateQuestion(cues: Cue[], index: number, current: number | null) {
  const name = cues[index]?.name.trim();
  const title = `Replace cue ${index + 1}${name ? `, ${name},` : ''} with what's on stage?`;
  const body =
    current === null ? 'No cue is live now.' : current !== index ? `Cue ${current + 1} is live now.` : undefined;
  return { title, body };
}

/** Where a cue is now: the list can change while a question is up. */
function indexOf(id: number) {
  const i = conn.state?.show.cues.findIndex((c) => c.id === id) ?? -1;
  return i >= 0 ? i : null;
}

export async function updateCue(index: number) {
  const st = conn.state;
  const cue = st?.show.cues[index];
  if (!st || !cue) return;
  const { title, body } = updateQuestion(st.show.cues, index, st.current);
  if (!(await dialogs.confirm(title, { body, ok: 'Replace' }))) return;
  const i = indexOf(cue.id);
  if (i !== null) conn.send({ type: 'update_cue', index: i });
}

export async function deleteCue(index: number) {
  const cue = conn.state?.show.cues[index];
  if (!cue) return;
  if (!(await dialogs.confirm(`Delete cue ${index + 1}?`, { body: cue.name, ok: 'Delete', danger: true }))) return;
  const i = indexOf(cue.id);
  if (i !== null) conn.send({ type: 'delete_cue', index: i });
}
