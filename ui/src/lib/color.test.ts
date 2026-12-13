import { describe, expect, it } from 'vitest';
import { fromHex, toHex } from './color';

describe('color', () => {
  it('round trips hex', () => {
    expect(toHex({ r: 255, g: 8, b: 0 })).toBe('#ff0800');
    expect(fromHex('#ff0800')).toEqual({ r: 255, g: 8, b: 0 });
  });
  it('falls back to white on junk', () => {
    expect(fromHex('nope')).toEqual({ r: 255, g: 255, b: 255 });
  });
});
