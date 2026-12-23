// How numbers read on the displays.

/** A cue number as two digits: 1 → "01". */
export const pad = (n: number) => String(n).padStart(2, '0');

/** A fade time: 3 → "3s", 2.5 → "2.5s". */
export const seconds = (s: number) => (Number.isInteger(s) ? `${s}s` : `${s.toFixed(1)}s`);

/** A fade override's time: 0 is a snap. */
export const overrideLabel = (s: number) => (s === 0 ? 'Snap' : seconds(s));
