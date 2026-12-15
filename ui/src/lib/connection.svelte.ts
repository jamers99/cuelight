// The link to the engine. Asks the server who this screen is first: the
// laptop connects straight away, a phone or tablet needs the join code once.
// Reconnects on its own.

import type { Command, Frame, Meta, ServerMessage, SessionInfo, State } from './types';

/** Pull a join code out of a QR link like http://192.168.1.20:7700/#join=123456. */
export function codeFromHash(hash: string): string | null {
  const m = /(?:^#|&)join=(\d{6})\b/.exec(hash);
  return m ? m[1] : null;
}

class Connection {
  connected = $state(false);
  state = $state<State | null>(null);
  meta = $state<Meta | null>(null);
  frame = $state<Frame | null>(null);
  dmx = $state<number[]>([]);
  error = $state<string | null>(null);
  /** Null until the server answers. */
  session = $state<SessionInfo | null>(null);
  joinError = $state<string | null>(null);
  joining = $state(false);

  /** A phone or tablet on the Wi-Fi rather than the laptop itself. */
  get remote() {
    return this.session?.remote ?? false;
  }

  /** A phone or tablet that still needs the code. */
  get needsCode() {
    return !!this.session && this.session.remote && !this.session.paired;
  }

  #ws: WebSocket | null = null;
  #retry: ReturnType<typeof setTimeout> | null = null;
  #errorTimer: ReturnType<typeof setTimeout> | null = null;

  async start() {
    try {
      const res = await fetch('/api/session', { cache: 'no-store' });
      if (!res.ok) throw new Error(String(res.status));
      this.session = (await res.json()) as SessionInfo;
    } catch {
      this.#later(() => this.start(), 2000);
      return;
    }
    if (this.needsCode) {
      const code = codeFromHash(location.hash);
      if (code) {
        history.replaceState(null, '', location.pathname);
        await this.join(code);
      }
      return;
    }
    if (location.hash.includes('join=')) history.replaceState(null, '', location.pathname);
    this.#open();
  }

  async join(code: string) {
    this.joining = true;
    this.joinError = null;
    try {
      const res = await fetch('/api/join', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ code }),
      });
      if (!res.ok) {
        this.joinError = (await res.text()) || "That didn't work. Try again.";
        return;
      }
      if (this.session) this.session = { ...this.session, paired: true, remote_on: true };
      this.#open();
    } catch {
      this.joinError = "Can't reach the laptop. Check you're on the same Wi-Fi.";
    } finally {
      this.joining = false;
    }
  }

  #later(fn: () => void, ms: number) {
    if (this.#retry) clearTimeout(this.#retry);
    this.#retry = setTimeout(fn, ms);
  }

  #open() {
    const proto = location.protocol === 'https:' ? 'wss' : 'ws';
    const ws = new WebSocket(`${proto}://${location.host}/ws`);
    this.#ws = ws;
    ws.onopen = () => {
      this.connected = true;
    };
    ws.onmessage = (ev) => this.#receive(JSON.parse(ev.data) as ServerMessage);
    ws.onclose = () => {
      this.connected = false;
      this.#ws = null;
      // A phone may have been turned away, so ask again who we are.
      this.#later(() => (this.remote ? this.start() : this.#open()), 1000);
    };
  }

  #receive(msg: ServerMessage) {
    switch (msg.type) {
      case 'state':
        this.state = msg.state;
        this.meta = msg.meta;
        break;
      case 'frame':
        this.frame = msg.frame;
        this.dmx = msg.dmx;
        break;
      case 'error':
        this.showError(msg.message);
        break;
    }
  }

  showError(message: string) {
    this.error = message.charAt(0).toUpperCase() + message.slice(1);
    if (this.#errorTimer) clearTimeout(this.#errorTimer);
    this.#errorTimer = setTimeout(() => (this.error = null), 6000);
  }

  send(cmd: Command) {
    if (this.#ws?.readyState === WebSocket.OPEN) {
      this.#ws.send(JSON.stringify(cmd));
    } else {
      this.showError("Not connected to the lights, so that didn't go through.");
    }
  }
}

export const conn = new Connection();
