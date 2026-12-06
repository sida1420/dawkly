/**
 * Overlap Layout Scorer v2
 *
 * Separates three concerns cleanly:
 *   1. Physical ink visibility (exact left/right padding vs front-card shadow,
 *      actual glyph ink bounds + 4x4 ink-density profiles, smooth coverage curve).
 *   2. Per-card readability utility (prefix-aware concave title score without a
 *      0->1 cliff, gentle time score with an explicit modest complete-time bonus).
 *   3. Arrangement quality (header-overlap pressure-interpolated clique shape
 *      error covering both equal lanes and tight indents, plus cross-clique
 *      left-edge reuse) with a per-card-normalized close-call tie-breaker.
 *
 * Works in pure Node.js (zero DOM required, via built-in calibrated metrics)
 * and automatically upgrades to exact Canvas 2D kerning + 4x4 raster ink
 * profiles when a CanvasRenderingContext2D is supplied.
 */

export type ScorerCard = {
  id: string;
  top: number;
  bottom: number;
  title: string;
  time: string;
  showTime: boolean;
};

export type ScorerBox = {
  left: number;
  right: number;
  order: number;
};

export type GlyphProfile = {
  /** Cumulative x advance of this glyph's origin from text start (left padding added separately). */
  origin: number;
  /** Advance width of this grapheme. */
  advance: number;
  /** Ink box relative to card top/left (before adding box.left and card.top). */
  left: number;
  right: number;
  top: number;
  bottom: number;
  /** 4x4 row-major normalized ink density weights (sum = 1): [r*4 + c], r=top..bottom, c=left..right. */
  grid: Float32Array;
};

export type FontStyleSpec = {
  font: string;
  baseline: number;
  /** ASCII 32..126 table: [advance, ascent, descent, inkLeft, inkRight] */
  table: readonly (readonly number[])[];
};

export type ScorerConfig = {
  /** Pixels from card left edge to text start (border-left + padding-left). */
  paddingLeft: number;
  /** Pixels from card right edge to text clip (padding-right). */
  paddingRight: number;
  /** Foreground occluder halo (e.g. 1px white box-shadow around cards). */
  shadow: number;
  /** Corner radius of foreground occluding cards. */
  borderRadius: number;
  /** Preferred tight indent when no headers overlap (pressure = 0). */
  indent: number;
  /** Smooth recognizable-start bonus weight: startWeight * ln(1 + prefixCredit). */
  startWeight: number;
  /** Blend between contiguous prefix credit and raw total credit for titles (0..1). */
  prefixBlend: number;
  /** Per-character upstream occlusion retention floor when computing prefix decay (0..1). */
  prefixRetentionFloor: number;
  /** Max base score for a complete time row (title base is 100). */
  timeWeight: number;
  /** Modest smooth bonus as time visibility approaches 100% (explicit tradeoff knob). */
  completeTimeBonus: number;
  /** Quadratic weight on clique shape error in the combined search objective. */
  shapeWeight: number;
  /** Weight per extra distinct left edge per card in the combined search objective. */
  edgeReuseWeight: number;
  /** Per-card readability tolerance within which arrangement breaks close calls. */
  closeCallPerCard: number;
};

export const SCORER_V2_DEFAULTS: ScorerConfig = {
  paddingLeft: 9,
  paddingRight: 6,
  shadow: 0.85,
  borderRadius: 4,
  indent: 14,
  startWeight: 5,
  prefixBlend: 0.75,
  prefixRetentionFloor: 0.35,
  timeWeight: 35,
  completeTimeBonus: 2.0,
  shapeWeight: 6,
  edgeReuseWeight: 3.0,
  closeCallPerCard: 1.1,
};

export type CardRowMeasurement = {
  title: number;
  titlePrefix: number;
  titleTotal: number;
  time: number;
  timeTotal: number;
  titleScore: number;
  timeScore: number;
};

export type ArrangementScore = {
  /** Mean squared deviation from pressure-interpolated clique targets (0 = ideal). */
  shapeError: number;
  /** Count of distinct rounded left edges across the cluster. */
  distinctLefts: number;
  /** Extra distinct left edges above the cluster's minimum clique concurrency, per card. */
  extraEdgesPerCard: number;
  /** Mean unbacked-left whitespace fraction: (1/n) * sum_i (unbackedHeightFrac_i * left_i / width). */
  deadLeft: number;
  /** Standard deviation of gaps between sorted distinct left edges (px). */
  irregularity: number;
  /** Furthest right starting edge in the cluster (px). */
  maxLeft: number;
};

export type ScoreReport = {
  rows: CardRowMeasurement[];
  /** Per-card readability score (strictly separated from arrangement). */
  readability: number;
  /** Per-card title-only readability score (prevents close-call snaps from trading title chars for time fragments). */
  titleReadability: number;
  /** Pure geometry/alignment measurements (strictly separated from readability). */
  arrangement: ArrangementScore;
  /** Combined scalar for continuous optimization: readability - shapeWeight*shapeError - edgeReuseWeight*extraEdgesPerCard. */
  value: number;
};

const EPS = 1e-6;
const segmenter = new Intl.Segmenter(undefined, { granularity: 'grapheme' });

/** Smooth glyph visibility credit: ~1.0 for <=20% covered, 0.10 at 50%, ~0 above 75%. */
export function glyphCredit(coveredFraction: number): number {
  const c = Math.max(0, Math.min(1, coveredFraction));
  return 10 ** (-((2 * c) ** 4));
}

// Built-in Segoe UI / system-ui metrics matching the fixture styling (bold 14px & 11px).
export const DEFAULT_FONT_SPECS: readonly [FontStyleSpec, FontStyleSpec] = [
  {
    font: 'bold 14px system-ui',
    baseline: 20,
    table: [
      [3.8623046875,0,0,0,0],[4.580078125,10,0,0,4],[6.904296875,10,-7,-1,6],[8.2919921875,10,-1,1,9],[8.052734375,11,1,0,8],
      [12.140625,10,0,0,12],[11.89453125,10,0,0,12],[4.1015625,10,-7,0,4],[5.16796875,10,2,0,6],[5.16796875,10,2,1,5],
      [6.37109375,10,-5,0,7],[9.8984375,8,-1,-1,9],[3.7939453125,1,2,1,4],[5.66015625,4,-2,0,6],[3.7939453125,2,0,0,4],
      [6.20703125,10,1,1,7],[8.052734375,10,0,0,8],[8.052734375,10,0,-1,7],[8.052734375,10,0,0,8],[8.052734375,10,0,0,8],
      [8.052734375,10,0,1,8],[8.052734375,10,0,0,8],[8.052734375,10,0,0,8],[8.052734375,10,0,0,8],[8.052734375,10,0,0,8],
      [8.052734375,10,0,0,8],[3.7939453125,7,0,0,4],[3.7939453125,7,2,1,4],[9.8984375,7,0,-1,9],[9.8984375,6,-2,-1,9],
      [9.8984375,7,0,-1,9],[6.1318359375,10,0,0,7],[13.357421875,10,0,0,13],[9.84375,10,0,1,11],[8.9755859375,10,0,0,9],
      [8.736328125,10,0,0,9],[10.322265625,10,0,0,11],[7.451171875,10,0,0,8],[7.2802734375,10,0,0,8],[9.953125,10,0,0,10],
      [10.7255859375,10,0,0,10],[4.4365234375,10,0,0,4],[6.234375,10,0,1,6],[9.0849609375,10,0,0,10],[7.1572265625,10,0,0,8],
      [13.3984375,10,0,0,13],[11.060546875,10,0,0,11],[10.6162109375,10,0,0,11],[8.599609375,10,0,0,9],[10.6162109375,10,1,0,12],
      [9.1396484375,10,0,0,10],[7.84765625,10,0,0,8],[8.203125,10,0,1,9],[10.1240234375,10,0,0,10],[9.337890625,10,0,1,10],
      [14.068359375,10,0,1,15],[9.173828125,10,0,1,10],[8.4970703125,10,0,1,9],[8.4970703125,10,0,0,9],[5.16796875,10,2,-1,6],
      [6.1044921875,10,1,1,7],[5.16796875,10,2,0,5],[9.8984375,10,-4,-1,9],[5.810546875,-1,2,1,7],[4.3955078125,10,-8,0,5],
      [7.533203125,7,0,0,8],[8.681640625,10,0,0,9],[6.7197265625,7,0,0,7],[8.66796875,10,0,0,9],[7.57421875,7,0,0,8],
      [5.3662109375,10,0,0,6],[8.66796875,7,3,0,9],[8.4287109375,10,0,0,8],[3.978515625,10,0,0,4],[3.978515625,10,3,2,4],
      [7.8271484375,10,0,0,9],[3.978515625,10,0,0,4],[12.82421875,7,0,0,13],[8.4697265625,7,0,0,9],[8.55859375,7,0,0,9],
      [8.681640625,7,3,0,9],[8.66796875,7,3,0,9],[5.5712890625,7,0,0,6],[6.1591796875,7,0,0,7],[5.4482421875,9,0,0,6],
      [8.4697265625,7,0,0,8],[7.587890625,7,0,1,8],[11.1630859375,7,0,1,12],[7.7314453125,7,0,1,8],[7.533203125,7,3,1,8],
      [6.7060546875,7,0,1,7],[5.16796875,10,2,0,5],[4.56640625,11,3,-1,4],[5.16796875,10,2,0,5],[9.8984375,5,-3,-1,9],
    ],
  },
  {
    font: '11px system-ui',
    baseline: 36,
    table: [
      [3.01318359375,0,0,0,0],[3.1259765625,8,0,0,3],[4.31298828125,8,-6,0,4],[6.4990234375,8,-1,1,7],[5.9296875,9,1,0,6],
      [9.001953125,8,0,0,9],[8.80322265625,8,0,0,9],[2.52978515625,8,-6,0,2],[3.3193359375,8,2,0,4],[3.3193359375,8,2,1,3],
      [4.5869140625,8,-4,0,5],[7.52490234375,6,-1,0,7],[2.384765625,1,2,1,2],[4.39892578125,3,-2,0,4],[2.384765625,2,0,0,3],
      [4.2861328125,8,1,1,5],[5.9296875,8,0,0,6],[5.9296875,8,0,0,5],[5.9296875,8,0,0,6],[5.9296875,8,0,0,6],
      [5.9296875,8,0,1,6],[5.9296875,8,0,0,6],[5.9296875,8,0,0,6],[5.9296875,8,0,0,6],[5.9296875,8,0,0,6],
      [5.9296875,8,0,0,6],[2.384765625,6,0,0,3],[2.384765625,6,2,1,3],[7.52490234375,6,-1,-1,7],[7.52490234375,5,-2,0,7],
      [7.52490234375,6,-1,-1,7],[4.9306640625,8,0,0,5],[10.505859375,8,1,0,10],[7.09521484375,8,0,1,8],[6.3056640625,8,0,0,7],
      [6.810546875,8,0,0,7],[7.712890625,8,0,0,8],[5.564453125,8,0,0,6],[5.37109375,8,0,0,6],[7.54638671875,8,0,0,8],
      [7.8095703125,8,0,0,8],[2.92724609375,8,0,0,3],[3.92626953125,8,0,1,4],[6.380859375,8,0,0,7],[5.177734375,8,0,0,6],
      [9.87744140625,8,0,0,10],[8.228515625,8,0,0,8],[8.29296875,8,0,0,9],[6.16064453125,8,0,0,7],[8.29296875,8,1,0,9],
      [6.57958984375,8,0,0,7],[5.84375,8,0,0,6],[5.76318359375,8,0,1,6],[7.55712890625,8,0,0,7],[6.83203125,8,0,1,8],
      [10.27490234375,8,0,1,11],[6.48828125,8,0,1,7],[6.080078125,8,0,1,7],[6.2734375,8,0,1,7],[3.3193359375,8,2,0,4],
      [4.16796875,8,1,1,5],[3.3193359375,8,2,0,3],[7.52490234375,8,-3,0,7],[4.5654296875,-1,2,1,5],[2.94873046875,9,-7,0,3],
      [5.5966796875,6,0,0,6],[6.466796875,8,0,0,7],[5.0810546875,6,0,0,5],[6.4775390625,8,0,0,6],[5.75244140625,6,0,0,6],
      [3.44287109375,8,0,0,4],[6.4775390625,6,2,0,6],[6.22509765625,8,0,0,6],[2.6640625,8,0,0,3],[2.6640625,8,2,2,3],
      [5.4677734375,8,0,0,6],[2.6640625,8,0,0,2],[9.474609375,6,0,0,9],[6.22509765625,6,0,0,6],[6.4453125,6,0,0,7],
      [6.466796875,6,2,0,7],[6.4775390625,6,2,0,6],[3.82421875,6,0,0,5],[4.66748046875,6,0,0,5],[3.7275390625,8,0,1,4],
      [6.22509765625,6,0,0,6],[5.26904296875,6,0,1,6],[7.94921875,6,0,1,9],[5.048828125,6,0,1,6],[5.32275390625,6,2,1,6],
      [4.9736328125,6,0,1,6],[3.3193359375,8,2,0,4],[2.6318359375,8,2,0,2],[3.3193359375,8,2,0,4],[7.52490234375,4,-2,0,7],
    ],
  },
];

// Map Latin-extended letters whose NFD decomposition does NOT reduce to ASCII (e.g. Vietnamese đ/Đ).
const LATIN_FALLBACK: Record<string, string> = {
  đ: 'd', Đ: 'D', ł: 'l', Ł: 'L', ø: 'o', Ø: 'O', ß: 's', æ: 'a', Æ: 'A', œ: 'o', Œ: 'O', þ: 'p', Þ: 'P',
};

function makeUniformGrid(): Float32Array {
  const g = new Float32Array(16);
  g.fill(1 / 16);
  return g;
}

function outerProductGrid(v: readonly number[], h: readonly number[]): Float32Array {
  const g = new Float32Array(16);
  let sum = 0;
  for (let r = 0; r < 4; r++) {
    for (let c = 0; c < 4; c++) {
      const val = v[r] * h[c];
      g[r * 4 + c] = val;
      sum += val;
    }
  }
  if (sum > 0) for (let i = 0; i < 16; i++) g[i] /= sum;
  return g;
}

// Analytical 4x4 ink density profiles for headless mode (capturing heavy baseline bars,
// hollow digit centers, two-dot colons, and horizontal dashes without needing a DOM).
const GRID_UNIFORM = makeUniformGrid();
const GRID_COLON = outerProductGrid([0.48, 0.02, 0.02, 0.48], [0.15, 0.35, 0.35, 0.15]);
const GRID_ROUND_DIGIT = outerProductGrid([0.26, 0.23, 0.23, 0.28], [0.33, 0.17, 0.17, 0.33]);
const GRID_TOP_HEAVY_DIGIT = outerProductGrid([0.30, 0.25, 0.21, 0.24], [0.26, 0.24, 0.24, 0.26]);
const GRID_BOTTOM_HEAVY_DIGIT = outerProductGrid([0.23, 0.23, 0.25, 0.29], [0.28, 0.22, 0.22, 0.28]);
const GRID_ONE = outerProductGrid([0.23, 0.25, 0.25, 0.27], [0.12, 0.38, 0.38, 0.12]);
const GRID_DASH = outerProductGrid([0.0, 0.50, 0.50, 0.0], [0.25, 0.25, 0.25, 0.25]);
const GRID_HOLLOW_LETTER = outerProductGrid([0.26, 0.23, 0.23, 0.28], [0.32, 0.18, 0.18, 0.32]);

function fallbackInkGrid(ch: string): Float32Array {
  if (ch === ':') return GRID_COLON;
  if (ch === '–' || ch === '-' || ch === '—') return GRID_DASH;
  if (ch === '0' || ch === '8') return GRID_ROUND_DIGIT;
  if (ch === '1') return GRID_ONE;
  if (ch === '9' || ch === '7') return GRID_TOP_HEAVY_DIGIT;
  if (ch === '2' || ch === '3' || ch === '4' || ch === '5' || ch === '6') return GRID_BOTTOM_HEAVY_DIGIT;
  if ('OoCcDdGgQqUu0'.includes(ch)) return GRID_HOLLOW_LETTER;
  return GRID_UNIFORM;
}

export type CanvasGlyphContext = {
  measureCtx: CanvasRenderingContext2D;
  rasterCtx?: CanvasRenderingContext2D;
};

/**
 * Create a reusable v2 scorer instance.
 * Pass `canvas` (optional) in a browser to measure real kerning + 4x4 per-glyph
 * raster ink density profiles (cached once per unique character).
 */
export function createScorerV2(
  options: {
    config?: Partial<ScorerConfig>;
    fonts?: readonly [FontStyleSpec, FontStyleSpec];
    canvas?: CanvasGlyphContext;
  } = {},
) {
  const cfg: ScorerConfig = { ...SCORER_V2_DEFAULTS, ...options.config };
  const fonts = options.fonts ?? DEFAULT_FONT_SPECS;
  const canvas = options.canvas;

  // Cache 4x4 rasterized ink profile + ink box per (fontIndex, grapheme)
  const glyphBoxCache = new Map<string, { left: number; right: number; ascent: number; descent: number; grid: Float32Array }>();
  const rowCache = new Map<string, GlyphProfile[]>();

  function measureGlyphCanvas(segment: string, fontIndex: 0 | 1) {
    const key = `${fontIndex}|${segment}`;
    const cached = glyphBoxCache.get(key);
    if (cached) return cached;

    const spec = fonts[fontIndex];
    const mctx = canvas!.measureCtx;
    mctx.font = spec.font;
    const m = mctx.measureText(segment);
    const inkLeft = m.actualBoundingBoxLeft ?? 0;
    const inkRight = m.actualBoundingBoxRight ?? m.width;
    const ascent = m.actualBoundingBoxAscent ?? (fontIndex ? 8 : 10);
    const descent = m.actualBoundingBoxDescent ?? 0;

    let grid = fallbackInkGrid(segment);
    if (canvas!.rasterCtx) {
      const rctx = canvas!.rasterCtx;
      const scale = 3;
      const ox = 8;
      const oy = 24;
      const cw = 96;
      const ch = 64;
      if (rctx.canvas.width !== cw) rctx.canvas.width = cw;
      if (rctx.canvas.height !== ch) rctx.canvas.height = ch;
      rctx.setTransform(scale, 0, 0, scale, 0, 0);
      rctx.clearRect(0, 0, cw / scale, ch / scale);
      rctx.font = spec.font;
      rctx.fillStyle = '#000';
      rctx.fillText(segment, ox, oy);
      const { data } = rctx.getImageData(0, 0, cw, ch);

      const x0 = ox - inkLeft;
      const x1 = ox + inkRight;
      const y0 = oy - ascent;
      const y1 = oy + descent;
      const gw = Math.max(EPS, x1 - x0);
      const gh = Math.max(EPS, y1 - y0);

      const bins = new Float32Array(16);
      let totalAlpha = 0;
      const px0 = Math.max(0, Math.floor(x0 * scale) - 1);
      const px1 = Math.min(cw - 1, Math.ceil(x1 * scale) + 1);
      const py0 = Math.max(0, Math.floor(y0 * scale) - 1);
      const py1 = Math.min(ch - 1, Math.ceil(y1 * scale) + 1);
      for (let py = py0; py <= py1; py++) {
        const y = (py + 0.5) / scale;
        const r = Math.max(0, Math.min(3, Math.floor(((y - y0) / gh) * 4)));
        for (let px = px0; px <= px1; px++) {
          const alpha = data[(py * cw + px) * 4 + 3];
          if (!alpha) continue;
          const x = (px + 0.5) / scale;
          const c = Math.max(0, Math.min(3, Math.floor(((x - x0) / gw) * 4)));
          bins[r * 4 + c] += alpha;
          totalAlpha += alpha;
        }
      }
      if (totalAlpha > 0) {
        for (let i = 0; i < 16; i++) bins[i] /= totalAlpha;
        grid = bins;
      }
    }

    const res = { left: inkLeft, right: inkRight, ascent, descent, grid };
    if (glyphBoxCache.size > 1024) glyphBoxCache.clear();
    glyphBoxCache.set(key, res);
    return res;
  }

  function layoutRow(text: string, fontIndex: 0 | 1): GlyphProfile[] {
    const key = `${fontIndex}|${text}`;
    const cached = rowCache.get(key);
    if (cached) return cached;

    const spec = fonts[fontIndex];
    const glyphs: GlyphProfile[] = [];

    if (canvas) {
      const mctx = canvas.measureCtx;
      mctx.font = spec.font;
      let prevPrefix = '';
      let prevWidth = 0;
      for (const { segment } of segmenter.segment(text)) {
        const nextPrefix = prevPrefix + segment;
        const nextWidth = mctx.measureText(nextPrefix).width;
        const origin = prevWidth;
        const advance = nextWidth - prevWidth;
        if (segment.trim()) {
          const g = measureGlyphCanvas(segment, fontIndex);
          glyphs.push({
            origin,
            advance,
            left: cfg.paddingLeft + origin - g.left,
            right: cfg.paddingLeft + origin + g.right,
            top: spec.baseline - g.ascent,
            bottom: spec.baseline + g.descent,
            grid: g.grid,
          });
        }
        prevPrefix = nextPrefix;
        prevWidth = nextWidth;
      }
    } else {
      let advance = 0;
      for (const { segment } of segmenter.segment(text)) {
        const stripped = segment.normalize('NFD').replace(/\p{Mark}/gu, '');
        const mapped = LATIN_FALLBACK[stripped] ?? stripped;
        const code = mapped.charCodeAt(0) - 32;
        const entry = code >= 0 && code < spec.table.length ? spec.table[code] : undefined;
        let width: number;
        let ascent: number;
        let descent: number;
        let inkLeft: number;
        let inkRight: number;
        if (entry) {
          [width, ascent, descent, inkLeft = 0, inkRight = width] = entry;
          // Diacritics above lowercase letters increase ascent slightly in headless mode
          if (segment !== stripped) ascent = Math.max(ascent, fontIndex ? 9 : 11);
        } else if (mapped === '–' || mapped === '—') {
          width = fontIndex ? 5.5 : 7;
          ascent = 5;
          descent = 0;
          inkLeft = 0;
          inkRight = width;
        } else {
          // CJK / full-width fallback
          width = fontIndex ? 11 : 14;
          ascent = fontIndex ? 9 : 12;
          descent = fontIndex ? 2 : 3;
          inkLeft = 0;
          inkRight = width;
        }
        if (segment.trim()) {
          glyphs.push({
            origin: advance,
            advance: width,
            left: cfg.paddingLeft + advance - inkLeft,
            right: cfg.paddingLeft + advance + inkRight,
            top: spec.baseline - ascent,
            bottom: spec.baseline + descent,
            grid: fallbackInkGrid(mapped),
          });
        }
        advance += width;
      }
    }

    if (rowCache.size > 1024) rowCache.clear();
    rowCache.set(key, glyphs);
    return glyphs;
  }

  /**
   * Compute exact exposed ink fraction for a single glyph against all front cards,
   * using the 4x4 ink density grid (fast O(1) path when no partial vertical grazing).
   */
  function glyphExposedFraction(
    card: ScorerCard,
    box: ScorerBox,
    glyph: GlyphProfile,
    frontBoxes: readonly { card: ScorerCard; box: ScorerBox }[],
  ): number {
    const gx0 = box.left + glyph.left;
    const gx1 = box.left + glyph.right;
    const gy0 = card.top + glyph.top;
    const gy1 = card.top + glyph.bottom;
    const gw = gx1 - gx0;
    const gh = gy1 - gy0;
    if (gw <= EPS || gh <= EPS) return 0;

    // Card's own right padding clip and bottom edge clip
    const cardClipRight = box.right - cfg.paddingRight;
    if (gx0 >= cardClipRight || gy0 >= card.bottom) return 0;

    const shadow = cfg.shadow;
    const cornerR = cfg.borderRadius + shadow;
    const active: { left: number; top: number; bottom: number }[] = [];
    let fullHeightCut = cardClipRight;
    let hasPartialVertical = false;

    for (let k = 0; k < frontBoxes.length; k++) {
      const f = frontBoxes[k];
      const fTop = f.card.top - shadow;
      const fBot = f.card.bottom + shadow;
      if (fTop >= gy1 || fBot <= gy0) continue;
      const fLeft = f.box.left - shadow;
      if (fLeft >= gx1) continue;
      // Full-height straight edge only when glyph sits clear of the front card's rounded corners
      if (fTop + cornerR <= gy0 + EPS && fBot - cornerR >= gy1 - EPS) {
        if (fLeft < fullHeightCut) fullHeightCut = fLeft;
      } else {
        hasPartialVertical = true;
        active.push({ left: fLeft, top: fTop, bottom: fBot });
      }
    }

    const cardBottomClip = Math.min(gy1, card.bottom);
    const bottomClipped = cardBottomClip < gy1 - EPS;

    // Fast path: uniform vertical exposure across the glyph (95%+ of glyphs!)
    if (!hasPartialVertical && !bottomClipped) {
      if (fullHeightCut >= gx1 - EPS) return 1;
      if (fullHeightCut <= gx0 + EPS) return 0;
      // Integrate visible fraction across the 4 horizontal columns of the 4x4 grid
      const cw = gw * 0.25;
      let shown = 0;
      for (let col = 0; col < 4; col++) {
        const cx0 = gx0 + col * cw;
        const cx1 = cx0 + cw;
        const fracX = Math.max(0, Math.min(1, (fullHeightCut - cx0) / cw));
        if (fracX <= 0) break;
        const colMass =
          glyph.grid[col] + glyph.grid[4 + col] + glyph.grid[8 + col] + glyph.grid[12 + col];
        shown += colMass * fracX;
        if (cx1 >= fullHeightCut) break;
      }
      return Math.min(1, shown);
    }

    // General path: 4 vertical bands x 4 horizontal bands with exact vertical slice integration
    const rh = gh * 0.25;
    const cw = gw * 0.25;
    let shown = 0;

    for (let row = 0; row < 4; row++) {
      const ry0 = gy0 + row * rh;
      const ry1 = Math.min(gy0 + (row + 1) * rh, cardBottomClip);
      if (ry1 <= ry0 + EPS) continue;

      // Collect vertical split edges inside this band [ry0, ry1]
      const edges: number[] = [ry0, ry1];
      for (let a = 0; a < active.length; a++) {
        const t = active[a].top;
        const b = active[a].bottom;
        if (t > ry0 + EPS && t < ry1 - EPS) edges.push(t);
        if (b > ry0 + EPS && b < ry1 - EPS) edges.push(b);
      }
      if (edges.length > 2) edges.sort((a, b) => a - b);

      const rowBase = row * 4;
      for (let e = 1; e < edges.length; e++) {
        const sy0 = edges[e - 1];
        const sy1 = edges[e];
        if (sy1 <= sy0 + EPS) continue;
        const bandShare = (sy1 - sy0) / rh;
        const midY = (sy0 + sy1) * 0.5;

        let cutX = fullHeightCut;
        for (let a = 0; a < active.length; a++) {
          const oc = active[a];
          if (oc.top < midY && oc.bottom > midY) {
            let edge = oc.left;
            if (cornerR > 0) {
              const fromTop = midY - oc.top;
              const fromBot = oc.bottom - midY;
              const nearEdge = Math.min(fromTop, fromBot);
              if (nearEdge < cornerR) {
                const dy = cornerR - nearEdge;
                edge += cornerR - Math.sqrt(Math.max(0, cornerR * cornerR - dy * dy));
              }
            }
            if (edge < cutX) cutX = edge;
          }
        }
        if (cutX <= gx0 + EPS) continue;
        if (cutX >= gx1 - EPS) {
          shown +=
            bandShare *
            (glyph.grid[rowBase] + glyph.grid[rowBase + 1] + glyph.grid[rowBase + 2] + glyph.grid[rowBase + 3]);
          continue;
        }
        for (let col = 0; col < 4; col++) {
          const cx0 = gx0 + col * cw;
          const fracX = Math.max(0, Math.min(1, (cutX - cx0) / cw));
          if (fracX <= 0) break;
          shown += bandShare * glyph.grid[rowBase + col] * fracX;
        }
      }
    }

    return Math.min(1, shown);
  }

  /**
   * Measure a row's raw total glyph credit and prefix-chained credit.
   * For monotonic right-edge occlusion, prefixCredit === totalCredit.
   * When the beginning of a title is obscured, scattered tail characters decay smoothly.
   */
  function measureRow(
    card: ScorerCard,
    box: ScorerBox,
    glyphs: readonly GlyphProfile[],
    frontBoxes: readonly { card: ScorerCard; box: ScorerBox }[],
  ) {
    let total = 0;
    let prefix = 0;
    let run = 1;
    const floor = cfg.prefixRetentionFloor;
    const slope = 1 - floor;

    for (let i = 0; i < glyphs.length; i++) {
      const exposed = glyphExposedFraction(card, box, glyphs[i], frontBoxes);
      const credit = glyphCredit(1 - exposed);
      total += credit;
      prefix += credit * run;
      run *= floor + slope * credit;
    }
    return { total, prefix, count: glyphs.length };
  }

  /** Smooth, prefix-aware concave title score (no 0->1 discontinuity). */
  function scoreTitleRow(total: number, prefix: number, count: number): number {
    if (count === 0) return 100;
    const effective = cfg.prefixBlend * prefix + (1 - cfg.prefixBlend) * total;
    const frac = Math.max(0, Math.min(1, effective / count));
    return 100 * (0.70 * Math.sqrt(frac) + 0.30 * frac) + cfg.startWeight * Math.log1p(prefix);
  }

  /** Modest time score with explicit smooth complete-time bonus. */
  function scoreTimeRow(total: number, count: number): number {
    if (count === 0) return 0;
    const frac = Math.max(0, Math.min(1, total / count));
    const base = cfg.timeWeight * (0.25 * Math.sqrt(frac) + 0.75 * frac);
    const tail = Math.max(0, (frac - 0.92) / 0.08);
    return base + cfg.completeTimeBonus * tail * tail;
  }

  /** Maximal simultaneous vertical cliques (indices into cards). */
  function maximalCliques(cards: readonly ScorerCard[]): number[][] {
    const ys = [...new Set(cards.map(c => c.top))].sort((a, b) => a - b);
    const all = ys.map(y =>
      cards.flatMap((c, i) => (c.top <= y && y < c.bottom ? [i] : [])),
    );
    return all.filter(
      (g, i) =>
        g.length > 1 &&
        !all.some(
          (other, j) =>
            (other.length > g.length || (other.length === g.length && j < i)) &&
            g.every(idx => other.includes(idx)),
        ),
    );
  }

  /**
   * Compute pairwise header-overlap pressure ∈ [0, 1] for each adjacent pair in each clique.
   * Unlike a single clique-wide max pressure (which falsely pushes a non-conflicting late card
   * like "Review interview notes" far right because two earlier cards collided), pairwise pressure
   * gives non-conflicting gaps normal `indent` (14px) and splits remaining width equally among
   * genuinely header-conflicting gaps + the frontmost card.
   */
  function pairHeaderPressure(
    cardA: ScorerCard,
    cardB: ScorerCard,
    titleGlyphsA: readonly GlyphProfile[],
    timeGlyphsA: readonly GlyphProfile[],
  ): number {
    const shadow = cfg.shadow;
    let p = 0;
    for (const row of [titleGlyphsA, cardA.showTime ? timeGlyphsA : []]) {
      if (!row.length) continue;
      let loss = 0;
      let cnt = 0;
      for (const g of row) {
        const y0 = cardA.top + g.top;
        const y1 = cardA.top + g.bottom;
        if (y1 <= y0 || y1 > cardA.bottom + EPS) continue;
        const covered = Math.max(0, Math.min(y1, cardB.bottom + shadow) - Math.max(y0, cardB.top - shadow));
        loss += 1 - glyphCredit(covered / (y1 - y0));
        cnt++;
      }
      if (cnt > 0) p = Math.max(p, Math.min(1, (2 * loss) / cnt));
    }
    return p;
  }

  function cliqueTargets(
    cards: readonly ScorerCard[],
    boxes: readonly ScorerBox[],
    titleGlyphs: readonly (readonly GlyphProfile[])[],
    timeGlyphs: readonly (readonly GlyphProfile[])[],
    width: number,
  ) {
    const cliques = maximalCliques(cards);

    return cliques.map(group => {
      const lanes = group.slice().sort((a, b) => boxes[a].order - boxes[b].order || boxes[a].left - boxes[b].left);
      const k = lanes.length;
      const effIndent = Math.min(cfg.indent, Math.max(0, width - Math.min(20, width / k)) / Math.max(1, k - 1));

      // Cumulative pairwise pressure for each adjacent slot m -> m+1:
      // if lanes[m+1] collides with ANY earlier card lanes[a] (a <= m) whose pressure was not
      // already absorbed by earlier steps (a..m-1), this step must carry the remaining pressure.
      const pairP: number[] = [];
      const prefixP: number[] = [0];
      let sumP = 0;
      for (let m = 0; m < k - 1; m++) {
        const b = lanes[m + 1];
        let need = 0;
        for (let aIdx = 0; aIdx <= m; aIdx++) {
          const a = lanes[aIdx];
          const raw = pairHeaderPressure(cards[a], cards[b], titleGlyphs[a], timeGlyphs[a]);
          const already = prefixP[m] - prefixP[aIdx];
          const rem = Math.max(0, raw - already);
          if (rem > need) need = rem;
        }
        pairP.push(need);
        sumP += need;
        prefixP.push(sumP);
      }

      // Reserve effIndent for every non-conflicting share (1 - p_m), split remaining width across
      // conflicting shares (p_m) + the frontmost card (weight 1).
      const wideSlots = 1 + sumP;
      const tightReserve = (k - 1 - sumP) * effIndent;
      const wideShare = Math.max(effIndent, (width - tightReserve) / wideSlots);
      const steps = pairP.map(p => effIndent + (wideShare - effIndent) * p);
      return { lanes, steps, pairP };
    });
  }

  /**
   * Evaluate a complete layout (cards + boxes in a day of pixel width `width`).
   * Returns separate readability, physical row credits, arrangement metrics, and combined value.
   */
  function score(cards: readonly ScorerCard[], boxes: readonly ScorerBox[], width: number): ScoreReport {
    const n = cards.length;
    if (n === 0) {
      return {
        rows: [],
        readability: 0,
        titleReadability: 0,
        arrangement: { shapeError: 0, distinctLefts: 0, extraEdgesPerCard: 0, deadLeft: 0, irregularity: 0, maxLeft: 0 },
        value: 0,
      };
    }

    const titleGlyphs = cards.map(c => layoutRow(c.title, 0));
    const timeGlyphs = cards.map(c => (c.showTime ? layoutRow(c.time, 1) : []));

    const rows: CardRowMeasurement[] = [];
    let readSum = 0;
    let titleReadSum = 0;

    for (let i = 0; i < n; i++) {
      const card = cards[i];
      const box = boxes[i];
      const fronts: { card: ScorerCard; box: ScorerBox }[] = [];
      for (let j = 0; j < n; j++) {
        if (j === i) continue;
        if (boxes[j].order <= box.order) continue;
        if (cards[j].top >= card.bottom + cfg.shadow || cards[j].bottom <= card.top - cfg.shadow) continue;
        if (boxes[j].right <= box.left || boxes[j].left >= box.right) continue;
        fronts.push({ card: cards[j], box: boxes[j] });
      }

      const t = measureRow(card, box, titleGlyphs[i], fronts);
      const m = card.showTime ? measureRow(card, box, timeGlyphs[i], fronts) : { total: 0, prefix: 0, count: 0 };
      const titleScore = scoreTitleRow(t.total, t.prefix, t.count);
      const timeScore = card.showTime ? scoreTimeRow(m.total, m.count) : 0;
      titleReadSum += titleScore;
      readSum += titleScore + timeScore;

      rows.push({
        title: t.total,
        titlePrefix: t.prefix,
        titleTotal: t.count,
        time: m.total,
        timeTotal: m.count,
        titleScore,
        timeScore,
      });
    }

    const readability = readSum / n;
    const titleReadability = titleReadSum / n;

    // Separate arrangement layer
    const targets = cliqueTargets(cards, boxes, titleGlyphs, timeGlyphs, width);
    let shapeError = 0;
    let maxCliqueSize = 1;
    for (const { lanes, steps } of targets) {
      if (lanes.length > maxCliqueSize) maxCliqueSize = lanes.length;
      shapeError += (boxes[lanes[0]].left / width) ** 2;
      let accDesired = 0;
      for (let k = 0; k < lanes.length; k++) {
        const wide = (k + 1 < lanes.length ? boxes[lanes[k + 1]].left : width) - boxes[lanes[k]].left;
        const desired = k < steps.length ? steps[k] : Math.max(0, width - accDesired);
        accDesired += desired;
        shapeError += ((wide - desired) / width) ** 2;
      }
    }
    shapeError /= Math.max(1, targets.length);

    const uniqueLefts = [...new Set(boxes.map(b => Math.round(b.left * 2) / 2))].sort((a, b) => a - b);
    const distinctLefts = uniqueLefts.length;
    const extraEdgesPerCard = Math.max(0, distinctLefts - maxCliqueSize) / n;

    // A cluster that reuses exactly `maxCliqueSize` clean rails (e.g. 2 alternating rails on a long
    // 2-concurrency chain) achieves an ideal equal-column arrangement even when individual pairs alternate z-order.
    if (distinctLefts === maxCliqueSize && maxCliqueSize >= 2 && uniqueLefts[0] <= 0.5) {
      let equalRailErr = 0;
      for (let t = 0; t < distinctLefts; t++) {
        equalRailErr += ((uniqueLefts[t] - (t / distinctLefts) * width) / width) ** 2;
      }
      equalRailErr /= distinctLefts;
      if (equalRailErr < shapeError) shapeError = equalRailErr;
    }

    const steps = uniqueLefts.slice(1).map((x, idx) => x - uniqueLefts[idx]);
    const meanStep = steps.length ? steps.reduce((a, b) => a + b, 0) / steps.length : 0;
    const irregularity = steps.length
      ? Math.sqrt(steps.reduce((acc, s) => acc + (s - meanStep) ** 2, 0) / steps.length)
      : 0;
    const maxLeft = uniqueLefts.at(-1) ?? 0;

    // Dead-left-whitespace: fraction of each card's height with NO overlapping card behind/left of it,
    // weighted by its left offset fraction. Penalizes floating a solo-tailed card far right!
    let deadLeftSum = 0;
    for (let i = 0; i < n; i++) {
      const ci = cards[i];
      const bi = boxes[i];
      const h = ci.bottom - ci.top;
      if (h <= EPS || bi.left <= EPS) continue;
      const spans: [number, number][] = [];
      for (let j = 0; j < n; j++) {
        if (j === i) continue;
        if (boxes[j].order >= bi.order || boxes[j].left >= bi.left - EPS) continue;
        const y0 = Math.max(ci.top, cards[j].top);
        const y1 = Math.min(ci.bottom, cards[j].bottom);
        if (y1 > y0) spans.push([y0, y1]);
      }
      let backed = 0;
      if (spans.length) {
        spans.sort((a, b) => a[0] - b[0]);
        let curS = spans[0][0];
        let curE = spans[0][1];
        for (let s = 1; s < spans.length; s++) {
          if (spans[s][0] <= curE) {
            if (spans[s][1] > curE) curE = spans[s][1];
          } else {
            backed += curE - curS;
            curS = spans[s][0];
            curE = spans[s][1];
          }
        }
        backed += curE - curS;
      }
      const unbackedFrac = Math.max(0, 1 - backed / h);
      deadLeftSum += unbackedFrac * (Math.max(0, bi.left - cfg.indent) / width);
    }
    const deadLeft = deadLeftSum / n;

    const value =
      readability -
      cfg.shapeWeight * shapeError -
      cfg.edgeReuseWeight * extraEdgesPerCard -
      1.2 * deadLeft;

    return {
      rows,
      readability,
      titleReadability,
      arrangement: { shapeError, distinctLefts, extraEdgesPerCard, deadLeft, irregularity, maxLeft },
      value,
    };
  }

  /**
   * Close-call comparator separating endpoint readability from arrangement:
   * returns > 0 if `a` is preferred over `b`, < 0 if `b` is preferred, 0 if tied.
   * When both total readability AND title readability per card are within `closeCallPerCard`,
   * arrangement decides (preferring ideal shape — equal lanes OR tight indent depending on overlap —
   * then fewer distinct left edges, then smaller dead-left whitespace, then smaller maxLeft).
   */
  function compare(a: ScoreReport, b: ScoreReport, closeCallPerCard = cfg.closeCallPerCard): number {
    const readDiff = a.readability - b.readability;
    const titleDiff = a.titleReadability - b.titleReadability;
    if (Math.abs(readDiff) > closeCallPerCard || Math.abs(titleDiff) > closeCallPerCard) {
      return Math.abs(readDiff) > EPS ? readDiff : titleDiff;
    }
    const arrA =
      cfg.shapeWeight * a.arrangement.shapeError +
      cfg.edgeReuseWeight * a.arrangement.extraEdgesPerCard +
      1.2 * a.arrangement.deadLeft;
    const arrB =
      cfg.shapeWeight * b.arrangement.shapeError +
      cfg.edgeReuseWeight * b.arrangement.extraEdgesPerCard +
      1.2 * b.arrangement.deadLeft;
    const arrDiff = arrB - arrA;
    if (Math.abs(arrDiff) > 1e-4) return arrDiff;
    const edgeDiff = b.arrangement.distinctLefts - a.arrangement.distinctLefts;
    if (edgeDiff !== 0) return edgeDiff;
    const maxDiff = b.arrangement.maxLeft - a.arrangement.maxLeft;
    if (Math.abs(maxDiff) > 0.25) return maxDiff;
    return readDiff;
  }

  return {
    config: cfg,
    layoutRow,
    scoreTitleRow,
    scoreTimeRow,
    score,
    compare,
  };
}
