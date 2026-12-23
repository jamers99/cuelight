import { describe, expect, it } from 'vitest';
import { overrideLabel, pad, seconds } from './format';

describe('format', () => {
  it('pads cue numbers and writes fade times', () => {
    expect(pad(1)).toBe('01');
    expect(seconds(3)).toBe('3s');
    expect(seconds(2.5)).toBe('2.5s');
  });
  it('calls a 0-second override a snap', () => {
    expect(overrideLabel(0)).toBe('Snap');
    expect(overrideLabel(10)).toBe('10s');
  });
});
