/**
 * Weekly Timetable Overlap Layout Engine.
 *
 * Pure, self-contained TypeScript with zero DOM or Canvas dependencies.
 * Computes horizontal insets and paint order for overlapping day blocks using
 * one unified rectangular glyph-visibility evaluator.
 */

export type OverlapCard = { id: string };

export type CardGeometry = {
  top: number;
  bottom: number;
  title: string;
  time: string;
  showTime: boolean;
  titleOffset?: number;
  timeOffset?: number;
};

export type BlockPlacement = {
  /** Fraction of the usable day track width from the left edge (0..1). */
  startInset: number;
  /** Fraction of the usable day track width from the right edge (0..1). */
  endInset: number;
  /** Paint/stacking order (0 = backmost). */
  order: number;
};

export type CardStyleMetrics = {
  paddingLeft: number;
  paddingRight: number;
  shadow: number;
  borderRadius: number;
  titleFontSize: number;
  titleBaseline: number;
  timeFontSize: number;
  timeBaseline: number;
  minGripHeight: number;
  gripHeight: number;
};

export type OverlapLayoutConfig = Partial<CardStyleMetrics> & {
  indent?: number;
  minCard?: number;
  bodyGap?: number;
  gripExtra?: number;
  completeTimeBonus?: number;
  /** Maximum number of solved overlap clusters to keep in the LRU cache (0 disables cluster caching). */
  clusterCacheSize?: number;
};

/** Matches Dawkly's `.time-block` styles in `src/style.css`. */
export const DAWKLY_CARD_STYLE: CardStyleMetrics = {
  paddingLeft: 7, paddingRight: 5, shadow: 0.85, borderRadius: 5,
  titleFontSize: 12, titleBaseline: 15, timeFontSize: 10, timeBaseline: 28,
  minGripHeight: 18, gripHeight: 6,
};

/** Matches the review/benchmark fixture styling (`14px` bold / `11px` regular). */
export const FIXTURE_CARD_STYLE: CardStyleMetrics = {
  paddingLeft: 9, paddingRight: 6, shadow: 0.85, borderRadius: 4,
  titleFontSize: 14, titleBaseline: 20, timeFontSize: 11, timeBaseline: 36,
  minGripHeight: 18, gripHeight: 6,
};

const START_WEIGHT = 5, PREFIX_BLEND = 0.75, PREFIX_FLOOR = 0.35, TIME_WEIGHT = 35;
const SHAPE_WEIGHT = 6, EDGE_REUSE_WEIGHT = 3.0, DEAD_LEFT_WEIGHT = 3.0;
const ENCLOSED_CLIP_WEIGHT = 220, EXPOSED_BODY_WEIGHT = 240, CLOSE_CALL = 1.1;
const LN10 = Math.LN10, EPS = 1e-6;

// Calibrated Segoe UI / system-ui ASCII 32..126 metrics at 14px bold & 11px regular:
// [advance, ascent, descent, inkLeft, inkRight]
const FONT_TABLES: readonly (readonly (readonly number[])[])[] = [
  [
    [3.862,0,0,0,0],[4.58,10,0,0,4],[6.904,10,-7,-1,6],[8.292,10,-1,1,9],[8.053,11,1,0,8],[12.141,10,0,0,12],[11.895,10,0,0,12],[4.102,10,-7,0,4],[5.168,10,2,0,6],[5.168,10,2,1,5],
    [6.371,10,-5,0,7],[9.898,8,-1,-1,9],[3.794,1,2,1,4],[5.66,4,-2,0,6],[3.794,2,0,0,4],[6.207,10,1,1,7],[8.053,10,0,0,8],[8.053,10,0,-1,7],[8.053,10,0,0,8],[8.053,10,0,0,8],
    [8.053,10,0,1,8],[8.053,10,0,0,8],[8.053,10,0,0,8],[8.053,10,0,0,8],[8.053,10,0,0,8],[8.053,10,0,0,8],[3.794,7,0,0,4],[3.794,7,2,1,4],[9.898,7,0,-1,9],[9.898,6,-2,-1,9],
    [9.898,7,0,-1,9],[6.132,10,0,0,7],[13.357,10,0,0,13],[9.844,10,0,1,11],[8.976,10,0,0,9],[8.736,10,0,0,9],[10.322,10,0,0,11],[7.451,10,0,0,8],[7.28,10,0,0,8],[9.953,10,0,0,10],
    [10.726,10,0,0,10],[4.437,10,0,0,4],[6.234,10,0,1,6],[9.085,10,0,0,10],[7.157,10,0,0,8],[13.398,10,0,0,13],[11.061,10,0,0,11],[10.616,10,0,0,11],[8.6,10,0,0,9],[10.616,10,1,0,12],
    [9.14,10,0,0,10],[7.848,10,0,0,8],[8.203,10,0,1,9],[10.124,10,0,0,10],[9.338,10,0,1,10],[14.068,10,0,1,15],[9.174,10,0,1,10],[8.497,10,0,1,9],[8.497,10,0,0,9],[5.168,10,2,-1,6],
    [6.104,10,1,1,7],[5.168,10,2,0,5],[9.898,10,-4,-1,9],[5.811,-1,2,1,7],[4.396,10,-8,0,5],[7.533,7,0,0,8],[8.682,10,0,0,9],[6.72,7,0,0,7],[8.668,10,0,0,9],[7.574,7,0,0,8],
    [5.366,10,0,0,6],[8.668,7,3,0,9],[8.429,10,0,0,8],[3.979,10,0,0,4],[3.979,10,3,2,4],[7.827,10,0,0,9],[3.979,10,0,0,4],[12.824,7,0,0,13],[8.47,7,0,0,9],[8.559,7,0,0,9],
    [8.682,7,3,0,9],[8.668,7,3,0,9],[5.571,7,0,0,6],[6.159,7,0,0,7],[5.448,9,0,0,6],[8.47,7,0,0,8],[7.588,7,0,1,8],[11.163,7,0,1,12],[7.731,7,0,1,8],[7.533,7,3,1,8],
    [6.706,7,0,1,7],[5.168,10,2,0,5],[4.566,11,3,-1,4],[5.168,10,2,0,5],[9.898,5,-3,-1,9],
  ],
  [
    [3.013,0,0,0,0],[3.126,8,0,0,3],[4.313,8,-6,0,4],[6.499,8,-1,1,7],[5.93,9,1,0,6],[9.002,8,0,0,9],[8.803,8,0,0,9],[2.53,8,-6,0,2],[3.319,8,2,0,4],[3.319,8,2,1,3],
    [4.587,8,-4,0,5],[7.525,6,-1,0,7],[2.385,1,2,1,2],[4.399,3,-2,0,4],[2.385,2,0,0,3],[4.286,8,1,1,5],[5.93,8,0,0,6],[5.93,8,0,0,5],[5.93,8,0,0,6],[5.93,8,0,0,6],
    [5.93,8,0,1,6],[5.93,8,0,0,6],[5.93,8,0,0,6],[5.93,8,0,0,6],[5.93,8,0,0,6],[5.93,8,0,0,6],[2.385,6,0,0,3],[2.385,6,2,1,3],[7.525,6,-1,-1,7],[7.525,5,-2,0,7],
    [7.525,6,-1,-1,7],[4.931,8,0,0,5],[10.506,8,1,0,10],[7.095,8,0,1,8],[6.306,8,0,0,7],[6.811,8,0,0,7],[7.713,8,0,0,8],[5.564,8,0,0,6],[5.371,8,0,0,6],[7.546,8,0,0,8],
    [7.81,8,0,0,8],[2.927,8,0,0,3],[3.926,8,0,1,4],[6.381,8,0,0,7],[5.178,8,0,0,6],[9.877,8,0,0,10],[8.229,8,0,0,8],[8.293,8,0,0,9],[6.161,8,0,0,7],[8.293,8,1,0,9],
    [6.58,8,0,0,7],[5.844,8,0,0,6],[5.763,8,0,1,6],[7.557,8,0,0,7],[6.832,8,0,1,8],[10.275,8,0,1,11],[6.488,8,0,1,7],[6.08,8,0,1,7],[6.273,8,0,1,7],[3.319,8,2,0,4],
    [4.168,8,1,1,5],[3.319,8,2,0,3],[7.525,8,-3,0,7],[4.565,-1,2,1,5],[2.949,9,-7,0,3],[5.597,6,0,0,6],[6.467,8,0,0,7],[5.081,6,0,0,5],[6.478,8,0,0,6],[5.752,6,0,0,6],
    [3.443,8,0,0,4],[6.478,6,2,0,6],[6.225,8,0,0,6],[2.664,8,0,0,3],[2.664,8,2,2,3],[5.468,8,0,0,6],[2.664,8,0,0,2],[9.475,6,0,0,9],[6.225,6,0,0,6],[6.445,6,0,0,7],
    [6.467,6,2,0,7],[6.478,6,2,0,6],[3.824,6,0,0,5],[4.667,6,0,0,5],[3.728,8,0,1,4],[6.225,6,0,0,6],[5.269,6,0,1,6],[7.949,6,0,1,9],[5.049,6,0,1,6],[5.323,6,2,1,6],
    [4.974,6,0,1,6],[3.319,8,2,0,4],[2.632,8,2,0,2],[3.319,8,2,0,4],[7.525,4,-2,0,7],
  ],
];

const LATIN_MAP: Record<string, string> = {
  đ: 'd', Đ: 'D', ł: 'l', Ł: 'L', ø: 'o', Ø: 'O', ß: 's', æ: 'a', Æ: 'A', œ: 'o', Œ: 'O', þ: 'p', Þ: 'P',
};

const segmenter = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
const clamp = (v: number, lo: number, hi: number) => (v < lo ? lo : v > hi ? hi : v);
const overlapsY = (a: { top: number; bottom: number }, b: { top: number; bottom: number }) => a.top < b.bottom && b.top < a.bottom;
const glyphCredit = (covered: number) => {
  const t = 2 * clamp(covered, 0, 1);
  const t2 = t * t;
  return Math.exp(-LN10 * t2 * t2);
};

type GlyphBox = { left: number; right: number; top: number; bottom: number };
type TextRow = { glyphs: GlyphBox[]; minTop: number; maxRight: number; maxBottom: number };
type PrepCard = {
  id: string; origIndex: number; top: number; bottom: number;
  title: string; time: string; titleOffset: number; timeOffset: number;
  titleRow: TextRow | null; timeRow: TextRow | null;
};
type RowSpec = {
  cardIdx: number; isTime: boolean; data: TextRow; originY: number;
  fullBlockers: number[]; partBlockers: number[];
  blockers: { j: number; loss: number }[];
};
type OrderModel = {
  n: number; width: number; cap: number; order: number[]; rank: Int32Array;
  backs: number[][]; fronts: number[][]; backGaps: number[][]; frontGaps: number[][];
  maxClique: number; cliques: { lanes: number[]; steps: number[] }[];
  unbacked: Float64Array; rows: RowSpec[]; minX: Float64Array; preferred: Float64Array;
  bodyFront: Int32Array; bodyWeight: number; enclosedPenalty: number;
};
type EvalState = { x: Float64Array; value: number; read: number; arr: number; complete: boolean };

/**
 * Create a reusable overlap layout placer with bounded text and cluster caches.
 * Defaults to `DAWKLY_CARD_STYLE`; pass `FIXTURE_CARD_STYLE` for fixture benchmarks.
 */
export function createOverlapPlacer(config: OverlapLayoutConfig = {}) {
  const cfg = {
    ...DAWKLY_CARD_STYLE,
    indent: 14,
    minCard: 20,
    bodyGap: 8.1,
    gripExtra: 4.1,
    completeTimeBonus: 2.0,
    clusterCacheSize: 256,
    ...config,
  };
  const scales = [cfg.titleFontSize / 14, cfg.timeFontSize / 11] as const;
  const baselines = [cfg.titleBaseline, cfg.timeBaseline] as const;
  const capH = 10 * scales[0];
  const rowCache = new Map<string, TextRow | null>();
  const clusterCache = new Map<string, readonly BlockPlacement[]>();

  // Reusable buffers for scoring and placement hints.
  let edgeBuf = new Float64Array(16);
  let roundBuf = new Float64Array(16);
  let matBuf = new Float64Array(64);

  const scoreTitle = (tot: number, pref: number, n: number) => {
    if (!n) return 100;
    const f = clamp((PREFIX_BLEND * pref + (1 - PREFIX_BLEND) * tot) / n, 0, 1);
    return 100 * (0.70 * Math.sqrt(f) + 0.30 * f) + START_WEIGHT * Math.log1p(pref);
  };
  const scoreTime = (tot: number, n: number) => {
    if (!n) return 0;
    const f = clamp(tot / n, 0, 1), tail = Math.max(0, (f - 0.92) / 0.08);
    return TIME_WEIGHT * (0.25 * Math.sqrt(f) + 0.75 * f) + cfg.completeTimeBonus * tail * tail;
  };
  const clipFrac = (c: PrepCard) => c.titleRow ? clamp((c.top + c.titleOffset + cfg.titleBaseline - c.bottom) / capH, 0, 1) : 0;

  function getCachedRow(text: string, type: 0 | 1): TextRow | null {
    const key = `${type}|${text}`;
    const hit = rowCache.get(key);
    if (hit !== undefined) return hit;

    const table = FONT_TABLES[type], sc = scales[type], base = baselines[type];
    const glyphs: GlyphBox[] = [];
    let adv = 0, minTop = Infinity, maxRight = 0, maxBottom = -Infinity;

    for (const { segment } of segmenter.segment(text)) {
      const stripped = segment.normalize('NFD').replace(/\p{Mark}/gu, '');
      const mapped = LATIN_MAP[stripped] ?? stripped;
      const entry = table[mapped.charCodeAt(0) - 32];
      let w: number, asc: number, desc: number, inkL: number, inkR: number;
      if (entry) {
        [w, asc, desc, inkL, inkR] = entry;
        if (segment !== stripped) asc = Math.max(asc, type ? 9 : 11);
      } else if (mapped === '–' || mapped === '—') {
        w = inkR = type ? 5.5 : 7; asc = 5; desc = inkL = 0;
      } else {
        w = inkR = type ? 11 : 14; asc = type ? 9 : 12; desc = type ? 2 : 3; inkL = 0;
      }
      if (segment.trim()) {
        const top = base - asc * sc, right = cfg.paddingLeft + (adv + inkR) * sc, bottom = base + desc * sc;
        if (top < minTop) minTop = top;
        if (right > maxRight) maxRight = right;
        if (bottom > maxBottom) maxBottom = bottom;
        glyphs.push({ left: cfg.paddingLeft + (adv - inkL) * sc, right, top, bottom });
      }
      adv += w;
    }

    const row = glyphs.length ? { glyphs, minTop, maxRight, maxBottom } : null;
    if (rowCache.size > 1024) rowCache.clear();
    rowCache.set(key, row);
    return row;
  }

  function rowOcclusion(card: PrepCard, row: TextRow | null, originY: number, front: PrepCard) {
    if (!row) return { loss: 0, share: 0 };
    const sh = cfg.shadow, fTop = front.top - sh, fBot = front.bottom + sh;
    let loss = 0, share = 0, cnt = 0;
    for (let i = 0; i < row.glyphs.length; i++) {
      const g = row.glyphs[i];
      const y1 = Math.min(originY + g.bottom, card.bottom);
      const y0 = originY + g.top < y1 - EPS ? originY + g.top : card.top;
      if (y1 <= y0 + EPS) continue;
      const frac = Math.max(0, Math.min(y1, fBot) - Math.max(y0, fTop)) / (y1 - y0);
      loss += 1 - glyphCredit(frac); share += frac; cnt++;
    }
    return cnt ? { loss: loss / cnt, share: share / cnt } : { loss: 0, share: 0 };
  }

  function packDAG(
    n: number, order: number[], backs: number[][],
    gapAt: (i: number, k: number, bk: number) => number,
    limits?: Float64Array,
  ): Float64Array | null {
    const x = new Float64Array(n);
    for (let p = 0; p < n; p++) {
      const i = order[p], bList = backs[i];
      let v = 0;
      for (let k = 0; k < bList.length; k++) {
        const bk = bList[k], c = x[bk] + gapAt(i, k, bk);
        if (c > v) v = c;
      }
      if (limits && v > limits[i] + EPS) return null;
      x[i] = v;
    }
    return x;
  }

  function blendToCap(x: Float64Array, minX: Float64Array, cap: number): Float64Array {
    let blend = 1;
    for (let i = 0; i < x.length; i++) if (x[i] > cap) blend = Math.min(blend, (cap - minX[i]) / Math.max(EPS, x[i] - minX[i]));
    if (blend < 1) for (let i = 0; i < x.length; i++) x[i] = minX[i] + blend * (x[i] - minX[i]);
    return x;
  }

  function projectInto(m: OrderModel, x: Float64Array, out: Float64Array, i: number, wanted: number): boolean {
    if (!m.backs[i].length) return false;
    const edge = clamp(wanted, 0, m.cap);
    if (Math.abs(edge - x[i]) < 0.25) return false;
    out.set(x); out[i] = edge;
    const ri = m.rank[i];
    if (edge > x[i]) {
      for (let p = ri + 1; p < m.n; p++) {
        const j = m.order[p], bList = m.backs[j], bGaps = m.backGaps[j];
        for (let k = 0; k < bList.length; k++) { const req = out[bList[k]] + bGaps[k]; if (req > out[j]) out[j] = req; }
      }
    } else {
      for (let p = ri - 1; p >= 0; p--) {
        const j = m.order[p], fList = m.fronts[j], fGaps = m.frontGaps[j];
        for (let k = 0; k < fList.length; k++) { const req = out[fList[k]] - fGaps[k]; if (req < out[j]) out[j] = req; }
      }
    }
    for (let j = 0; j < m.n; j++) if (out[j] < -EPS || out[j] > m.cap + EPS) return false;
    return true;
  }

  function preferState(a: EvalState, b: EvalState): boolean {
    if (Math.abs(a.read - b.read) > CLOSE_CALL) return a.value > b.value + EPS;
    if (Math.abs(b.arr - a.arr) > Math.max(1e-4, Math.abs(b.read - a.read) * 0.25)) return a.arr < b.arr;
    return a.value > b.value + EPS;
  }

  function evaluate(cards: readonly PrepCard[], m: OrderModel, x: Float64Array): EvalState {
    const { n, width: W } = m, sh = cfg.shadow, clipR = W - cfg.paddingRight, slope = 1 - PREFIX_FLOOR;
    if (roundBuf.length < n) roundBuf = new Float64Array(n);
    if (edgeBuf.length < 2 * n + 2) edgeBuf = new Float64Array(2 * n + 2);

    let readSum = 0, complete = true;
    for (let ri = 0; ri < m.rows.length; ri++) {
      const row = m.rows[ri], card = cards[row.cardIdx], xi = x[row.cardIdx], glyphs = row.data.glyphs, len = glyphs.length;
      const fullB = row.fullBlockers, partB = row.partBlockers;

      let fullCut = clipR;
      for (let bi = 0; bi < fullB.length; bi++) {
        const fLeft = x[fullB[bi]] - sh;
        if (fLeft < fullCut) fullCut = fLeft;
      }

      let total = 0, prefix = 0, run = 1;
      if (!partB.length) {
        if (xi + row.data.maxRight <= fullCut + EPS) {
          total = prefix = len;
        } else if (xi + glyphs[0].left < fullCut - EPS) {
          for (let gi = 0; gi < len; gi++) {
            const g = glyphs[gi], gx0 = xi + g.left, gx1 = xi + g.right;
            if (gx0 >= fullCut - EPS) break;
            const cred = fullCut >= gx1 - EPS ? 1 : glyphCredit((gx1 - fullCut) / (gx1 - gx0));
            total += cred; prefix += cred * run; run *= PREFIX_FLOOR + slope * cred;
          }
        }
      } else {
        let minPartLeft = fullCut;
        for (let pi = 0; pi < partB.length; pi++) {
          const fl = x[partB[pi]] - sh;
          if (fl < minPartLeft) minPartLeft = fl;
        }
        if (xi + row.data.maxRight <= minPartLeft + EPS) {
          total = prefix = len;
        } else if (xi + glyphs[0].left < fullCut - EPS) {
          const originY = row.originY, cardTop = card.top, cardBot = card.bottom;
          for (let gi = 0; gi < len; gi++) {
            const g = glyphs[gi], gx0 = xi + g.left, gx1 = xi + g.right, gw = gx1 - gx0;
            if (gx0 >= fullCut - EPS) break;
            if (gx1 <= minPartLeft + EPS) {
              total += 1; prefix += run; continue;
            }
            const gy1 = originY + g.bottom < cardBot ? originY + g.bottom : cardBot;
            const gy0 = originY + g.top < gy1 - EPS ? originY + g.top : cardTop;
            const gh = gy1 - gy0;
            let gCut = fullCut, ec = 2;
            edgeBuf[0] = gy0; edgeBuf[1] = gy1;
            for (let pi = 0; pi < partB.length; pi++) {
              const j = partB[pi], fc = cards[j], fLeft = x[j] - sh;
              if (fLeft >= gx1 || fLeft >= gCut) continue;
              const fTop = fc.top - sh, fBot = fc.bottom + sh;
              if (fTop >= gy1 || fBot <= gy0) continue;
              if (fTop <= gy0 + EPS && fBot >= gy1 - EPS) gCut = fLeft;
              else {
                if (fTop > gy0 + EPS && fTop < gy1 - EPS) edgeBuf[ec++] = fTop;
                if (fBot > gy0 + EPS && fBot < gy1 - EPS) edgeBuf[ec++] = fBot;
              }
            }
            let exposed = 0;
            if (gh > EPS && gw > EPS) {
              if (ec === 2) {
                exposed = gCut >= gx1 - EPS ? 1 : gCut <= gx0 + EPS ? 0 : (gCut - gx0) / gw;
              } else {
                for (let a = 1; a < ec; a++) {
                  const v = edgeBuf[a]; let b = a - 1;
                  while (b >= 0 && edgeBuf[b] > v) { edgeBuf[b + 1] = edgeBuf[b]; b--; }
                  edgeBuf[b + 1] = v;
                }
                for (let e = 1; e < ec; e++) {
                  const sy0 = edgeBuf[e - 1], sy1 = edgeBuf[e];
                  if (sy1 <= sy0 + EPS) continue;
                  const mid = (sy0 + sy1) * 0.5;
                  let cut = gCut;
                  for (let pi = 0; pi < partB.length; pi++) {
                    const j = partB[pi], fc = cards[j];
                    if (fc.top - sh < mid && fc.bottom + sh > mid) { const fl = x[j] - sh; if (fl < cut) cut = fl; }
                  }
                  exposed += ((sy1 - sy0) / gh) * clamp((cut - gx0) / gw, 0, 1);
                }
              }
            }
            const cred = exposed >= 1 - EPS ? 1 : exposed <= EPS ? 0 : glyphCredit(1 - exposed);
            total += cred; prefix += cred * run; run *= PREFIX_FLOOR + slope * cred;
          }
        }
      }

      if (total < len - 1e-4) complete = false;
      readSum += row.isTime ? scoreTime(total, len) : scoreTitle(total, prefix, len);
    }

    let shapeError = 0;
    for (let ci = 0; ci < m.cliques.length; ci++) {
      const { lanes, steps } = m.cliques[ci];
      shapeError += (x[lanes[0]] / W) ** 2;
      let acc = 0;
      for (let k = 0; k < lanes.length; k++) {
        const wide = (k + 1 < lanes.length ? x[lanes[k + 1]] : W) - x[lanes[k]];
        const desired = k < steps.length ? steps[k] : Math.max(0, W - acc);
        acc += desired; shapeError += ((wide - desired) / W) ** 2;
      }
    }
    shapeError /= Math.max(1, m.cliques.length);

    let distinctLefts = 0;
    for (let i = 0; i < n; i++) {
      const r = Math.round(x[i] * 2) * 0.5;
      let dup = false;
      for (let k = 0; k < distinctLefts; k++) if (roundBuf[k] === r) { dup = true; break; }
      if (!dup) {
        let pos = distinctLefts++;
        while (pos > 0 && roundBuf[pos - 1] > r) { roundBuf[pos] = roundBuf[pos - 1]; pos--; }
        roundBuf[pos] = r;
      }
    }
    const extraEdges = Math.max(0, distinctLefts - m.maxClique) / n;
    if (distinctLefts === m.maxClique && m.maxClique >= 2 && roundBuf[0] <= 0.5) {
      let eqErr = 0;
      for (let t = 0; t < distinctLefts; t++) eqErr += ((roundBuf[t] - (t / distinctLefts) * W) / W) ** 2;
      shapeError = Math.min(shapeError, eqErr / distinctLefts);
    }

    let sumExcess = 0, deadSum = 0, bodyDeficit = 0;
    for (let i = 0; i < n; i++) {
      const xi = x[i], excess = xi > cfg.indent ? xi - cfg.indent : 0;
      sumExcess += excess;
      if (m.bodyWeight > 0) {
        const front = m.bodyFront[i], exposed = (front < 0 ? W : x[front]) - xi;
        const deficit = Math.max(0, 1 - exposed / cfg.indent);
        bodyDeficit += deficit * deficit;
      }
      if (m.unbacked[i] > EPS && excess > EPS) deadSum += m.unbacked[i] * (excess / W);
    }

    const read = readSum / n;
    const arr = m.enclosedPenalty + (m.bodyWeight * bodyDeficit + DEAD_LEFT_WEIGHT * deadSum) / n
      + SHAPE_WEIGHT * shapeError + EDGE_REUSE_WEIGHT * extraEdges;
    const value = read - arr - 0.25 * (sumExcess / (n * W));
    return { x, value, read, arr, complete };
  }

  function solveCluster(cards: readonly PrepCard[], W: number): readonly BlockPlacement[] {
    const n = cards.length;
    if (n === 1) return [{ startInset: 0, endInset: 0, order: 0 }];
    if (matBuf.length < n * n) matBuf = new Float64Array(n * n);

    let key = '';
    if (cfg.clusterCacheSize > 0) {
      const baseTop = cards[0].top;
      key = String(Math.round(W));
      for (const c of cards) {
        key += `|${Math.round((c.top - baseTop) * 4)},${Math.round((c.bottom - baseTop) * 4)},${Math.round(c.titleOffset * 4)},${Math.round(c.timeOffset * 4)},${c.title.length}:${c.title},${c.timeRow ? c.time : ''}`;
      }
      const cached = clusterCache.get(key);
      if (cached) {
        clusterCache.delete(key);
        clusterCache.set(key, cached);
        return cached;
      }
    }

    // 1. Overlap graph, pair occlusion stats, maximal cliques, and greedy rails
    const adj = cards.map((a, i) => cards.flatMap((b, j) => (i !== j && overlapsY(a, b) ? [j] : [])));
    const pair = cards.map((back, i) => {
      const m = new Map<number, { titleLoss: number; titleShare: number; timeLoss: number; timeShare: number; pressure: number; gripExtra: number }>();
      const tall = back.bottom - back.top >= cfg.minGripHeight;
      for (const j of adj[i]) {
        const front = cards[j];
        const t = rowOcclusion(back, back.titleRow, back.top + back.titleOffset, front);
        const tm = rowOcclusion(back, back.timeRow, back.top + back.timeOffset, front);
        const hitsGrip = tall && (
          (front.top < back.top + cfg.gripHeight && front.bottom > back.top) ||
          (front.top < back.bottom && front.bottom > back.bottom - cfg.gripHeight)
        );
        m.set(j, {
          titleLoss: t.loss, titleShare: t.share, timeLoss: tm.loss, timeShare: tm.share,
          pressure: Math.min(1, 2 * Math.max(t.loss, tm.loss)), gripExtra: hitsGrip ? cfg.gripExtra : 0,
        });
      }
      return m;
    });
    const rawCliques: number[][] = [];
    let active: number[] = [];
    let firstEnd = Infinity;
    for (const [i, card] of cards.entries()) {
      if (card.bottom <= card.top) continue;
      if (card.top >= firstEnd) {
        // Until a card ends, each new start only enlarges the current clique.
        if (active.length > 1) rawCliques.push(active);
        active = active.filter(j => cards[j].bottom > card.top);
        firstEnd = active.reduce((end, j) => Math.min(end, cards[j].bottom), Infinity);
      }
      active.push(i);
      firstEnd = Math.min(firstEnd, card.bottom);
    }
    if (active.length > 1) rawCliques.push(active);
    const laneEnds: number[] = [];
    const rails = cards.map(c => {
      let l = laneEnds.findIndex(e => e <= c.top);
      if (l < 0) l = laneEnds.length;
      laneEnds[l] = c.bottom;
      return l;
    });
    const railCount = laneEnds.length;

    // 2. Candidate paint orders (allow a taller card to anchor at x=0 when a clipped opener is shorter)
    const ids = Array.from({ length: n }, (_, i) => i);
    const initial = ids.filter(i => cards[i].top === cards[0].top);
    const isInit = new Uint8Array(n);
    for (const i of initial) isInit[i] = 1;
    const vClip = Float64Array.from(cards, clipFrac);
    const rootEligible = initial.slice();
    if (initial.some(i => vClip[i] > 0.35)) {
      for (const j of ids) if (!isInit[j] && initial.some(i => cards[j].bottom > cards[i].bottom)) rootEligible.push(j);
    }

    const orders: number[][] = [], seen = new Set<string>();
    const budget = 28;
    const addOrder = (proposal: number[]) => {
      if (n > 4 && orders.length >= budget) return;
      let ptr = 0;
      const ord = proposal.map(i => (isInit[i] ? initial[ptr++] : i));
      const rank = new Int32Array(n);
      for (let r = 0; r < n; r++) rank[ord[r]] = r;
      if (!rootEligible.some(i => adj[i].every(j => rank[j] >= rank[i]))) return;
      let sig = '';
      for (let i = 0; i < n; i++) for (const j of adj[i]) if (j > i) sig += rank[i] < rank[j] ? '1' : '0';
      if (seen.has(sig)) return;
      seen.add(sig); orders.push(ord);
    };

    addOrder(ids.slice().sort((a, b) => rails[a] - rails[b] || a - b));
    addOrder(ids);
    if (n <= 4) {
      const used = new Uint8Array(n), cur: number[] = [];
      const perm = () => {
        if (cur.length === n) return addOrder(cur);
        for (let i = 0; i < n; i++) {
          if (used[i]) continue;
          used[i] = 1; cur.push(i); perm(); cur.pop(); used[i] = 0;
        }
      };
      perm();
    } else {
      for (let off = 1; off < Math.min(railCount, 4); off++) {
        addOrder(ids.slice().sort((a, b) => ((rails[a] + off) % railCount) - ((rails[b] + off) % railCount) || a - b));
      }
      const peak = Math.max(2, ...rawCliques.map(c => c.length));
      for (const K of new Set([2, Math.min(3, peak), Math.min(4, peak)])) {
        const bands: number[][] = Array.from({ length: K }, () => []);
        for (let i = 0; i < n; i++) {
          let bestT = 0, bestCost = Infinity;
          for (let t = 0; t < K; t++) {
            let body = 0, titleL = 0, timeL = 0;
            for (const p of bands[t]) {
              const rep = pair[p].get(i);
              if (!rep) continue;
              body = 1;
              if (rep.titleLoss > titleL) titleL = rep.titleLoss;
              if (rep.timeLoss > timeL) timeL = rep.timeLoss;
            }
            const cost = titleL * 100 + timeL * 6 + body * 2 + t * 0.01;
            if (cost < bestCost) { bestCost = cost; bestT = t; }
          }
          bands[bestT].push(i);
        }
        for (let rot = 0; rot < K; rot++) addOrder([...bands.slice(rot), ...bands.slice(0, rot)].flat());
      }
      for (let pivot = 1; pivot < n && orders.length < budget; pivot++) {
        addOrder([0, pivot, ...ids.slice(1).filter(i => i !== pivot)]);
        addOrder([0, ...ids.slice(1).filter(i => i !== pivot), pivot]);
        if (cards[pivot].bottom > cards[0].bottom) addOrder([pivot, ...ids.filter(i => i !== pivot)]);
      }
    }

    // 3. Compile order model (pre-splits full vs partial row blockers and precomputes enclosed clip penalty)
    const sh = cfg.shadow, clipR = W - cfg.paddingRight;
    const compileOrder = (order: number[]): OrderModel => {
      const rank = new Int32Array(n);
      for (let r = 0; r < n; r++) rank[order[r]] = r;
      const backs: number[][] = Array.from({ length: n }, () => []);
      const fronts: number[][] = Array.from({ length: n }, () => []);
      for (let i = 0; i < n; i++) for (const j of adj[i]) (rank[j] < rank[i] ? backs[i] : fronts[i]).push(j);

      const depth = new Int32Array(n);
      let maxDepth = 0;
      for (const i of order) {
        for (const j of backs[i]) if (depth[j] + 1 > depth[i]) depth[i] = depth[j] + 1;
        if (depth[i] > maxDepth) maxDepth = depth[i];
      }
      const cap = Math.max(0, W - Math.min(cfg.minCard, W / (maxDepth + 1)));
      const bGap = Math.min(cfg.bodyGap, cap / Math.max(1, maxDepth));
      const capArr = new Float64Array(n).fill(cap);

      let gripScale = 1;
      let minX = packDAG(n, order, backs, (i, _k, bk) => bGap + pair[bk].get(i)!.gripExtra, capArr);
      if (!minX) {
        let lo = 0, hi = 1;
        for (let it = 0; it < 8; it++) {
          const mid = (lo + hi) * 0.5;
          if (packDAG(n, order, backs, (i, _k, bk) => bGap + pair[bk].get(i)!.gripExtra * mid, capArr)) lo = mid; else hi = mid;
        }
        gripScale = lo;
        minX = packDAG(n, order, backs, (i, _k, bk) => bGap + pair[bk].get(i)!.gripExtra * gripScale)!;
      }
      const backGaps = backs.map((bList, i) => bList.map(bk => bGap + pair[bk].get(i)!.gripExtra * gripScale));
      const frontGaps = fronts.map((fList, j) => fList.map(i => backGaps[i][backs[i].indexOf(j)]));

      let maxClique = 1;
      const cliques = rawCliques.map(group => {
        if (group.length > maxClique) maxClique = group.length;
        const lanes = group.slice().sort((a, b) => rank[a] - rank[b]), k = lanes.length;
        const effIndent = Math.min(cfg.indent, Math.max(0, W - Math.min(cfg.minCard, W / k)) / Math.max(1, k - 1));
        const pairP: number[] = [], prefP = [0];
        let sumP = 0;
        for (let m = 0; m < k - 1; m++) {
          let need = 0;
          for (let a = 0; a <= m; a++) {
            const rem = Math.max(0, (pair[lanes[a]].get(lanes[m + 1])?.pressure ?? 0) - (prefP[m] - prefP[a]));
            if (rem > need) need = rem;
          }
          pairP.push(need); sumP += need; prefP.push(sumP);
        }
        const wideShare = Math.max(effIndent, (W - (k - 1 - sumP) * effIndent) / (1 + sumP));
        return { lanes, steps: pairP.map(p => effIndent + (wideShare - effIndent) * p) };
      });

      const unbacked = new Float64Array(n);
      const bodyWeight = cfg.indent > 0 ? EXPOSED_BODY_WEIGHT * clamp(2 - W / (maxClique * cfg.minCard), 0, 1) : 0;
      const bodyFront = new Int32Array(n).fill(-1);
      let buriedSum = 0;

      for (let i = 0; i < n; i++) {
        const ci = cards[i], h = ci.bottom - ci.top, center = (ci.top + ci.bottom) * 0.5;
        let enclosed = false;
        for (const j of fronts[i]) {
          const cj = cards[j];
          if (cj.top <= ci.top + EPS && cj.bottom >= ci.bottom - EPS) enclosed = true;
          if (bodyWeight > 0 && cj.top <= center && center < cj.bottom && (bodyFront[i] === -1 || rank[j] < rank[bodyFront[i]])) {
            bodyFront[i] = j;
          }
        }
        if (enclosed && vClip[i] > EPS) buriedSum += vClip[i] * vClip[i];
        if (h <= EPS) continue;
        if (!backs[i].length) { unbacked[i] = 1; continue; }
        // Back cards already follow start order, so merge their spans in one pass.
        let backed = 0, start = ci.top, end = ci.top;
        for (const j of backs[i]) {
          const from = Math.max(ci.top, cards[j].top);
          const to = Math.min(ci.bottom, cards[j].bottom);
          if (to <= from) continue;
          if (from > end) {
            backed += end - start;
            start = from;
          }
          end = Math.max(end, to);
        }
        backed += end - start;
        unbacked[i] = Math.max(0, 1 - backed / h);
      }

      const rows: RowSpec[] = [];
      for (let i = 0; i < n; i++) {
        const c = cards[i];
        for (const isTime of [false, true]) {
          const data = isTime ? c.timeRow : c.titleRow;
          if (!data) continue;
          const originY = c.top + (isTime ? c.timeOffset : c.titleOffset);
          const rowBot = Math.min(originY + data.maxBottom, c.bottom);
          const rowTop = originY + data.minTop < rowBot - EPS ? originY + data.minTop : c.top;
          const fullBlockers: number[] = [], partBlockers: number[] = [];
          const blockers: { j: number; loss: number }[] = [];
          for (const j of fronts[i]) {
            const p = pair[i].get(j)!;
            if ((isTime ? p.timeShare : p.titleShare) <= EPS) continue;
            blockers.push({ j, loss: isTime ? p.timeLoss : p.titleLoss });
            const fc = cards[j];
            if (fc.top - sh <= rowTop + EPS && fc.bottom + sh >= rowBot - EPS) fullBlockers.push(j);
            else partBlockers.push(j);
          }
          rows.push({ cardIdx: i, isTime, data, originY, fullBlockers, partBlockers, blockers });
        }
      }

      matBuf.fill(0, 0, n * n);
      for (const { lanes, steps } of cliques) {
        for (let m = 0; m < steps.length; m++) {
          const idx = lanes[m + 1] * n + lanes[m];
          if (steps[m] > matBuf[idx]) matBuf[idx] = steps[m];
        }
      }
      const preferred = blendToCap(packDAG(n, order, backs, (i, k, bk) => Math.max(backGaps[i][k], matBuf[i * n + bk]))!, minX, cap);

      return {
        n, width: W, cap, order, rank, backs, fronts, backGaps, frontGaps, maxClique,
        cliques, unbacked, rows, minX, preferred, bodyFront, bodyWeight,
        enclosedPenalty: (ENCLOSED_CLIP_WEIGHT * buriedSum) / n,
      };
    };

    const aimedSeed = (m: OrderModel, tFrac: number, mFrac: number) => {
      const limits = new Float64Array(n).fill(m.cap);
      matBuf.fill(0, 0, n * n);
      for (const row of m.rows) {
        const cnt = Math.ceil(row.data.glyphs.length * (row.isTime ? mFrac : tFrac));
        if (!cnt) continue;
        const edge = row.data.glyphs[cnt - 1].right;
        limits[row.cardIdx] = Math.min(limits[row.cardIdx], clipR - edge);
        for (const b of row.blockers) {
          if (b.loss > 0.035) {
            const idx = b.j * n + row.cardIdx;
            if (edge + sh > matBuf[idx]) matBuf[idx] = edge + sh;
          }
        }
      }
      return packDAG(n, m.order, m.backs, (i, k, bk) => Math.max(m.backGaps[i][k], matBuf[i * n + bk]), limits);
    };

    const finish = (m: OrderModel, x: Float64Array) => {
      const placements: BlockPlacement[] = cards.map((_, i) => ({ startInset: Math.max(0, x[i]) / W, endInset: 0, order: m.rank[i] }));
      if (cfg.clusterCacheSize > 0) {
        if (clusterCache.size >= cfg.clusterCacheSize) {
          const oldest = clusterCache.keys().next().value;
          if (oldest !== undefined) clusterCache.delete(oldest);
        }
        clusterCache.set(key, placements);
      }
      return placements;
    };

    // 4. Seed shortlist, then coordinate-descent polish on top orders
    const shortlist: { m: OrderModel; st: EvalState }[] = [];
    for (let oi = 0; oi < orders.length; oi++) {
      const m = compileOrder(orders[oi]);
      const seeds = [
        m.preferred,
        m.minX,
        blendToCap(packDAG(n, m.order, m.backs, (i, k) => Math.max(m.backGaps[i][k], cfg.indent))!, m.minX, m.cap),
        blendToCap(packDAG(n, m.order, m.backs, (i, k) => Math.max(m.backGaps[i][k], W / Math.max(2, m.maxClique)))!, m.minX, m.cap),
        aimedSeed(m, 1, 1), aimedSeed(m, 0.7, 0.5),
      ];
      let best = evaluate(cards, m, m.preferred);
      for (let si = 1; si < seeds.length; si++) {
        const sx = seeds[si];
        if (!sx) continue;
        const st = evaluate(cards, m, sx);
        if (st.value > best.value + EPS) best = st;
      }
      if (oi < 2 && best.complete && best.arr < 1e-4) return finish(m, best.x);
      shortlist.push({ m, st: best });
    }

    shortlist.sort((a, b) => b.st.value - a.st.value);
    const scratch = new Float64Array(n);
    const bestProjection = new Float64Array(n);
    const steps = [W / 8, W / 24, W / 64];
    const finalists: { m: OrderModel; st: EvalState }[] = [];
    const probes: number[] = [];

    for (let k = 0; k < Math.min(4, shortlist.length); k++) {
      const { m } = shortlist[k];
      let cur = shortlist[k].st;
      finalists.push({ m, st: cur });
      if (cur.complete && cur.arr < 1e-4) continue;

      const byCard: RowSpec[][] = Array.from({ length: n }, () => []);
      const byBlocker: RowSpec[][] = Array.from({ length: n }, () => []);
      for (const row of m.rows) {
        byCard[row.cardIdx].push(row);
        for (const b of row.blockers) if (b.loss > 0.08) byBlocker[b.j].push(row);
      }

      for (let round = 0; round < steps.length; round++) {
        for (let pass = 0; pass < 3; pass++) {
          let improved = false;
          for (let i = 0; i < n; i++) {
            if (!m.backs[i].length) continue;
            const xi = cur.x[i];
            probes.length = 0;
            const pushProbe = (v: number) => {
              const c = clamp(v, 0, m.cap);
              if (Math.abs(c - xi) < 0.25) return;
              for (let p = 0; p < probes.length; p++) if (Math.abs(probes[p] - c) < 0.25) return;
              probes.push(c);
            };
            pushProbe(xi - steps[round]); pushProbe(xi + steps[round]);
            pushProbe(cfg.indent); pushProbe(m.preferred[i]);
            for (const row of byBlocker[i]) {
              const origin = cur.x[row.cardIdx] + sh;
              pushProbe(origin + row.data.maxRight);
              for (const g of row.data.glyphs) if (origin + g.right > xi + 0.25) { pushProbe(origin + g.right); break; }
            }
            for (const row of byCard[i]) {
              let cut = clipR;
              for (const b of row.blockers) if (b.loss > 0.4) cut = Math.min(cut, cur.x[b.j] - sh);
              for (const g of row.data.glyphs) if (cut - g.right < xi - 0.25) { pushProbe(cut - g.right); break; }
            }
            for (let b = 0; b < m.backs[i].length; b++) pushProbe(cur.x[m.backs[i][b]] + m.backGaps[i][b]);
            for (let f = 0; f < m.fronts[i].length; f++) pushProbe(cur.x[m.fronts[i][f]] - m.frontGaps[i][f]);
            if (round === 0 && pass === 0) {
              pushProbe(0);
              for (const row of byCard[i]) pushProbe(clipR - row.data.maxRight);
              for (let j = 0; j < n; j++) if (j !== i) pushProbe(cur.x[j]);
            }

            let bestCand: EvalState | null = null;
            for (let pi = 0; pi < probes.length; pi++) {
              if (!projectInto(m, cur.x, scratch, i, probes[pi])) continue;
              const st = evaluate(cards, m, scratch);
              if (st.value > (bestCand?.value ?? cur.value) + EPS) {
                bestCand = st;
                bestProjection.set(scratch);
              }
            }
            if (bestCand) {
              cur = { ...bestCand, x: bestProjection.slice() };
              improved = true;
            }
          }
          if (!improved) break;
        }
      }
      finalists.push({ m, st: cur });
    }

    let winner = finalists.reduce((a, b) => (b.st.value > a.st.value + EPS ? b : a));
    for (const cand of finalists) if (cand !== winner && preferState(cand.st, winner.st)) winner = cand;
    return finish(winner.m, winner.st.x);
  }

  return function placeBlocks<T extends OverlapCard>(
    cards: readonly T[],
    dayWidth: number,
    labels: (card: T) => CardGeometry,
  ): Map<string, BlockPlacement> {
    const out = new Map<string, BlockPlacement>();
    if (!cards.length || dayWidth <= 0) return out;

    const prepared: PrepCard[] = cards
      .map((card, origIndex) => {
        const l = labels(card), top = l.top, bottom = Math.max(top, l.bottom);
        const titleOffset = l.titleOffset ?? 0, timeOffset = l.timeOffset ?? 0;
        const titleRow = getCachedRow(l.title, 0);
        const rawTime = l.showTime ? getCachedRow(l.time, 1) : null;
        const timeRow = rawTime && top + timeOffset + rawTime.maxBottom <= bottom + EPS ? rawTime : null;
        return { id: card.id, origIndex, top, bottom, title: l.title, time: l.time, titleOffset, timeOffset, titleRow, timeRow };
      })
      .sort((a, b) => a.top - b.top || b.bottom - a.bottom || a.origIndex - b.origIndex);

    let orderBase = 0;
    for (let i = 0, after = 0; i < prepared.length; i = after) {
      let end = prepared[i].bottom;
      for (after = i + 1; after < prepared.length && prepared[after].top < end; after++) {
        if (prepared[after].bottom > end) end = prepared[after].bottom;
      }
      const group = prepared.slice(i, after);
      const placed = solveCluster(group, dayWidth);
      for (let k = 0; k < group.length; k++) {
        out.set(group[k].id, { startInset: placed[k].startInset, endInset: placed[k].endInset, order: orderBase + placed[k].order });
      }
      orderBase += group.length + 1;
    }
    return out;
  };
}
