// Small helpers about the patched lights, shared by the screens.
import type { Light, LightInfo } from './types';

export type Info = Record<string, LightInfo>;

export function channelsOf(l: Light, info: Info): number {
  return info[l.id]?.channels ?? 1;
}

/** "1-9", or "12" for a one-channel light. */
export function channelRange(l: Light, info: Info): string {
  const n = channelsOf(l, info);
  return n <= 1 ? String(l.address) : `${l.address}-${l.address + n - 1}`;
}

export function hasColor(l: Light, info: Info): boolean {
  return info[l.id]?.has_color ?? false;
}

/** The light using a DMX channel (1-512), if any. */
export function ownerOf(ch: number, lights: Light[], info: Info): Light | undefined {
  return lights.find((l) => ch >= l.address && ch < l.address + channelsOf(l, info));
}

/** Named groups in the order they first appear. */
export function groupNames(lights: Light[]): string[] {
  const names: string[] = [];
  for (const l of lights) if (l.group && !names.includes(l.group)) names.push(l.group);
  return names;
}

/** Quick-pick buttons: everything, each group, then color or white lights when the rig has both. */
export function quickPicks(lights: Light[], info: Info): { name: string; ids: string[] }[] {
  const picks = [{ name: 'All', ids: lights.map((l) => l.id) }];
  for (const g of groupNames(lights)) {
    picks.push({
      name: g,
      ids: lights.filter((l) => l.group === g).map((l) => l.id),
    });
  }
  const color = lights.filter((l) => hasColor(l, info)).map((l) => l.id);
  if (color.length && color.length < lights.length) {
    picks.push({ name: 'Color lights', ids: color });
    picks.push({
      name: 'White lights',
      ids: lights.filter((l) => !hasColor(l, info)).map((l) => l.id),
    });
  }
  return picks;
}
