// Keeps a phone or tablet's screen on while it runs the show. The laptop has
// its own lock (show mode and the window app), so this is for devices that
// joined over the Wi-Fi.
//
// The Screen Wake Lock API only exists on secure pages (https or localhost),
// and phones reach the app over plain http on the LAN. Where it's missing, a
// tiny silent video plays on a loop instead: phones keep the screen on while
// media plays (the trick NoSleep.js uses). Browsers only start either one
// from a tap, and drop it when the page is hidden, so each tap and each
// return to the page takes it again if it was lost.

export function keepAwake(): () => void {
  const native = 'wakeLock' in navigator;
  let lock: WakeLockSentinel | null = null;
  let asking = false;
  let stopped = false;
  let video: HTMLVideoElement | null = null;

  // Runs on every tap, so it returns early when the lock is already held.
  function take() {
    if (stopped || document.visibilityState !== 'visible') return;
    if (native) {
      if (asking || (lock && !lock.released)) return;
      asking = true;
      navigator.wakeLock
        .request('screen')
        .then(
          // A lock that arrives after we stopped is let go at once.
          (l) => (stopped ? void l.release() : (lock = l)),
          () => {}, // Not allowed yet (no tap so far): the next tap tries again.
        )
        .finally(() => (asking = false));
    } else {
      video ??= silentVideo();
      if (video.paused) video.play().catch(() => {});
    }
  }

  window.addEventListener('pointerdown', take, true);
  document.addEventListener('visibilitychange', take);
  take();

  return () => {
    stopped = true;
    window.removeEventListener('pointerdown', take, true);
    document.removeEventListener('visibilitychange', take);
    void lock?.release().catch(() => {});
    video?.pause();
    video?.remove();
  };
}

function silentVideo(): HTMLVideoElement {
  const v = document.createElement('video');
  v.muted = true;
  v.loop = true;
  v.playsInline = true;
  // iOS reads the attributes, not just the properties.
  v.setAttribute('muted', '');
  v.setAttribute('playsinline', '');
  v.setAttribute('aria-hidden', 'true');
  v.style.cssText =
    'position:fixed;left:0;top:0;width:1px;height:1px;opacity:0.01;pointer-events:none';
  for (const [src, type] of [
    ['/keep-awake.webm', 'video/webm'],
    ['/keep-awake.mp4', 'video/mp4'],
  ]) {
    const s = document.createElement('source');
    s.src = src;
    s.type = type;
    v.append(s);
  }
  document.body.append(v);
  return v;
}
