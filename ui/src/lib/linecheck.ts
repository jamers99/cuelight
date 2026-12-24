// What to say about a light that didn't come on in the preshow check. The
// check goes by DMX address, usually the order the cable reaches the lights.
import type { Light, State } from './types';

/** Where to look for check.lights[i], which the person said didn't come on. */
export function hintText(i: number, check: NonNullable<State['check']>, lights: Light[]): string {
  const find = (n: number) => lights.find((l) => l.id === check.lights[n]);
  const name = (n: number) => `“${find(n)?.name ?? check.lights[n]}”`;
  const lastOn = check.answers.lastIndexOf(true);
  if (i < lastOn) {
    const l = find(i);
    return `A light further along came on, so the signal gets past this one. Check its own address (${l?.address}), mode (${l?.fixture.mode}) and power.`;
  }
  const first = check.answers.indexOf(false, lastOn + 1);
  if (i > first) return `It's further along than ${name(first)}, which didn't come on either. Sort that one out first.`;
  const from = i === 0 ? 'the ENTTEC box' : `${name(i - 1)}, the light before it`;
  return `Check the cable going into it, both its plugs, and the output of ${from}.`;
}
