// Keyboard rules for show day: Space is GO, held keys don't repeat it, and
// hotkeys stay off while typing in a box.

export function isTyping(target: EventTarget | null): boolean {
  if (typeof HTMLElement === 'undefined' || !(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  const tag = target.tagName;
  if (tag === 'TEXTAREA' || tag === 'SELECT') return true;
  if (tag === 'INPUT') {
    const type = (target as HTMLInputElement).type;
    // Sliders, checkboxes and color pickers aren't typing.
    return !['range', 'checkbox', 'radio', 'color', 'button', 'submit'].includes(type);
  }
  return false;
}

export type Hotkey = 'go' | 'back' | 'undo' | 'redo' | 'save' | null;

export interface KeyLike {
  key: string;
  code?: string;
  repeat: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  target: EventTarget | null;
}

/** Which action a keydown means, if any. */
export function hotkeyFor(e: KeyLike): Hotkey {
  if (isTyping(e.target)) return null;
  const mod = e.ctrlKey || e.metaKey;
  if (!mod && !e.altKey && (e.key === ' ' || e.code === 'Space')) {
    return e.repeat ? null : 'go';
  }
  if (!mod && !e.altKey && e.key.toLowerCase() === 'b') {
    return e.repeat ? null : 'back';
  }
  if (mod && e.key.toLowerCase() === 'z') return e.shiftKey ? 'redo' : 'undo';
  if (mod && e.key.toLowerCase() === 'y') return 'redo';
  if (mod && e.key.toLowerCase() === 's') return 'save';
  return null;
}
