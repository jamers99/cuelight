// What to say about a light that didn't come on in the preshow check, which
// goes in cable order.
import type { Light, State } from './types';

/** Where to look for check.lights[i], which the person said didn't come on.
 *  `cable` is every light's id in cable order. */
export function hintText(i: number, check: NonNullable<State['check']>, lights: Light[], cable: string[]): string {
  const find = (id: string) => lights.find((l) => l.id === id);
  const name = (id: string) => `“${find(id)?.name ?? id}”`;
  const l = find(check.lights[i]);
  const lastOn = check.answers.lastIndexOf(true);
  if (i < lastOn) {
    return `A light further along came on, so the signal gets past this one. Check its own address (${l?.address}), mode (${l?.fixture.mode}) and power.`;
  }
  const first = check.answers.indexOf(false, lastOn + 1);
  if (i > first) return `It's further along than ${name(check.lights[first])}, which didn't come on either. Sort that one out first.`;
  // From the whole cable, as a light the check left out is still on it.
  const before = cable[cable.indexOf(check.lights[i]) - 1];
  const from = before ? `${name(before)}, the light before it` : 'the ENTTEC box';
  return `Check the cable going into it, both its plugs, and the output of ${from}.`;
}
