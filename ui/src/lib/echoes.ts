import { sameColor } from './color';
import type { Rgb } from './types';

/**
 * Tells a control's own changes coming back from the stage apart from
 * changes made somewhere else (another screen, the controller, a GO).
 *
 * Every color sent is remembered until the stage shows it. Messages arrive
 * in the order they were sent, and the server may skip straight to the
 * newest state, so seeing one sent color means every older one is done too.
 * A stage color that was never sent is someone else's change: follow it and
 * forget what's outstanding, since the stage has moved past it.
 */
export class Echoes {
  private outstanding: Rgb[] = [];
  private last: Rgb | null = null;

  /** Call when this control sends a color. */
  sent(c: Rgb) {
    this.outstanding.push(c);
    // Anything this old will never come back; don't let the list grow.
    if (this.outstanding.length > 64) this.outstanding.shift();
  }

  /** Call with each stage color; true when it is a change made elsewhere. */
  fromElsewhere(c: Rgb): boolean {
    // State arrives for many reasons; only a new color value means anything.
    if (this.last && sameColor(this.last, c)) return false;
    this.last = c;
    const i = this.outstanding.findIndex((s) => sameColor(s, c));
    if (i >= 0) {
      this.outstanding.splice(0, i + 1);
      return false;
    }
    this.outstanding = [];
    return true;
  }
}
