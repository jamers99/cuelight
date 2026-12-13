import type { Rgb } from './types';

export const SWATCHES: { name: string; color: Rgb }[] = [
  { name: 'White', color: { r: 255, g: 255, b: 255 } },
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

export function fromHex(hex: string): Rgb {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!m) return { r: 255, g: 255, b: 255 };
  return { r: parseInt(m[1], 16), g: parseInt(m[2], 16), b: parseInt(m[3], 16) };
}

export function css({ r, g, b }: Rgb, alpha = 1): string {
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

export function sameColor(a: Rgb, b: Rgb): boolean {
  return a.r === b.r && a.g === b.g && a.b === b.b;
}
