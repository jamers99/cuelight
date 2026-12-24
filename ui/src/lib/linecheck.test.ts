import { describe, expect, it } from 'vitest';
import { hintText, stageInUse } from './linecheck';
import type { Frame, Light, State } from './types';

const fixture = { manufacturer: 'm', model: 'x', mode: '9 Channel' };
const light = (id: string, name: string, address: number): Light => ({ id, name, fixture, address, x: 0, y: 0 });
const lights = [light('a', 'Fresnel L', 1), light('b', 'Left stand, left', 11)];
const no = { light: 'b', works: false } as const;

describe('hintText', () => {
  it('names the light before it, or the ENTTEC box', () => {
    const second = hintText({ ...no, look_at: 'cable', before: 'a' }, lights);
    expect(second).toContain('the output of “Fresnel L”, the light before it');
    const first = hintText({ ...no, light: 'a', look_at: 'cable', before: null }, lights);
    expect(first).toContain('the output of the ENTTEC box');
  });
  it("points at the light's own settings when the signal gets past it", () => {
    const text = hintText({ ...no, look_at: 'light' }, lights);
    expect(text).toContain('A light further along came on');
    expect(text).toContain('address (11), mode (9 Channel) and power');
  });
  it('sends you to the first dark light', () => {
    expect(hintText({ ...no, look_at: 'after', first: 'a' }, lights)).toContain('than “Fresnel L”');
  });
});

describe('stageInUse', () => {
  const st = (current: number | null, live: string[] = []) => ({ current, live }) as unknown as State;
  const frame = (intensity: number) => ({ lights: [{ intensity }] }) as unknown as Frame;
  it('is false only when the stage is dark and no cue is live', () => {
    expect(stageInUse(st(null), null)).toBe(false);
    expect(stageInUse(st(null), frame(0))).toBe(false);
    expect(stageInUse(st(null), frame(0.2))).toBe(true);
    // Dark under a blackout or master, but there's a look to come back to.
    expect(stageInUse(st(0), frame(0))).toBe(true);
    expect(stageInUse(st(null, ['a']), frame(0))).toBe(true);
  });
});
