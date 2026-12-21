import { afterEach, describe, expect, it, vi } from 'vitest';
import { keepAwake } from './keepAwake';

// Just enough of a browser to see what keepAwake asks for.
function fakeBrowser(opts: { wakeLock: boolean }) {
  const listeners = new Map<string, () => void>();
  const on = (type: string, fn: () => void) => listeners.set(type, fn);
  const off = (type: string) => listeners.delete(type);
  const lock = { released: false, release: vi.fn(async () => void (lock.released = true)) };
  const request = vi.fn(async () => lock);
  const videos: { paused: boolean; play: () => Promise<void>; pause: () => void; remove: () => void }[] = [];
  const doc = {
    visibilityState: 'visible',
    addEventListener: on,
    removeEventListener: off,
    body: { append: () => {} },
    createElement: (tag: string) => {
      if (tag !== 'video') return { append: () => {} };
      const v = {
        paused: true,
        style: {},
        setAttribute: () => {},
        append: () => {},
        play: vi.fn(async () => void (v.paused = false)),
        pause: vi.fn(() => void (v.paused = true)),
        remove: vi.fn(),
      };
      videos.push(v);
      return v;
    },
  };
  vi.stubGlobal('document', doc);
  vi.stubGlobal('window', { addEventListener: on, removeEventListener: off });
  vi.stubGlobal('navigator', opts.wakeLock ? { wakeLock: { request } } : {});
  const fire = async (type: string) => {
    listeners.get(type)?.();
    await settle();
  };
  return { doc, lock, request, videos, listeners, fire };
}

// Lets the wake lock request's promise chain finish.
const settle = () => new Promise((r) => setTimeout(r, 0));

afterEach(() => vi.unstubAllGlobals());

describe('keepAwake', () => {
  it('takes a screen wake lock where the browser has one', async () => {
    const b = fakeBrowser({ wakeLock: true });
    const stop = keepAwake();
    await settle();
    expect(b.request).toHaveBeenCalledWith('screen');

    // Taps while the lock is held don't ask again.
    await b.fire('pointerdown');
    expect(b.request).toHaveBeenCalledTimes(1);
    expect(b.videos).toHaveLength(0);

    // The browser drops it when the page is hidden; coming back takes it again.
    b.lock.released = true;
    await b.fire('visibilitychange');
    expect(b.request).toHaveBeenCalledTimes(2);

    stop();
    expect(b.lock.release).toHaveBeenCalled();
    expect(b.listeners.size).toBe(0);
  });

  it('plays a silent video on plain http, and again after a tap if it stopped', async () => {
    const b = fakeBrowser({ wakeLock: false });
    const stop = keepAwake();
    expect(b.videos).toHaveLength(1);
    const v = b.videos[0];
    expect(v.play).toHaveBeenCalledTimes(1);

    v.paused = true;
    await b.fire('pointerdown');
    expect(v.play).toHaveBeenCalledTimes(2);
    expect(b.videos).toHaveLength(1);

    stop();
    expect(v.pause).toHaveBeenCalled();
    expect(v.remove).toHaveBeenCalled();
  });

  it('waits while the page is hidden', async () => {
    const b = fakeBrowser({ wakeLock: true });
    b.doc.visibilityState = 'hidden';
    keepAwake();
    await settle();
    expect(b.request).not.toHaveBeenCalled();
  });

  it('asks once at a time, and lets go of a lock that arrives after it stopped', async () => {
    const b = fakeBrowser({ wakeLock: true });
    const stop = keepAwake();
    b.listeners.get('pointerdown')?.(); // a tap while the first request is pending
    expect(b.request).toHaveBeenCalledTimes(1);
    stop();
    await settle();
    expect(b.lock.release).toHaveBeenCalled();
  });
});
