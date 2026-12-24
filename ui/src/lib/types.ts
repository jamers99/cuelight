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
  group?: string;
  /** Where the beam lands on the stage drawing; missing means the default spot. */
  beam?: Spot;
}

export interface Spot {
  x: number;
  y: number;
}

/** What a light can do, worked out from its fixture file. */
export interface LightInfo {
  channels: number;
  has_dimmer: boolean;
  has_color: boolean;
  known: boolean;
}

export interface ModeSummary {
  name: string;
  channels: number;
  has_dimmer: boolean;
  has_color: boolean;
}

/** A fixture in the library, from GET /api/fixtures. */
export interface FixtureSummary {
  manufacturer: string;
  model: string;
  kind: string;
  built_in: boolean;
  modes: ModeSummary[];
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
  /** As saved; missing goes by address. `State.cable_order` is always whole. */
  cable_order?: string[];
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
  /** Seconds every fade takes instead of its own (0 = snap), or null when off. */
  fade_override: number | null;
  live: string[];
  can_undo: boolean;
  can_redo: boolean;
  info: Record<string, LightInfo>;
  /** Every light's id in the order the DMX cable reaches them. */
  cable_order: string[];
  patch_problems: string[];
  /** The line check that's running, or its results until they're closed. */
  line_check: LineCheckState | null;
}

export interface LineCheckState {
  /** The light that's up, or was last. */
  light: string;
  /** Which one it is, from 1. */
  position: number;
  count: number;
  held: boolean;
  /** Set once it's over and only the results are left to read. */
  ended: 'finished' | 'stopped' | 'timed_out' | null;
  /** Lights the person marked, in cable order. */
  dark: DarkLight[];
  /** Lights the app can't bring up. */
  skipped: string[];
}

/** A light marked as not coming on, and where to look. */
export type DarkLight = { light: string } & (
  | { look_at: 'cable'; before: string | null }
  | { look_at: 'light' }
  | { look_at: 'after'; first: string }
);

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
  unsaved: boolean;
  last_save_error: string | null;
  resumed: string | null;
  open_problem: string | null;
  shows: string[];
  agents: AgentsMeta;
  remote: RemoteMeta;
  /** The controller plugged in, like "APC mini mk2". */
  controller: string | null;
  /** The controllers the app knows, from its profile files. */
  controllers: string[];
  /** Profile files in the controllers folder that couldn't be read. */
  controller_problems: string[];
  /** Named colors saved on this computer, for every show. */
  colors: SavedColor[];
}

export interface SavedColor {
  name: string;
  color: Rgb;
}

export interface Activity {
  at: number;
  text: string;
}

export interface AgentsMeta {
  on: boolean;
  url: string | null;
  token: string | null;
  connect_command: string | null;
  busy: boolean;
  activity: Activity[];
}

export interface RemoteMeta {
  on: boolean;
  urls: string[];
  join_code: string | null;
  devices: number;
  problem: string | null;
  locked_out: boolean;
  /** Anything has reached the network listeners since the remote was turned on. */
  reached: boolean;
  /** Laptop only: how to let phones through this computer's firewall. */
  firewall: FirewallHelp | null;
}

export interface FirewallHelp {
  /** "linux", "windows", "macos", ... */
  os: string;
  /** On Linux: "ufw" or "firewalld", when one was found. */
  tool: string | null;
  command: string | null;
  /** `cuelight install` opened the port. */
  opened: boolean;
}

/** GET /api/session: is this screen a phone or tablet, and has it joined? */
export interface SessionInfo {
  remote: boolean;
  paired: boolean;
  remote_on: boolean;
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
  | { type: 'goto_cue'; index: number; fade?: number }
  | { type: 'set_master'; value: number }
  | { type: 'set_blackout'; on: boolean }
  | { type: 'set_fade_override'; seconds: number | null }
  | { type: 'set_live'; lights: string[]; intensity?: number; color?: Rgb }
  | { type: 'clear_live'; lights?: string[] }
  | { type: 'record_cue'; name?: string }
  | { type: 'update_cue'; index: number }
  | { type: 'copy_cue'; index: number }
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
  | { type: 'new_show'; name: string; keep_lights?: boolean }
  | { type: 'rename_show'; name: string }
  | { type: 'delete_show'; name: string }
  | { type: 'open_shows_folder' }
  | { type: 'set_output'; output: OutputKind }
  | { type: 'set_show_mode'; on: boolean }
  | { type: 'dismiss_resumed' }
  | { type: 'dismiss_open_problem' }
  | { type: 'start_from_top' }
  | {
      type: 'add_light';
      manufacturer: string;
      model: string;
      mode: string;
      name?: string;
      address?: number;
      count?: number;
      group?: string;
      x?: number;
      y?: number;
    }
  | {
      type: 'update_light';
      id: string;
      name?: string;
      address?: number;
      mode?: string;
      group?: string;
      x?: number;
      y?: number;
      beam?: Spot;
      reset_beam?: boolean;
    }
  | { type: 'remove_light'; id: string }
  | { type: 'set_cable_order'; lights: string[] }
  | { type: 'start_line_check' }
  | { type: 'hold_line_check'; on: boolean }
  | { type: 'step_line_check'; from: string; back?: boolean }
  | { type: 'mark_line_check'; light: string; dark: boolean }
  | { type: 'stop_line_check' }
  | { type: 'close_line_check' }
  | { type: 'set_agents'; on: boolean }
  | { type: 'new_agent_token' }
  | { type: 'set_remote'; on: boolean }
  | { type: 'forget_devices' }
  | { type: 'save_color'; name: string; color: Rgb }
  | { type: 'delete_color'; name: string };
