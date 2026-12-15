import { describe, expect, it } from 'vitest';
import { beamSpot, channelRange, ownerOf, quickPicks } from './lights';
import type { Light, LightInfo } from './types';

const fx = { manufacturer: 'm', model: 'x', mode: 'y' };
const lights: Light[] = [
  {
    id: 'a',
    name: 'A',
    fixture: fx,
    address: 1,
    x: 0.2,
    y: 0.5,
    group: 'Left',
  },
  {
    id: 'b',
    name: 'B',
    fixture: fx,
    address: 10,
    x: 0.4,
    y: 0.5,
    group: 'Left',
  },
  {
    id: 'c',
    name: 'C',
    fixture: fx,
    address: 20,
    x: 0.8,
    y: 0.5,
    group: 'Right',
  },
];
const info: Record<string, LightInfo> = {
  a: { channels: 9, has_dimmer: true, has_color: true, known: true },
  b: { channels: 9, has_dimmer: true, has_color: true, known: true },
  c: { channels: 1, has_dimmer: true, has_color: false, known: true },
};

describe('lights', () => {
  it('shows channel ranges', () => {
    expect(channelRange(lights[0], info)).toBe('1-9');
    expect(channelRange(lights[2], info)).toBe('20');
  });
  it('finds which light owns a channel', () => {
    expect(ownerOf(9, lights, info)?.id).toBe('a');
    expect(ownerOf(19, lights, info)).toBeUndefined();
  });
  it('offers groups, then color and white lights', () => {
    expect(quickPicks(lights, info).map((p) => p.name)).toEqual([
      'All',
      'Left',
      'Right',
      'Color lights',
      'White lights',
    ]);
  });
  it('leaves out color picks when every light is the same', () => {
    const allColor = { ...info, c: { ...info.c, has_color: true } };
    expect(quickPicks(lights, allColor).map((p) => p.name)).toEqual(['All', 'Left', 'Right']);
  });

  it('aims the beam a little upstage unless it has a spot', () => {
    const a = lights[0];
    const d = beamSpot(a);
    expect(d.x).toBeCloseTo(0.236);
    expect(d.y).toBeCloseTo(0.297);
    expect(beamSpot({ ...a, y: 0.9 }).y).toBeCloseTo(0.522);
    expect(beamSpot({ ...a, beam: { x: 0.8, y: 0.1 } })).toEqual({ x: 0.8, y: 0.1 });
  });
});
