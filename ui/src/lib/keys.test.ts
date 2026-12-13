import { describe, expect, it } from 'vitest';
import { hotkeyFor, type KeyLike } from './keys';

const key = (k: Partial<KeyLike>): KeyLike => ({
  key: '',
  repeat: false,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  target: null,
  ...k,
});

describe('hotkeys', () => {
  it('space is GO, but not when held down', () => {
    expect(hotkeyFor(key({ key: ' ' }))).toBe('go');
    expect(hotkeyFor(key({ key: ' ', repeat: true }))).toBeNull();
  });
  it('B is Back', () => {
    expect(hotkeyFor(key({ key: 'b' }))).toBe('back');
    expect(hotkeyFor(key({ key: 'B' }))).toBe('back');
  });
  it('undo, redo and save', () => {
    expect(hotkeyFor(key({ key: 'z', ctrlKey: true }))).toBe('undo');
    expect(hotkeyFor(key({ key: 'Z', ctrlKey: true, shiftKey: true }))).toBe('redo');
    expect(hotkeyFor(key({ key: 's', ctrlKey: true }))).toBe('save');
  });
  it('other keys do nothing', () => {
    expect(hotkeyFor(key({ key: 'a' }))).toBeNull();
    expect(hotkeyFor(key({ key: ' ', ctrlKey: true }))).toBeNull();
  });
});
