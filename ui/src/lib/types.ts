// Mirrors the Rust types sent over the WebSocket (crates/engine, crates/server).

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

export interface LightLevel {
  intensity: number;
  color: Rgb;
}

export interface FixtureRef {
  manufacturer: string;
  model: string;
  mode: string;
}

export interface Light {
  id: string;
  name: string;
  fixture: FixtureRef;
  address: number;
  x: number;
  y: number;
}

export interface Scene {
  id: number;
  name: string;
  levels: Record<string, LightLevel>;
}

export interface Cue {
  id: number;
  name: string;
  scene: number;
  fade: number;
}

export interface Show {
  version: number;
  name: string;
  lights: Light[];
  scenes: Scene[];
  cues: Cue[];
  settings: { back_fade: number; default_fade: number };
  next_id: number;
}

export interface State {
  show: Show;
  current: number | null;
  next: number | null;
  master: number;
  blackout: boolean;
  live: string[];
  can_undo: boolean;
  can_redo: boolean;
}

export interface OutputStatus {
  ok: boolean;
  text: string;
  detail: string | null;
}

export type OutputKind = 'sim' | 'enttec';

export interface Meta {
  show_file: string;
  output: OutputKind;
  output_status: OutputStatus;
  show_mode: boolean;
  show_mode_problem: string | null;
  unsaved: boolean;
  last_save_error: string | null;
  resumed: string | null;
  shows: string[];
}

export interface SimLight {
  id: string;
  r: number;
  g: number;
  b: number;
  intensity: number;
  strobe: boolean;
}

export interface FadeStatus {
  progress: number;
  remaining: number;
}

export interface Frame {
  lights: SimLight[];
  levels: Record<string, LightLevel>;
  fade: FadeStatus | null;
}

export type ServerMessage =
  | { type: 'state'; state: State; meta: Meta }
  | { type: 'frame'; frame: Frame; dmx: number[] }
  | { type: 'error'; message: string };

/** Commands the screens send. */
export type Command =
  | { type: 'go' }
  | { type: 'back' }
  | { type: 'goto_cue'; index: number }
  | { type: 'set_master'; value: number }
  | { type: 'set_blackout'; on: boolean }
  | { type: 'set_live'; lights: string[]; intensity?: number; color?: Rgb }
  | { type: 'clear_live'; lights?: string[] }
  | { type: 'record_cue'; name?: string }
  | { type: 'update_cue'; index: number }
  | { type: 'rename_cue'; index: number; name: string }
  | { type: 'set_cue_fade'; index: number; fade: number }
  | { type: 'delete_cue'; index: number }
  | { type: 'move_cue'; from: number; to: number }
  | { type: 'set_show_name'; name: string }
  | { type: 'set_back_fade'; seconds: number }
  | { type: 'undo' }
  | { type: 'redo' }
  | { type: 'save' }
  | { type: 'save_as'; name: string }
  | { type: 'open'; name: string }
  | { type: 'new_show'; name: string }
  | { type: 'set_output'; output: OutputKind }
  | { type: 'set_show_mode'; on: boolean }
  | { type: 'dismiss_resumed' }
  | { type: 'start_from_top' };
