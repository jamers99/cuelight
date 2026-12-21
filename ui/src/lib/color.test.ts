import { describe, expect, it } from 'vitest';
import { fromHex, fromHueStrength, fromKelvin, parseHex, toHex, toHueStrength, toKelvin } from './color';

describe('color', () => {
  it('round trips hex', () => {
    expect(toHex({ r: 255, g: 8, b: 0 })).toBe('#ff0800');
    expect(fromHex('#ff0800')).toEqual({ r: 255, g: 8, b: 0 });
  });
  it('falls back to white on junk', () => {
    expect(fromHex('nope')).toEqual({ r: 255, g: 255, b: 255 });
  });
  it('says when text is not a color', () => {
    expect(parseHex(' FF8000 ')).toEqual({ r: 255, g: 128, b: 0 });
    expect(parseHex('#ff80')).toBeNull();
  });
  it('mixes from hue and strength', () => {
    expect(fromHueStrength(0, 1)).toEqual({ r: 255, g: 0, b: 0 });
    expect(fromHueStrength(120, 1)).toEqual({ r: 0, g: 255, b: 0 });
    expect(fromHueStrength(240, 0.5)).toEqual({ r: 128, g: 128, b: 255 });
    expect(fromHueStrength(77, 0)).toEqual({ r: 255, g: 255, b: 255 });
  });
  it('reads hue and strength back', () => {
    const { hue, strength } = toHueStrength({ r: 255, g: 128, b: 0 });
    expect(hue).toBeCloseTo(30.1, 0);
    expect(strength).toBe(1);
    expect(toHueStrength({ r: 40, g: 40, b: 40 })).toEqual({ hue: 0, strength: 0 });
    const c = fromHueStrength(200, 0.7);
    const back = toHueStrength(c);
    expect(back.hue).toBeCloseTo(200, 0);
    expect(back.strength).toBeCloseTo(0.7, 1);
  });
  it('warms toward orange and cools toward blue', () => {
    const candle = fromKelvin(1800);
    const day = fromKelvin(6500);
    expect(candle.r).toBe(255);
    expect(candle.b).toBeLessThan(80);
    expect(day.b).toBeGreaterThan(240);
    expect(toKelvin(fromKelvin(3200))).toBeCloseTo(3200, -2);
    expect(toKelvin({ r: 0, g: 0, b: 255 })).toBeNull();
  });
});
