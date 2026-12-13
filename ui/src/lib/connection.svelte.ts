// The WebSocket link to the engine. Reconnects on its own.

import type { Command, Frame, Meta, ServerMessage, State } from './types';

class Connection {
  connected = $state(false);
  state = $state<State | null>(null);
  meta = $state<Meta | null>(null);
  frame = $state<Frame | null>(null);
  dmx = $state<number[]>([]);
  error = $state<string | null>(null);

  #ws: WebSocket | null = null;
  #retry: ReturnType<typeof setTimeout> | null = null;
  #errorTimer: ReturnType<typeof setTimeout> | null = null;

  start() {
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
      if (this.#retry) clearTimeout(this.#retry);
      this.#retry = setTimeout(() => this.start(), 1000);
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
    this.error = message;
    if (this.#errorTimer) clearTimeout(this.#errorTimer);
    this.#errorTimer = setTimeout(() => (this.error = null), 6000);
  }

  send(cmd: Command) {
    if (this.#ws?.readyState === WebSocket.OPEN) {
      this.#ws.send(JSON.stringify(cmd));
    } else {
      this.showError("Not connected to the engine, so that didn't go through.");
    }
  }
}

export const conn = new Connection();
