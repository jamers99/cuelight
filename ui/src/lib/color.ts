import type { Rgb } from './types';

export const SWATCHES: { name: string; color: Rgb }[] = [
  { name: 'White', color: { r: 255, g: 255, b: 255 } },
  { name: 'Candle', color: { r: 255, g: 120, b: 10 } },
  { name: 'Warm white', color: { r: 255, g: 190, b: 120 } },
  { name: 'Amber', color: { r: 255, g: 140, b: 0 } },
  { name: 'Red', color: { r: 255, g: 0, b: 0 } },
  { name: 'Pink', color: { r: 255, g: 60, b: 150 } },
  { name: 'Purple', color: { r: 150, g: 0, b: 255 } },
  { name: 'Blue', color: { r: 0, g: 40, b: 255 } },
  { name: 'Cyan', color: { r: 0, g: 220, b: 255 } },
  { name: 'Green', color: { r: 0, g: 255, b: 40 } },
  { name: 'Yellow', color: { r: 255, g: 230, b: 0 } },
];

export function toHex({ r, g, b }: Rgb): string {
  return '#' + [r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('');
}

/** A `#rrggbb` color, or null if the text isn't one. */
export function parseHex(hex: string): Rgb | null {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!m) return null;
  return { r: parseInt(m[1], 16), g: parseInt(m[2], 16), b: parseInt(m[3], 16) };
}

/** Like parseHex, but white when the text isn't a color. */
export function fromHex(hex: string): Rgb {
  return parseHex(hex) ?? { r: 255, g: 255, b: 255 };
}

export function css({ r, g, b }: Rgb, alpha = 1): string {
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

export function sameColor(a: Rgb, b: Rgb): boolean {
  return a.r === b.r && a.g === b.g && a.b === b.b;
}

const clamp255 = (v: number) => Math.max(0, Math.min(255, Math.round(v)));

/** Hue 0-360, strength (saturation) 0-1. Always full value: brightness is its own slider. */
export function fromHueStrength(hue: number, strength: number): Rgb {
  const h = (((hue % 360) + 360) % 360) / 60;
  const s = Math.max(0, Math.min(1, strength));
  const f = (n: number) => {
    const k = (n + h) % 6;
    return 255 * (1 - s * Math.max(0, Math.min(k, 4 - k, 1)));
  };
  return { r: clamp255(f(5)), g: clamp255(f(3)), b: clamp255(f(1)) };
}

/** The hue (0-360) and strength (0-1) of a color, ignoring how bright it is. */
export function toHueStrength({ r, g, b }: Rgb): { hue: number; strength: number } {
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  if (max === 0 || d === 0) return { hue: 0, strength: 0 };
  let h: number;
  if (max === r) h = ((g - b) / d) % 6;
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return { hue: (h * 60 + 360) % 360, strength: d / max };
}

export const KELVIN_MIN = 1500;
export const KELVIN_MAX = 8000;

/** The color of white light at a color temperature (Tanner Helland's fit), scaled to full. */
export function fromKelvin(kelvin: number): Rgb {
  const t = Math.max(1000, Math.min(40000, kelvin)) / 100;
  const r = t <= 66 ? 255 : 329.698727446 * Math.pow(t - 60, -0.1332047592);
  const g = t <= 66 ? 99.4708025861 * Math.log(t) - 161.1195681661 : 288.1221695283 * Math.pow(t - 60, -0.0755148492);
  const b = t >= 66 ? 255 : t <= 19 ? 0 : 138.5177312231 * Math.log(t - 10) - 305.0447927307;
  const c = { r: clamp255(r), g: clamp255(g), b: clamp255(b) };
  const peak = Math.max(c.r, c.g, c.b) || 1;
  return { r: clamp255((c.r * 255) / peak), g: clamp255((c.g * 255) / peak), b: clamp255((c.b * 255) / peak) };
}

/** The color temperature nearest a color, or null when the color isn't a shade of white. */
export function toKelvin(color: Rgb): number | null {
  let best = KELVIN_MIN;
  let bestDist = Infinity;
  for (let k = KELVIN_MIN; k <= KELVIN_MAX; k += 50) {
    const c = fromKelvin(k);
    const d = Math.abs(c.r - color.r) + Math.abs(c.g - color.g) + Math.abs(c.b - color.b);
    if (d < bestDist) {
      bestDist = d;
      best = k;
    }
  }
  return bestDist <= 12 ? best : null;
}

/** A CSS gradient through the given colors, for slider tracks. */
export function gradient(colors: Rgb[]): string {
  return `linear-gradient(to right, ${colors.map((c) => css(c)).join(', ')})`;
}
