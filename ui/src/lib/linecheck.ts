// What to say about a light that didn't come on in the preshow check. The
// check goes by DMX address, usually the order the cable reaches the lights.
import type { Light, State } from './types';

/** Where to look for check.lights[i], which the person said didn't come on. */
export function hintText(i: number, check: NonNullable<State['check']>, lights: Light[]): string {
  const find = (n: number) => lights.find((l) => l.id === check.lights[n]);
  const name = (n: number) => `“${find(n)?.name ?? check.lights[n]}”`;
  const l = find(i);
  const lastOn = check.answers.lastIndexOf(true);
  if (i < lastOn) {
    return `A light further along came on, so the signal gets past this one. Check its own address (${l?.address}), mode (${l?.fixture.mode}) and power.`;
  }
  const first = check.answers.indexOf(false, lastOn + 1);
  if (i > first) return `It's further along than ${name(first)}, which didn't come on either. Sort that one out first.`;
  // By address among all the lights, as one the check left out is still on the cable.
  const before = lights.filter((o) => o.address < (l?.address ?? 0)).sort((a, b) => b.address - a.address)[0];
  const from = before ? `“${before.name}”, the light before it` : 'the ENTTEC box';
  return `Check the cable going into it, both its plugs, and the output of ${from}.`;
}
