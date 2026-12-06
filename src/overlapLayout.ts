/**
 * Weekly Timetable Overlap Layout Engine (Track-Cascade v4).
 *
 * Pure, self-contained TypeScript with zero DOM or Canvas dependencies.
 * Computes horizontal insets and stacking order for overlapping day blocks
 * while keeping title/time readability, alignment, and move/resize grip exposure high.
 */

export type OverlapCard = { id: string };

export type CardGeometry = {
  top: number;
  bottom: number;
  title: string;
  time: string;
  showTime: boolean;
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
const SHAPE_WEIGHT = 6, EDGE_REUSE_WEIGHT = 3.0, DEAD_LEFT_WEIGHT = 1.2, CLOSE_CALL = 1.1;
const EPS = 1e-6;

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

// Rank-1 separable 4x4 glyph ink-density profiles: { v: 4 vertical bands, h: 4 horizontal columns }
type InkProfile = { readonly v: readonly [number, number, number, number]; readonly h: readonly [number, number, number, number] };
const PROF_UNIFORM: InkProfile = { v: [0.25, 0.25, 0.25, 0.25], h: [0.25, 0.25, 0.25, 0.25] };
const PROF_COLON: InkProfile = { v: [0.48, 0.02, 0.02, 0.48], h: [0.15, 0.35, 0.35, 0.15] };
const PROF_ROUND: InkProfile = { v: [0.26, 0.23, 0.23, 0.28], h: [0.33, 0.17, 0.17, 0.33] };
const PROF_TOP: InkProfile = { v: [0.30, 0.25, 0.21, 0.24], h: [0.26, 0.24, 0.24, 0.26] };
const PROF_BOT: InkProfile = { v: [0.23, 0.23, 0.25, 0.29], h: [0.28, 0.22, 0.22, 0.28] };
const PROF_ONE: InkProfile = { v: [0.23, 0.25, 0.25, 0.27], h: [0.12, 0.38, 0.38, 0.12] };
const PROF_DASH: InkProfile = { v: [0.0, 0.50, 0.50, 0.0], h: [0.25, 0.25, 0.25, 0.25] };

const inkProfileFor = (ch: string): InkProfile =>
  ch === ':' ? PROF_COLON
  : ch === '–' || ch === '-' || ch === '—' ? PROF_DASH
  : ch === '0' || ch === '8' ? PROF_ROUND
  : ch === '1' ? PROF_ONE
  : ch === '7' || ch === '9' ? PROF_TOP
  : ch >= '2' && ch <= '6' ? PROF_BOT
  : 'OoCcDdGgQqUu'.includes(ch) ? PROF_ROUND : PROF_UNIFORM;

const segmenter = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
const clamp = (v: number, lo: number, hi: number) => (v < lo ? lo : v > hi ? hi : v);
const overlapsY = (a: { top: number; bottom: number }, b: { top: number; bottom: number }) => a.top < b.bottom && b.top < a.bottom;
const glyphCredit = (covered: number) => 10 ** (-((2 * clamp(covered, 0, 1)) ** 4));

const horizExposure = (h: InkProfile['h'], cut: number, gx0: number, gx1: number): number => {
  if (cut >= gx1 - EPS) return 1;
  if (cut <= gx0 + EPS) return 0;
  const cw = (gx1 - gx0) * 0.25, inv = 1 / cw;
  return Math.min(
    1,
    h[0] * clamp((cut - gx0) * inv, 0, 1) +
    h[1] * clamp((cut - (gx0 + cw)) * inv, 0, 1) +
    h[2] * clamp((cut - (gx0 + 2 * cw)) * inv, 0, 1) +
    h[3] * clamp((cut - (gx0 + 3 * cw)) * inv, 0, 1),
  );
};

type GlyphBox = { left: number; right: number; top: number; bottom: number; prof: InkProfile };
type CachedRow = { glyphs: GlyphBox[]; curveTot: Float32Array; curvePref: Float32Array; maxRight: number; firstRight: number; maxBottom: number };
type PrepCard = { id: string; origIndex: number; top: number; bottom: number; title: string; time: string; titleRow: CachedRow | null; timeRow: CachedRow | null };
type PairStats = { titleLoss: number; titleShare: number; timeLoss: number; timeShare: number; pressure: number; gripExtra: number };
type Graph = { n: number; adj: number[][]; cliques: number[][]; pair: Map<number, PairStats>[]; rails: number[]; railCount: number };
type RowSpec = { cardIdx: number; isTime: boolean; data: CachedRow; blockers: { j: number; loss: number }[] };
type OrderModel = {
  n: number; width: number; cap: number; order: number[]; rank: Int32Array; anchor: Uint8Array;
  backs: number[][]; fronts: number[][]; backGaps: number[][]; frontGaps: number[][];
  maxDepth: number; maxClique: number; cliques: { lanes: number[]; steps: number[] }[];
  unbacked: Float64Array; firstClear: Float64Array; rows: RowSpec[]; minX: Float64Array; preferred: Float64Array;
};
type EvalState = {
  x: Float64Array; readability: number; titleRead: number; shapeError: number;
  extraEdges: number; deadLeft: number; maxUnbacked: number; distinctLefts: number; maxLeft: number; complete: boolean; value: number;
};

/**
 * Create a reusable overlap layout placer with bounded per-row and per-cluster LRU caches.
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
  const rowCache = new Map<string, CachedRow | null>();
  const clusterCache = new Map<string, readonly BlockPlacement[]>();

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
  const lookup = (curve: Float32Array, maxVal: number, edge: number) => {
    if (edge <= 0) return 0;
    const last = curve.length - 1;
    if (edge >= last) return maxVal;
    const a = edge | 0;
    return curve[a] + (edge - a) * (curve[a + 1] - curve[a]);
  };

  function getCachedRow(text: string, type: 0 | 1): CachedRow | null {
    const key = `${type}|${text}`;
    const hit = rowCache.get(key);
    if (hit !== undefined) return hit;

    const table = FONT_TABLES[type], sc = scales[type], base = baselines[type];
    const glyphs: GlyphBox[] = [];
    let adv = 0, maxRight = 0, maxBottom = -Infinity;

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
        const right = cfg.paddingLeft + (adv + inkR) * sc;
        const bottom = base + desc * sc;
        if (right > maxRight) maxRight = right;
        if (bottom > maxBottom) maxBottom = bottom;
        glyphs.push({ left: cfg.paddingLeft + (adv - inkL) * sc, right, top: base - asc * sc, bottom, prof: inkProfileFor(mapped) });
      }
      adv += w;
    }

    if (!glyphs.length) { rowCache.set(key, null); return null; }

    const len = Math.ceil(maxRight) + 2;
    const curveTot = new Float32Array(len), curvePref = new Float32Array(len), full = new Uint32Array(len);
    const buckets: number[][] = Array.from({ length: len }, () => []);
    for (let i = 0; i < glyphs.length; i++) {
      const g = glyphs[i], stop = Math.min(len - 1, Math.ceil(g.right));
      full[stop]++;
      for (let e = Math.max(0, Math.ceil(g.left)); e < stop; e++) buckets[e].push(i);
    }
    let done = 0;
    const slope = 1 - PREFIX_FLOOR;
    for (let e = 0; e < len; e++) {
      done += full[e];
      let tot = done, pref = done, run = 1;
      for (const gi of buckets[e]) {
        const g = glyphs[gi];
        const cred = glyphCredit(1 - horizExposure(g.prof.h, e, g.left, g.right));
        tot += cred; pref += cred * run; run *= PREFIX_FLOOR + slope * cred;
      }
      curveTot[e] = tot; curvePref[e] = pref;
    }

    const row: CachedRow = { glyphs, curveTot, curvePref, maxRight, firstRight: glyphs[0].right, maxBottom };
    if (rowCache.size > 1024) rowCache.clear();
    rowCache.set(key, row);
    return row;
  }

  function rowOcclusion(card: PrepCard, row: CachedRow | null, front: PrepCard) {
    if (!row) return { loss: 0, share: 0 };
    const sh = cfg.shadow;
    let loss = 0, share = 0, cnt = 0;
    for (const g of row.glyphs) {
      const y0 = card.top + g.top, y1 = card.top + g.bottom;
      if (y1 <= y0 || y1 > card.bottom + EPS) continue;
      const frac = Math.max(0, Math.min(y1, front.bottom + sh) - Math.max(y0, front.top - sh)) / (y1 - y0);
      loss += 1 - glyphCredit(frac); share += frac; cnt++;
    }
    return cnt ? { loss: loss / cnt, share: share / cnt } : { loss: 0, share: 0 };
  }

  function buildGraph(cards: readonly PrepCard[]): Graph {
    const n = cards.length;
    const adj = cards.map((a, i) => cards.flatMap((b, j) => (i !== j && overlapsY(a, b) ? [j] : [])));
    const pair = cards.map((back, i) => {
      const m = new Map<number, PairStats>();
      const tall = back.bottom - back.top >= cfg.minGripHeight;
      for (const j of adj[i]) {
        const front = cards[j];
        const t = rowOcclusion(back, back.titleRow, front);
        const tm = rowOcclusion(back, back.timeRow, front);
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
    const ys = [...new Set(cards.map(c => c.top))].sort((a, b) => a - b);
    const active = ys.map(y => cards.flatMap((c, i) => (c.top <= y && y < c.bottom ? [i] : [])));
    const cliques = active.filter(
      (g, i) => g.length > 1 && !active.some((o, j) => (o.length > g.length || (o.length === g.length && j < i)) && g.every(idx => o.includes(idx))),
    );
    const laneEnds: number[] = [];
    const rails = cards.map(c => {
      let l = laneEnds.findIndex(e => e <= c.top);
      if (l < 0) l = laneEnds.length;
      laneEnds[l] = c.bottom;
      return l;
    });
    return { n, adj, cliques, pair, rails, railCount: laneEnds.length };
  }

  function generateOrders(cards: readonly PrepCard[], g: Graph): number[][] {
    const n = cards.length, ids = Array.from({ length: n }, (_, i) => i), orders: number[][] = [], seen = new Set<string>();
    const budget = 28;
    const initial = ids.filter(i => cards[i].top === cards[0].top).sort((a, b) => cards[b].bottom - cards[a].bottom || cards[a].origIndex - cards[b].origIndex);
    const isInit = new Uint8Array(n);
    for (const i of initial) isInit[i] = 1;

    const add = (proposal: number[]) => {
      if (n > 5 && orders.length >= budget) return;
      let ptr = 0;
      const ord = proposal.map(i => (isInit[i] ? initial[ptr++] : i));
      const rank = new Int32Array(n);
      for (let r = 0; r < n; r++) rank[ord[r]] = r;
      if (!initial.some(i => g.adj[i].every(j => rank[j] >= rank[i]))) return;
      let sig = '';
      for (let i = 0; i < n; i++) for (const j of g.adj[i]) if (j > i) sig += rank[i] < rank[j] ? '1' : '0';
      if (seen.has(sig)) return;
      seen.add(sig); orders.push(ord);
    };

    add(ids.slice().sort((a, b) => g.rails[a] - g.rails[b] || a - b));
    add(ids);
    for (let off = 1; off < Math.min(g.railCount, 4); off++) {
      add(ids.slice().sort((a, b) => ((g.rails[a] + off) % g.railCount) - ((g.rails[b] + off) % g.railCount) || a - b));
    }

    if (g.railCount >= 3 && g.railCount <= 4) {
      const groups: number[][] = Array.from({ length: g.railCount }, () => []);
      for (let i = 0; i < n; i++) groups[g.rails[i]].push(i);
      const rest = Array.from({ length: g.railCount - 1 }, (_, k) => k + 1);
      const perm = (arr: number[], l: number) => {
        if (l === arr.length) return add([groups[0], ...arr.map(k => groups[k])].flat());
        for (let i = l; i < arr.length; i++) { [arr[l], arr[i]] = [arr[i], arr[l]]; perm(arr, l + 1); [arr[l], arr[i]] = [arr[i], arr[l]]; }
      };
      perm(rest, 0);
    }

    const peak = Math.max(2, ...g.cliques.map(c => c.length));
    for (const K of new Set([2, Math.min(3, peak), Math.min(4, peak)])) {
      for (const titlePenalty of [100, 12]) {
        const bands: number[][] = Array.from({ length: K }, () => []);
        const depths = new Int32Array(n);
        for (let i = 0; i < n; i++) {
          let bestT = 0, bestCost = Infinity;
          for (let t = 0; t < K; t++) {
            let body = 0, titleL = 0, timeL = 0, maxD = -1;
            for (const p of bands[t]) {
              const rep = g.pair[p].get(i);
              if (!rep) continue;
              body = 1;
              if (depths[p] > maxD) maxD = depths[p];
              if (rep.titleLoss > titleL) titleL = rep.titleLoss;
              if (rep.timeLoss > timeL) timeL = rep.timeLoss;
            }
            const cost = titleL * titlePenalty + timeL * 6 + body * (titlePenalty > 50 ? 2 : 0.2) + (maxD + 1) * 1.5 + t * 0.01;
            if (cost < bestCost) { bestCost = cost; bestT = t; }
          }
          let maxD = -1;
          for (const p of bands[bestT]) if (cards[p].bottom > cards[i].top && depths[p] > maxD) maxD = depths[p];
          depths[i] = maxD + 1; bands[bestT].push(i);
        }
        for (let rot = 0; rot < K; rot++) add([...bands.slice(rot), ...bands.slice(0, rot)].flat());
        if (K === 3) add([...bands[0], ...bands[2], ...bands[1]]);
      }
    }

    if (n <= 5) {
      const used = new Uint8Array(n), cur: number[] = [];
      const visit = () => {
        if (cur.length === n) return add(cur);
        for (let i = 0; i < n; i++) {
          if (used[i] || (!cur.length && !isInit[i])) continue;
          used[i] = 1; cur.push(i); visit(); cur.pop(); used[i] = 0;
        }
      };
      visit();
    } else {
      for (let pivot = 1; pivot < n && orders.length < budget; pivot++) {
        add([0, pivot, ...ids.slice(1).filter(i => i !== pivot)]);
        add([0, ...ids.slice(1).filter(i => i !== pivot), pivot]);
      }
      for (const ord of orders.slice(0, Math.min(4, orders.length))) {
        for (let i = 1; i < n - 1 && orders.length < budget; i++) {
          const a = ord[i], b = ord[i + 1];
          if ((isInit[a] && isInit[b]) || !g.adj[a].includes(b)) continue;
          const sw = ord.slice(); sw[i] = b; sw[i + 1] = a; add(sw);
        }
      }
    }
    return orders;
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

  function compileOrder(cards: readonly PrepCard[], g: Graph, order: number[], width: number): OrderModel {
    const n = cards.length, rank = new Int32Array(n);
    for (let r = 0; r < n; r++) rank[order[r]] = r;

    const backs: number[][] = Array.from({ length: n }, () => []);
    const fronts: number[][] = Array.from({ length: n }, () => []);
    for (let i = 0; i < n; i++) for (const j of g.adj[i]) (rank[j] < rank[i] ? backs[i] : fronts[i]).push(j);

    const anchor = new Uint8Array(n);
    for (let i = 0, end = 0, released = -Infinity; i < n; i = end) {
      const start = cards[i].top;
      for (end = i + 1; end < n && cards[end].top === start; end++) {}
      if (start < released) continue;
      let root = i;
      while (root < end && backs[root].length) root++;
      if (root < end) { anchor[root] = 1; released = cards[root].bottom; }
    }

    const depth = new Int32Array(n);
    let maxDepth = 0;
    for (const i of order) {
      for (const j of backs[i]) if (depth[j] + 1 > depth[i]) depth[i] = depth[j] + 1;
      if (depth[i] > maxDepth) maxDepth = depth[i];
    }
    const cap = Math.max(0, width - Math.min(cfg.minCard, width / (maxDepth + 1)));
    const bGap = Math.min(cfg.bodyGap, cap / Math.max(1, maxDepth));
    const capArr = new Float64Array(n).fill(cap);

    let gripScale = 1;
    let minX = packDAG(n, order, backs, (i, _k, bk) => bGap + g.pair[bk].get(i)!.gripExtra, capArr);
    if (!minX) {
      let lo = 0, hi = 1;
      for (let it = 0; it < 9; it++) {
        const mid = (lo + hi) * 0.5;
        if (packDAG(n, order, backs, (i, _k, bk) => bGap + g.pair[bk].get(i)!.gripExtra * mid, capArr)) lo = mid; else hi = mid;
      }
      gripScale = lo;
      minX = packDAG(n, order, backs, (i, _k, bk) => bGap + g.pair[bk].get(i)!.gripExtra * gripScale)!;
    }

    const backGaps = backs.map((bList, i) => bList.map(bk => bGap + g.pair[bk].get(i)!.gripExtra * gripScale));
    const frontGaps = fronts.map((fList, j) => fList.map(i => backGaps[i][backs[i].indexOf(j)]));

    let maxClique = 1;
    const cliques = g.cliques.map(group => {
      if (group.length > maxClique) maxClique = group.length;
      const lanes = group.slice().sort((a, b) => rank[a] - rank[b]), k = lanes.length;
      const effIndent = Math.min(cfg.indent, Math.max(0, width - Math.min(cfg.minCard, width / k)) / Math.max(1, k - 1));
      const pairP: number[] = [], prefP = [0];
      let sumP = 0;
      for (let m = 0; m < k - 1; m++) {
        let need = 0;
        for (let a = 0; a <= m; a++) {
          const rem = Math.max(0, (g.pair[lanes[a]].get(lanes[m + 1])?.pressure ?? 0) - (prefP[m] - prefP[a]));
          if (rem > need) need = rem;
        }
        pairP.push(need); sumP += need; prefP.push(sumP);
      }
      const wideShare = Math.max(effIndent, (width - (k - 1 - sumP) * effIndent) / (1 + sumP));
      return { lanes, steps: pairP.map(p => effIndent + (wideShare - effIndent) * p) };
    });

    const unbacked = new Float64Array(n), firstClear = new Float64Array(n);
    const spans: [number, number][] = [];
    for (let i = 0; i < n; i++) {
      const ci = cards[i], h = ci.bottom - ci.top;
      firstClear[i] = ci.titleRow ? ci.titleRow.firstRight + cfg.shadow : cfg.indent;
      if (h <= EPS) continue;
      const bList = backs[i];
      if (!bList.length) { unbacked[i] = 1; continue; }
      spans.length = 0;
      for (let k = 0; k < bList.length; k++) {
        const cj = cards[bList[k]], a = ci.top > cj.top ? ci.top : cj.top, b = ci.bottom < cj.bottom ? ci.bottom : cj.bottom;
        if (b > a) spans.push([a, b]);
      }
      let backed = 0;
      if (spans.length) {
        if (spans.length > 1) spans.sort((a, b) => a[0] - b[0]);
        let cs = spans[0][0], ce = spans[0][1];
        for (let s = 1; s < spans.length; s++) {
          if (spans[s][0] <= ce) { if (spans[s][1] > ce) ce = spans[s][1]; }
          else { backed += ce - cs; cs = spans[s][0]; ce = spans[s][1]; }
        }
        backed += ce - cs;
      }
      unbacked[i] = Math.max(0, 1 - backed / h);
    }

    const rows: RowSpec[] = [];
    for (let i = 0; i < n; i++) {
      const c = cards[i];
      for (const isTime of [false, true]) {
        const data = isTime ? c.timeRow : c.titleRow;
        if (!data) continue;
        const blockers: { j: number; loss: number }[] = [];
        for (const j of fronts[i]) {
          const rep = g.pair[i].get(j)!;
          if ((isTime ? rep.timeShare : rep.titleShare) > EPS) blockers.push({ j, loss: isTime ? rep.timeLoss : rep.titleLoss });
        }
        rows.push({ cardIdx: i, isTime, data, blockers });
      }
    }

    const hints = Array.from({ length: n }, () => new Map<number, number>());
    for (const { lanes, steps } of cliques) {
      for (let m = 0; m < steps.length; m++) hints[lanes[m + 1]].set(lanes[m], Math.max(hints[lanes[m + 1]].get(lanes[m]) ?? 0, steps[m]));
    }
    const preferred = blendToCap(packDAG(n, order, backs, (i, k, bk) => Math.max(backGaps[i][k], hints[i].get(bk) ?? 0))!, minX, cap);

    return { n, width, cap, order, rank, anchor, backs, fronts, backGaps, frontGaps, maxDepth, maxClique, cliques, unbacked, firstClear, rows, minX, preferred };
  }

  function finishState(m: OrderModel, x: Float64Array, readability: number, titleRead: number, complete: boolean): EvalState {
    const { n, width } = m;
    let shapeError = 0;
    for (let ci = 0; ci < m.cliques.length; ci++) {
      const { lanes, steps } = m.cliques[ci];
      shapeError += (x[lanes[0]] / width) ** 2;
      let acc = 0;
      for (let k = 0; k < lanes.length; k++) {
        const wide = (k + 1 < lanes.length ? x[lanes[k + 1]] : width) - x[lanes[k]];
        const desired = k < steps.length ? steps[k] : Math.max(0, width - acc);
        acc += desired; shapeError += ((wide - desired) / width) ** 2;
      }
    }
    shapeError /= Math.max(1, m.cliques.length);

    const rounded: number[] = [];
    for (let i = 0; i < n; i++) { const r = Math.round(x[i] * 2) / 2; if (!rounded.includes(r)) rounded.push(r); }
    rounded.sort((a, b) => a - b);
    const distinctLefts = rounded.length, extraEdges = Math.max(0, distinctLefts - m.maxClique) / n;

    if (distinctLefts === m.maxClique && m.maxClique >= 2 && rounded[0] <= 0.5) {
      let eqErr = 0;
      for (let t = 0; t < distinctLefts; t++) eqErr += ((rounded[t] - (t / distinctLefts) * width) / width) ** 2;
      shapeError = Math.min(shapeError, eqErr / distinctLefts);
    }

    let sumExcess = 0, deadSum = 0, maxUnbacked = 0;
    for (let i = 0; i < n; i++) {
      const xi = x[i], excess = xi > cfg.indent ? xi - cfg.indent : 0;
      sumExcess += excess;
      if (m.unbacked[i] > EPS && excess > EPS) {
        deadSum += m.unbacked[i] * (excess / width);
        if (m.unbacked[i] > 0.2 && xi > maxUnbacked) maxUnbacked = xi;
      }
    }
    const deadLeft = deadSum / n;
    const value = readability - SHAPE_WEIGHT * shapeError - EDGE_REUSE_WEIGHT * extraEdges - DEAD_LEFT_WEIGHT * deadLeft - 0.25 * (sumExcess / (n * width));
    return { x, readability, titleRead, shapeError, extraEdges, deadLeft, maxUnbacked, distinctLefts, maxLeft: rounded[distinctLefts - 1] ?? 0, complete, value };
  }

  function evalFast(m: OrderModel, x: Float64Array): EvalState {
    const { n, width, rows } = m, sh = cfg.shadow, padR = cfg.paddingRight;
    let readSum = 0, titleSum = 0, complete = true;
    for (let ri = 0; ri < rows.length; ri++) {
      const row = rows[ri], xi = x[row.cardIdx], d = row.data, len = d.glyphs.length;
      const ownEdge = width - padR - xi, ownTot = lookup(d.curveTot, len, ownEdge);
      let shown = ownTot, pref = row.isTime ? ownTot : lookup(d.curvePref, len, ownEdge);
      for (let bi = 0; bi < row.blockers.length; bi++) {
        const b = row.blockers[bi], cutEdge = x[b.j] - sh - xi;
        if (cutEdge >= ownEdge) continue;
        const openTot = lookup(d.curveTot, len, cutEdge), rem = 1 - b.loss;
        const effTot = openTot + (ownTot - openTot) * rem;
        if (effTot < shown) shown = effTot;
        if (!row.isTime) {
          const openPref = lookup(d.curvePref, len, cutEdge), effPref = openPref + (pref - openPref) * rem * rem;
          if (effPref < pref) pref = effPref;
        }
      }
      if (shown < len - 1e-4) complete = false;
      if (row.isTime) readSum += scoreTime(shown, len);
      else { const ts = scoreTitle(shown, pref, len); titleSum += ts; readSum += ts; }
    }
    return finishState(m, x, readSum / n, titleSum / n, complete);
  }

  function evalExact(cards: readonly PrepCard[], m: OrderModel, x: Float64Array): { state: EvalState; complex: boolean } {
    const { n, width, rows } = m, sh = cfg.shadow, cornerR = cfg.borderRadius + sh, clipR = width - cfg.paddingRight, slope = 1 - PREFIX_FLOOR;
    let readSum = 0, titleSum = 0, complete = true, anyComplex = false;

    for (const row of rows) {
      const card = cards[row.cardIdx], xi = x[row.cardIdx], glyphs = row.data.glyphs, len = glyphs.length;
      let total = 0, prefix = 0, run = 1;

      for (const g of glyphs) {
        const gx0 = xi + g.left, gx1 = xi + g.right, gy0 = card.top + g.top, gy1 = card.top + g.bottom, gh = gy1 - gy0;
        const botClip = Math.min(gy1, card.bottom);
        let fullCut = clipR;
        const partials: { left: number; top: number; bot: number }[] = [];

        for (const b of row.blockers) {
          const fc = cards[b.j], fTop = fc.top - sh, fBot = fc.bottom + sh, fLeft = x[b.j] - sh;
          if (fTop >= gy1 || fBot <= gy0 || fLeft >= gx1) continue;
          if (fTop + cornerR <= gy0 + EPS && fBot - cornerR >= gy1 - EPS) { if (fLeft < fullCut) fullCut = fLeft; }
          else partials.push({ left: fLeft, top: fTop, bot: fBot });
        }

        let exposed = 0;
        if (!partials.length && botClip >= gy1 - EPS) {
          exposed = horizExposure(g.prof.h, fullCut, gx0, gx1);
        } else if (gx0 < clipR && gh > EPS) {
          anyComplex = true;
          const rh = gh * 0.25, pv = g.prof.v, ph = g.prof.h;
          for (let r = 0; r < 4; r++) {
            const ry0 = gy0 + r * rh, ry1 = Math.min(gy0 + (r + 1) * rh, botClip);
            if (ry1 <= ry0 + EPS || pv[r] <= EPS) continue;
            const edges = [ry0, ry1];
            for (const p of partials) {
              if (p.top > ry0 + EPS && p.top < ry1 - EPS) edges.push(p.top);
              if (p.bot > ry0 + EPS && p.bot < ry1 - EPS) edges.push(p.bot);
            }
            if (edges.length > 2) edges.sort((a, b) => a - b);
            for (let e = 1; e < edges.length; e++) {
              const sy0 = edges[e - 1], sy1 = edges[e];
              if (sy1 <= sy0 + EPS) continue;
              const mid = (sy0 + sy1) * 0.5;
              let cut = fullCut;
              for (const p of partials) {
                if (p.top < mid && p.bot > mid) {
                  let edge = p.left;
                  const near = Math.min(mid - p.top, p.bot - mid);
                  if (cornerR > 0 && near < cornerR) edge += cornerR - Math.sqrt(Math.max(0, cornerR * cornerR - (cornerR - near) ** 2));
                  if (edge < cut) cut = edge;
                }
              }
              exposed += ((sy1 - sy0) / rh) * pv[r] * horizExposure(ph, cut, gx0, gx1);
            }
          }
          if (exposed > 1) exposed = 1;
        }
        const cred = exposed >= 1 - EPS ? 1 : exposed <= EPS ? 0 : glyphCredit(1 - exposed);
        total += cred; prefix += cred * run; run *= PREFIX_FLOOR + slope * cred;
      }

      if (total < len - 1e-4) complete = false;
      if (row.isTime) readSum += scoreTime(total, len);
      else { const ts = scoreTitle(total, prefix, len); titleSum += ts; readSum += ts; }
    }
    return { state: finishState(m, x, readSum / n, titleSum / n, complete), complex: anyComplex };
  }

  function preferState(a: EvalState, b: EvalState): boolean {
    if (Math.abs(a.readability - b.readability) > CLOSE_CALL || Math.abs(a.titleRead - b.titleRead) > CLOSE_CALL) return a.value > b.value + EPS;
    const arrA = SHAPE_WEIGHT * a.shapeError + EDGE_REUSE_WEIGHT * a.extraEdges + DEAD_LEFT_WEIGHT * a.deadLeft;
    const arrB = SHAPE_WEIGHT * b.shapeError + EDGE_REUSE_WEIGHT * b.extraEdges + DEAD_LEFT_WEIGHT * b.deadLeft;
    if (Math.abs(arrB - arrA) > 1e-4) return arrA < arrB;
    if (a.distinctLefts !== b.distinctLefts) return a.distinctLefts < b.distinctLefts;
    if (Math.abs(b.maxLeft - a.maxLeft) > 0.25) return a.maxLeft < b.maxLeft;
    return a.value > b.value + EPS;
  }

  function aimedSeed(m: OrderModel, tFrac: number, mFrac: number): Float64Array | null {
    const limits = new Float64Array(m.n).fill(m.cap);
    const req = Array.from({ length: m.n }, () => new Map<number, number>());
    for (const row of m.rows) {
      const cnt = Math.ceil(row.data.glyphs.length * (row.isTime ? mFrac : tFrac));
      if (!cnt) continue;
      const edge = row.data.glyphs[cnt - 1].right;
      limits[row.cardIdx] = Math.min(limits[row.cardIdx], m.width - cfg.paddingRight - edge);
      for (const b of row.blockers) if (b.loss > 0.035) req[b.j].set(row.cardIdx, Math.max(req[b.j].get(row.cardIdx) ?? 0, edge + cfg.shadow));
    }
    return packDAG(m.n, m.order, m.backs, (i, k, bk) => Math.max(m.backGaps[i][k], req[i].get(bk) ?? 0), limits);
  }

  function projectInto(m: OrderModel, x: Float64Array, out: Float64Array, i: number, wanted: number): boolean {
    if (m.anchor[i]) return false;
    const edge = clamp(wanted, 0, m.cap);
    if (Math.abs(edge - x[i]) < 0.25) return false;
    out.set(x); out[i] = edge;
    if (edge > x[i]) {
      for (let p = 0; p < m.n; p++) {
        const j = m.order[p], bList = m.backs[j], bGaps = m.backGaps[j];
        for (let k = 0; k < bList.length; k++) { const req = out[bList[k]] + bGaps[k]; if (req > out[j]) out[j] = req; }
      }
    } else {
      for (let p = m.n - 1; p >= 0; p--) {
        const j = m.order[p], fList = m.fronts[j], fGaps = m.frontGaps[j];
        for (let k = 0; k < fList.length; k++) { const req = out[fList[k]] - fGaps[k]; if (req < out[j]) out[j] = req; }
      }
    }
    for (let j = 0; j < m.n; j++) if (out[j] < -EPS || out[j] > m.cap + EPS || (m.anchor[j] && Math.abs(out[j]) > EPS)) return false;
    return true;
  }

  function polishFast(m: OrderModel, initial: EvalState, scratch: Float64Array): EvalState {
    if (initial.complete && initial.shapeError < 1e-4 && initial.extraEdges < 1e-4 && initial.deadLeft < 1e-4) return initial;
    const byCard: RowSpec[][] = Array.from({ length: m.n }, () => []);
    const byBlocker: RowSpec[][] = Array.from({ length: m.n }, () => []);
    for (const row of m.rows) {
      byCard[row.cardIdx].push(row);
      for (const b of row.blockers) if (b.loss > 0.08) byBlocker[b.j].push(row);
    }

    let best = initial;
    const sh = cfg.shadow, padR = cfg.paddingRight, steps = [m.width / 8, m.width / 18, m.width / 40, m.width / 84];
    for (let round = 0; round < steps.length; round++) {
      for (let pass = 0; pass < (round < 2 ? 2 : 1); pass++) {
        let improved = false;
        for (let i = 0; i < m.n; i++) {
          if (m.anchor[i]) continue;
          const xi = best.x[i], probes = [xi - steps[round], xi + steps[round]];
          for (const row of byBlocker[i]) {
            const origin = best.x[row.cardIdx] + sh, gl = row.data.glyphs;
            for (let g = 0; g < gl.length; g++) if (origin + gl[g].right > xi + 0.25) { probes.push(origin + gl[g].right); break; }
          }
          for (const row of byCard[i]) {
            let cut = m.width - padR;
            for (const b of row.blockers) if (b.loss > 0.4) { const fc = best.x[b.j] - sh; if (fc < cut) cut = fc; }
            const gl = row.data.glyphs;
            for (let g = 0; g < gl.length; g++) if (cut - gl[g].right < xi - 0.25) { probes.push(cut - gl[g].right); break; }
          }
          for (let k = 0; k < m.backs[i].length; k++) probes.push(best.x[m.backs[i][k]] + m.backGaps[i][k]);
          for (let k = 0; k < m.fronts[i].length; k++) probes.push(best.x[m.fronts[i][k]] - m.frontGaps[i][k]);
          if (round === 0 && pass === 0) {
            probes.push(m.preferred[i]);
            for (const row of byCard[i]) { const fit = m.width - padR - row.data.maxRight; if (fit >= 0 && fit <= m.cap) probes.push(fit); }
            for (const bk of m.backs[i]) probes.push(best.x[bk] + m.firstClear[bk]);
            for (let j = 0; j < m.n; j++) if (j !== i) probes.push(best.x[j]);
          }

          let bestVal = best.value, bestCopy: Float64Array | null = null, bestState = best;
          for (let pi = 0; pi < probes.length; pi++) {
            if (!projectInto(m, best.x, scratch, i, probes[pi])) continue;
            const st = evalFast(m, scratch);
            if (st.value > bestVal + EPS) { bestVal = st.value; bestCopy = scratch.slice(); bestState = { ...st, x: bestCopy }; }
          }
          if (bestCopy) { best = bestState; improved = true; }
        }
        if (!improved) break;
      }
    }
    return best;
  }

  function clusterKey(cards: readonly PrepCard[], W: number): string {
    const baseTop = cards[0].top;
    let key = String(Math.round(W));
    for (let i = 0; i < cards.length; i++) {
      const c = cards[i];
      // Relative vertical offsets let identical patterns at different times of day share cached results!
      const rt = Math.round((c.top - baseTop) * 4);
      const rb = Math.round((c.bottom - baseTop) * 4);
      key += `|${rt},${rb},${c.title.length}:${c.title},${c.timeRow ? c.time : ''}`;
    }
    return key;
  }

  function solveCluster(cards: readonly PrepCard[], W: number): readonly BlockPlacement[] {
    const n = cards.length;
    if (n === 1) return [{ startInset: 0, endInset: 0, order: 0 }];

    let key = '';
    if (cfg.clusterCacheSize > 0) {
      key = clusterKey(cards, W);
      const cached = clusterCache.get(key);
      if (cached) {
        clusterCache.delete(key);
        clusterCache.set(key, cached);
        return cached;
      }
    }

    const graph = buildGraph(cards), orders = generateOrders(cards, graph);
    const shortlist: { model: OrderModel; state: EvalState }[] = [];
    const isOptimal = (st: EvalState) => st.complete && st.shapeError < 1e-4 && st.extraEdges < 1e-4 && st.maxUnbacked <= cfg.indent + 1;
    const finish = (placements: BlockPlacement[]) => {
      if (cfg.clusterCacheSize > 0) {
        if (clusterCache.size >= cfg.clusterCacheSize) {
          const oldest = clusterCache.keys().next().value;
          if (oldest !== undefined) clusterCache.delete(oldest);
        }
        clusterCache.set(key, placements);
      }
      return placements;
    };

    for (let oi = 0; oi < orders.length; oi++) {
      const m = compileOrder(cards, graph, orders[oi], W);
      let bestSeed = evalFast(m, m.preferred);
      if (oi < 2 && isOptimal(bestSeed)) {
        return finish(cards.map((_, i) => ({ startInset: Math.max(0, bestSeed.x[i]) / W, endInset: 0, order: m.rank[i] })));
      }

      const seeds = [
        m.minX,
        blendToCap(packDAG(n, m.order, m.backs, (i, k) => Math.max(m.backGaps[i][k], cfg.indent))!, m.minX, m.cap),
        blendToCap(packDAG(n, m.order, m.backs, (i, k) => Math.max(m.backGaps[i][k], W / (m.maxDepth + 1)))!, m.minX, m.cap),
        m.maxClique >= 2 && m.maxDepth >= 1 ? blendToCap(packDAG(n, m.order, m.backs, (i, k) => Math.max(m.backGaps[i][k], W / m.maxClique))!, m.minX, m.cap) : null,
        aimedSeed(m, 1, 1), aimedSeed(m, 0.75, 1), aimedSeed(m, 0.55, 0.55), aimedSeed(m, 0.55, 0),
      ];
      for (const sx of seeds) {
        if (!sx) continue;
        const st = evalFast(m, sx);
        if (oi < 2 && isOptimal(st)) {
          return finish(cards.map((_, i) => ({ startInset: Math.max(0, st.x[i]) / W, endInset: 0, order: m.rank[i] })));
        }
        if (st.value > bestSeed.value + EPS) bestSeed = st;
      }
      shortlist.push({ model: m, state: bestSeed });
    }

    shortlist.sort((a, b) => b.state.value - a.state.value);
    const scratch = new Float64Array(n), polishK = Math.min(n >= 6 ? 5 : 4, shortlist.length);
    const finalists: { model: OrderModel; x: Float64Array }[] = [];
    for (let k = 0; k < polishK; k++) {
      const { model, state } = shortlist[k];
      finalists.push({ model, x: state.x });
      const polished = polishFast(model, state, scratch);
      if (polished !== state) finalists.push({ model, x: polished.x });
    }
    for (let k = polishK; k < Math.min(polishK + 2, shortlist.length); k++) finalists.push({ model: shortlist[k].model, x: shortlist[k].state.x });

    const exactResults = finalists.map(({ model, x }) => ({ model, ...evalExact(cards, model, x) }));
    let winner = exactResults.reduce((a, b) => (b.state.value > a.state.value + EPS ? b : a));

    if (winner.complex) {
      let cur = winner.state;
      for (const step of [W / 28, W / 64]) {
        let improved = false;
        for (let i = 0; i < n; i++) {
          if (winner.model.anchor[i]) continue;
          const xi = cur.x[i];
          for (const target of [xi - step, xi + step]) {
            if (!projectInto(winner.model, cur.x, scratch, i, target)) continue;
            const { state: st } = evalExact(cards, winner.model, scratch);
            if (st.value > cur.value + EPS) { cur = { ...st, x: scratch.slice() }; improved = true; }
          }
        }
        if (!improved) break;
      }
      winner = { ...winner, state: cur };
    }

    for (const cand of exactResults) if (cand !== winner && preferState(cand.state, winner.state)) winner = cand;
    return finish(cards.map((_, i) => ({ startInset: Math.max(0, winner.state.x[i]) / W, endInset: 0, order: winner.model.rank[i] })));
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
        const titleRow = getCachedRow(l.title, 0);
        const rawTime = l.showTime ? getCachedRow(l.time, 1) : null;
        const timeRow = rawTime && top + rawTime.maxBottom <= bottom + EPS ? rawTime : null;
        return { id: card.id, origIndex, top, bottom, title: l.title, time: l.time, titleRow, timeRow };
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
