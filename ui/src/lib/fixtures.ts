// Looking up fixtures in the library the engine carries (QLC+'s, plus a few
// checked ones).
import type { FixtureSummary } from './types';

export async function searchFixtures(q: string, limit = 30): Promise<FixtureSummary[]> {
  const res = await fetch(`/api/fixtures?q=${encodeURIComponent(q)}&limit=${limit}`);
  if (!res.ok) throw new Error(`Fixture search failed (${res.status})`);
  return (await res.json()) as FixtureSummary[];
}

const cache = new Map<string, Promise<FixtureSummary | undefined>>();

/** The library entry for one fixture, for its list of modes. */
export function findFixture(manufacturer: string, model: string): Promise<FixtureSummary | undefined> {
  const key = `${manufacturer}\u0000${model}`;
  let hit = cache.get(key);
  if (!hit) {
    hit = searchFixtures(`${manufacturer} ${model}`, 50)
      .then((list) => list.find((f) => f.manufacturer === manufacturer && f.model === model))
      .catch(() => undefined);
    cache.set(key, hit);
  }
  return hit;
}

export function modeLabel(m: { name: string; channels: number }): string {
  return `${m.name} (${m.channels} ch)`;
}
