import { describe, expect, it } from 'vitest';
import { codeFromHash } from './connection.svelte';

describe('codeFromHash', () => {
  it('reads the code from a QR link', () => {
    expect(codeFromHash('#join=042913')).toBe('042913');
  });
  it('ignores anything else', () => {
    expect(codeFromHash('')).toBeNull();
    expect(codeFromHash('#join=12')).toBeNull();
    expect(codeFromHash('#other=123456')).toBeNull();
  });
});
