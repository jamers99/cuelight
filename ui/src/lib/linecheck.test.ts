import { describe, expect, it } from 'vitest';
import { hintText } from './linecheck';
import type { Light } from './types';

const fixture = { manufacturer: 'm', model: 'x', mode: '9 Channel' };
const light = (id: string, address: number): Light => ({ id, name: id.toUpperCase(), fixture, address, x: 0, y: 0 });
const lights = [light('a', 1), light('b', 11), light('c', 21), light('d', 31)];
const cable = ['a', 'b', 'c', 'd'];
const hint = (i: number, answers: boolean[], order = cable) => hintText(i, { lights: order, answers }, lights, order);

describe('hintText', () => {
  it('points at the cable from the light before, or the ENTTEC box', () => {
    expect(hint(0, [false])).toContain('output of the ENTTEC box');
    expect(hint(2, [true, true, false])).toContain('output of “B”, the light before it');
    // A light the check left out is still on the cable.
    const check = { lights: ['a', 'c'], answers: [true, false] };
    expect(hintText(1, check, lights, cable)).toContain('output of “B”');
  });
  it('goes by the cable, not the addresses', () => {
    const reversed = [...cable].reverse();
    expect(hint(0, [false], reversed)).toContain('output of the ENTTEC box');
    expect(hint(2, [true, true, false, false], reversed)).toContain('output of “C”, the light before it');
    expect(hint(3, [true, true, false, false], reversed)).toContain('than “B”');
  });
  it("points at the light's own settings when one further along came on", () => {
    expect(hint(1, [true, false, true])).toContain('address (11), mode (9 Channel) and power');
  });
  it('sends you to the first light past the last one on', () => {
    expect(hint(3, [true, true, false, false])).toContain('than “C”');
    expect(hint(3, [true, false, true, false])).toContain('output of “C”');
  });
});
