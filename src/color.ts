export type HsvColor = { hue: number; saturation: number; brightness: number };

export function parseHexColor(value: string): string | null {
  const digits = value.trim().replace(/^#/, '').toLowerCase();
  if (!/^(?:[0-9a-f]{3}|[0-9a-f]{6})$/.test(digits)) return null;
  return '#' + (digits.length === 3 ? digits.replace(/./g, '$&$&') : digits);
}

export function hexToHsv(hex: string): HsvColor {
  const [red, green, blue] = [1, 3, 5].map(index => Number.parseInt(hex.slice(index, index + 2), 16) / 255);
  const brightest = Math.max(red, green, blue);
  const chroma = brightest - Math.min(red, green, blue);
  let hue = 0;
  if (chroma) {
    if (brightest === red) hue = (green - blue) / chroma;
    else if (brightest === green) hue = 2 + (blue - red) / chroma;
    else hue = 4 + (red - green) / chroma;
  }
  return {
    hue: (hue * 60 + 360) % 360,
    saturation: brightest ? 100 * chroma / brightest : 0,
    brightness: 100 * brightest,
  };
}

export function hsvToHex({ hue, saturation, brightness }: HsvColor): string {
  const sector = (hue % 360) / 60;
  const value = brightness / 100;
  const chroma = value * saturation / 100;
  const secondary = chroma * (1 - Math.abs(sector % 2 - 1));
  const rgb = [
    [chroma, secondary, 0], [secondary, chroma, 0], [0, chroma, secondary],
    [0, secondary, chroma], [secondary, 0, chroma], [chroma, 0, secondary],
  ][Math.floor(sector)];
  const base = value - chroma;
  return '#' + rgb.map(channel => Math.round((channel + base) * 255).toString(16).padStart(2, '0')).join('');
}
