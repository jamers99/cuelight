import { describe, expect, it } from 'vitest';
import { Echoes } from './echoes';

const c = (r: number) => ({ r, g: 0, b: 0 });

describe('Echoes', () => {
  it('follows the first color and changes from elsewhere', () => {
    const e = new Echoes();
    expect(e.fromElsewhere(c(1))).toBe(true);
    expect(e.fromElsewhere(c(2))).toBe(true);
  });

  it('ignores repeats of the same stage color', () => {
    const e = new Echoes();
    e.fromElsewhere(c(1));
    expect(e.fromElsewhere(c(1))).toBe(false);
  });

  it('ignores its own colors coming back, one by one or skipped ahead', () => {
    const e = new Echoes();
    e.fromElsewhere(c(0));
    e.sent(c(1));
    e.sent(c(2));
    e.sent(c(3));
    e.sent(c(4));
    expect(e.fromElsewhere(c(1))).toBe(false);
    // The server skipped 2 and went straight to 3.
    expect(e.fromElsewhere(c(3))).toBe(false);
    expect(e.fromElsewhere(c(4))).toBe(false);
    // Nothing outstanding now, so 2 must be someone else.
    expect(e.fromElsewhere(c(2))).toBe(true);
  });

  it('follows a change from elsewhere mid-drag, then our next color', () => {
    const e = new Echoes();
    e.fromElsewhere(c(0));
    e.sent(c(1));
    e.sent(c(2));
    expect(e.fromElsewhere(c(9))).toBe(true);
    // 2 was applied after their change; it is what the stage really shows.
    expect(e.fromElsewhere(c(2))).toBe(true);
  });

  it('handles dragging back over the same color', () => {
    const e = new Echoes();
    e.fromElsewhere(c(0));
    e.sent(c(1));
    e.sent(c(2));
    e.sent(c(1));
    expect(e.fromElsewhere(c(1))).toBe(false);
    expect(e.fromElsewhere(c(2))).toBe(false);
    expect(e.fromElsewhere(c(1))).toBe(false);
  });
});
