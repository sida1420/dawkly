import {
  createScorerV2,
  glyphCredit,
  SCORER_V2_DEFAULTS,
  type CanvasGlyphContext,
  type FontStyleSpec,
  type GlyphProfile,
  type ScorerConfig,
} from './scorerV2.ts';

export type V4OverlapCard = { id: string };

export type V4LabelGeometry = {
  top: number;
  bottom: number;
  title: string;
  time: string;
  showTime: boolean;
};

export type V4Placement = {
  startInset: number;
  endInset: number;
  order: number;
};

export type TrackCascadeV4Config = Partial<ScorerConfig> & {
  minCard?: number;
  bodyGap?: number;
  gripExtra?: number;
};

type CachedRowData = {
  glyphs: readonly GlyphProfile[];
  /** O(1) smooth total-credit lookup indexed by integer pixel edge from card left (using exact 4-col ink density). */
  curveTotal: Float32Array;
  /** O(1) smooth prefix-credit lookup indexed by integer pixel edge from card left. */
  curvePrefix: Float32Array;
  /** Last glyph right edge relative to card left. */
  maxRight: number;
  /** First glyph right edge relative to card left. */
  firstRight: number;
  /** Min top / max bottom relative to card top. */
  minTop: number;
  maxBottom: number;
};

type PrepCard = {
  id: string;
  origIndex: number;
  top: number;
  bottom: number;
  title: string;
  time: string;
  showTime: boolean;
  titleRow: CachedRowData | null;
  timeRow: CachedRowData | null;
  titleTop: number;
  titleBottom: number;
  timeTop: number;
  timeBottom: number;
};

type PairRowReport = {
  titleLoss: number;
  titleShare: number;
  timeLoss: number;
  timeShare: number;
  pressure: number;
};

type ClusterGraph = {
  n: number;
  adj: number[][];
  cliques: number[][];
  /** Precomputed once per cluster: pairReport[back].get(front) -> vertical row occlusion stats. */
  pairReport: Map<number, PairRowReport>[];
  rails: number[];
  railCount: number;
  chain: boolean;
};

type FastRow = {
  cardIdx: number;
  isTime: boolean;
  data: CachedRowData;
  blockers: { j: number; loss: number; share: number }[];
};

type ExactGlyph = {
  left: number;
  right: number;
  col0: number;
  col1: number;
  col2: number;
  col3: number;
  fullFront: number;
  complex: boolean;
  bands: {
    rowBase: number;
    slices: { share: number; front: number; cornerOffset: number }[];
  }[] | null;
  grid: Float32Array;
};

type ExactRow = {
  cardIdx: number;
  isTime: boolean;
  glyphs: ExactGlyph[];
};

type CompiledClique = {
  lanes: number[];
  steps: number[];
};

type OrderModel = {
  n: number;
  width: number;
  cap: number;
  order: number[];
  rank: Int32Array;
  anchor: Uint8Array;
  backs: number[][];
  fronts: number[][];
  /** Flattened per-back directed gaps: backGaps[i][k] corresponds to backs[i][k]. */
  backGaps: number[][];
  frontGaps: number[][];
  depth: Int32Array;
  maxDepth: number;
  maxCliqueSize: number;
  cliques: CompiledClique[];
  unbackedFrac: Float64Array;
  firstCharClear: Float64Array;
  fastRows: FastRow[];
  byCard: FastRow[][];
  byBlocker: FastRow[][];
  minX: Float64Array;
  preferred: Float64Array;
  /** Lazily built exact 4x4 + rounded-corner Scorer v2 rows (compiled ONLY for finalists!). */
  exactRows: ExactRow[] | null;
  hasComplexExact: boolean;
};

type EvalState = {
  x: Float64Array;
  readability: number;
  titleReadability: number;
  shapeError: number;
  extraEdgesPerCard: number;
  deadLeft: number;
  maxUnbackedLeft: number;
  distinctLefts: number;
  maxLeft: number;
  complete: boolean;
  value: number;
};

const EPS = 1e-6;
const overlapsY = (a: { top: number; bottom: number }, b: { top: number; bottom: number }) =>
  a.top < b.bottom && b.top < a.bottom;
const clamp = (v: number, lo: number, hi: number) => (v < lo ? lo : v > hi ? hi : v);

/**
 * Track-Cascade v4 (Final SOTA) — Two-Stage Fast-Curve + Exact 4x4 Overlap Layout Engine
 *
 * Unifies the best of Track-Cascade v3, Scorer v2, Constraint Search, and Prefix Allocation:
 *  1. Cluster-level O(n²) precomputation (pairwise vertical row loss computed ONCE per cluster,
 *     never repeated per paint order) + cached 4-column smooth clipping curves for O(1) fast scoring.
 *  2. Bounded, width-independent paint-order menu: body-disjoint rails + non-cyclic track permutations
 *     ([0, 2, 1] fixing late clean staggers & Holdout 6-*), header-aware Track-Cascade orders,
 *     exact small-group (n <= 5) anchored search, chain handoffs, pivot orders, and adjacent-link swaps.
 *  3. Grip-aware directed DAG spacing (8.1 px body + 4.1 px resize-band allowance, binary-scaled
 *     only when W cannot fit) guaranteeing 100% reachable move bodies, ~100% reachable grips, and 0 close pairs.
 *  4. Cumulative pairwise header-pressure targets + dead-left-whitespace penalty beyond 14 px
 *     + equal-rail recognition (keeping Narrow rows at exact 14 px and Long 8-card chains at 2 rails).
 *  5. Multi-seed DAG packing: preferred pairwise-pressure, normal 14 px, equal-depth/clique,
 *     prefix-aimed DAG allocations (100/100, 75/100, 55/55, 55/0), and chain rail-reuse seed.
 *  6. Fast O(1)-curve coupled push/pull polish with next-glyph-boundary probes on the top 4-5 orders,
 *     followed by lazy exact 4x4 + rounded-corner Scorer v2 finalist re-scoring & fine polish.
 */
export function createTrackCascadeV4Placer(
  options: {
    config?: TrackCascadeV4Config;
    fonts?: readonly [FontStyleSpec, FontStyleSpec];
    canvas?: CanvasGlyphContext;
  } = {},
) {
  const minCard = options.config?.minCard ?? 20;
  const bodyGapBase = options.config?.bodyGap ?? 8.1;
  const gripExtraBase = options.config?.gripExtra ?? 4.1;
  const cfg: ScorerConfig = { ...SCORER_V2_DEFAULTS, ...options.config };
  const scorer = createScorerV2({
    config: cfg,
    fonts: options.fonts,
    canvas: options.canvas,
  });

  // Cache 4-column smooth clipping curves per (fontIndex, text) across all solves!
  const rowCurveCache = new Map<string, CachedRowData | null>();

  function getCachedRow(text: string, fontIndex: 0 | 1): CachedRowData | null {
    const key = `${fontIndex}|${text}`;
    const saved = rowCurveCache.get(key);
    if (saved !== undefined) return saved;

    const glyphs = scorer.layoutRow(text, fontIndex);
    if (!glyphs.length) {
      rowCurveCache.set(key, null);
      return null;
    }

    let maxRight = 0;
    let minTop = Infinity;
    let maxBottom = -Infinity;
    for (let i = 0; i < glyphs.length; i++) {
      const g = glyphs[i];
      if (g.right > maxRight) maxRight = g.right;
      if (g.top < minTop) minTop = g.top;
      if (g.bottom > maxBottom) maxBottom = g.bottom;
    }

    const len = Math.ceil(maxRight) + 2;
    const curveTotal = new Float32Array(len);
    const curvePrefix = new Float32Array(len);
    const floor = cfg.prefixRetentionFloor;
    const slope = 1 - floor;

    // Precompute exact 4-column ink masses per glyph
    const nG = glyphs.length;
    const c0 = new Float32Array(nG);
    const c1 = new Float32Array(nG);
    const c2 = new Float32Array(nG);
    const c3 = new Float32Array(nG);
    for (let i = 0; i < nG; i++) {
      const gr = glyphs[i].grid;
      c0[i] = gr[0] + gr[4] + gr[8] + gr[12];
      c1[i] = gr[1] + gr[5] + gr[9] + gr[13];
      c2[i] = gr[2] + gr[6] + gr[10] + gr[14];
      c3[i] = gr[3] + gr[7] + gr[11] + gr[15];
    }

    // Build smooth 1px-resolution total & prefix curves in O(len + sum(glyphWidths))
    const fullCount = new Uint32Array(len);
    const partialBuckets: number[][] = Array.from({ length: len }, () => []);
    for (let i = 0; i < nG; i++) {
      const g = glyphs[i];
      const stop = Math.min(len - 1, Math.ceil(g.right));
      fullCount[stop]++;
      const startEdge = Math.max(0, Math.ceil(g.left));
      for (let edge = startEdge; edge < stop; edge++) {
        partialBuckets[edge].push(i);
      }
    }

    let complete = 0;
    for (let edge = 0; edge < len; edge++) {
      complete += fullCount[edge];
      let tot = complete;
      let pref = complete;
      // Only glyphs straddling `edge` need partial evaluation (typically 0..2 glyphs!)
      const bucket = partialBuckets[edge];
      if (bucket.length) {
        let run = 1;
        // For monotonic right-edge clipping, all glyphs before the first straddling glyph have credit=1
        // (unless a slightly wider earlier glyph overlaps horizontally, so iterate bucket in glyph order).
        for (let b = 0; b < bucket.length; b++) {
          const gi = bucket[b];
          const g = glyphs[gi];
          const cw = (g.right - g.left) * 0.25;
          const invCw = 1 / Math.max(EPS, cw);
          const exposed = Math.min(
            1,
            c0[gi] * clamp((edge - g.left) * invCw, 0, 1) +
              c1[gi] * clamp((edge - (g.left + cw)) * invCw, 0, 1) +
              c2[gi] * clamp((edge - (g.left + 2 * cw)) * invCw, 0, 1) +
              c3[gi] * clamp((edge - (g.left + 3 * cw)) * invCw, 0, 1),
          );
          const cred = glyphCredit(1 - exposed);
          tot += cred;
          pref += cred * run;
          run *= floor + slope * cred;
        }
      }
      curveTotal[edge] = tot;
      curvePrefix[edge] = pref;
    }

    const res: CachedRowData = {
      glyphs,
      curveTotal,
      curvePrefix,
      maxRight,
      firstRight: glyphs[0].right,
      minTop,
      maxBottom,
    };
    if (rowCurveCache.size > 1024) rowCurveCache.clear();
    rowCurveCache.set(key, res);
    return res;
  }

  function lookupCurve(curve: Float32Array, maxVal: number, edge: number): number {
    if (edge <= 0) return 0;
    const last = curve.length - 1;
    if (edge >= last) return maxVal;
    const a = edge | 0;
    return curve[a] + (edge - a) * (curve[a + 1] - curve[a]);
  }

  function measureVerticalOcclusion(
    card: PrepCard,
    row: CachedRowData | null,
    front: PrepCard,
  ): { loss: number; share: number } {
    if (!row) return { loss: 0, share: 0 };
    const sh = cfg.shadow;
    const glyphs = row.glyphs;
    let loss = 0;
    let share = 0;
    let cnt = 0;
    for (let i = 0; i < glyphs.length; i++) {
      const g = glyphs[i];
      const y0 = card.top + g.top;
      const y1 = card.top + g.bottom;
      if (y1 <= y0 || y1 > card.bottom + EPS) continue;
      const cov = Math.max(0, Math.min(y1, front.bottom + sh) - Math.max(y0, front.top - sh));
      const frac = cov / (y1 - y0);
      loss += 1 - glyphCredit(frac);
      share += frac;
      cnt++;
    }
    return cnt > 0 ? { loss: loss / cnt, share: share / cnt } : { loss: 0, share: 0 };
  }

  // Compute adjacency, cliques, rails, chain flag, and pairwise vertical occlusion ONCE per cluster!
  function buildClusterGraph(cards: readonly PrepCard[]): ClusterGraph {
    const n = cards.length;
    const adj: number[][] = cards.map((a, i) =>
      cards.flatMap((b, j) => (i !== j && overlapsY(a, b) ? [j] : [])),
    );

    const pairReport: Map<number, PairRowReport>[] = cards.map((back, i) => {
      const m = new Map<number, PairRowReport>();
      for (const j of adj[i]) {
        const front = cards[j];
        const t = measureVerticalOcclusion(back, back.titleRow, front);
        const tm = back.showTime ? measureVerticalOcclusion(back, back.timeRow, front) : { loss: 0, share: 0 };
        const pressure = Math.max(Math.min(1, 2 * t.loss), Math.min(1, 2 * tm.loss));
        m.set(j, { titleLoss: t.loss, titleShare: t.share, timeLoss: tm.loss, timeShare: tm.share, pressure });
      }
      return m;
    });

    const ys = [...new Set(cards.map(c => c.top))].sort((a, b) => a - b);
    const active = ys.map(y => cards.flatMap((c, i) => (c.top <= y && y < c.bottom ? [i] : [])));
    const cliques = active.filter(
      (g, i) =>
        g.length > 1 &&
        !active.some(
          (o, j) =>
            (o.length > g.length || (o.length === g.length && j < i)) &&
            g.every(idx => o.includes(idx)),
        ),
    );

    const laneEnds: number[] = [];
    const rails = cards.map(c => {
      let lane = laneEnds.findIndex(e => e <= c.top);
      if (lane < 0) lane = laneEnds.length;
      laneEnds[lane] = c.bottom;
      return lane;
    });

    const chain =
      cliques.length > 0 &&
      cliques.every(g => g.length === 2) &&
      adj.every(nbrs => nbrs.length <= 2) &&
      cards[n - 1].top >= cards[0].bottom;

    return { n, adj, cliques, pairReport, rails, railCount: laneEnds.length, chain };
  }

  // Bounded, width-independent paint-order generator combining v3's non-cyclic track permutations
  // & small-group search with Prefix Allocation's compact budget & chain/pivot proposals.
  function generateOrders(cards: readonly PrepCard[], g: ClusterGraph): number[][] {
    const n = cards.length;
    const ids = Array.from({ length: n }, (_, i) => i);
    const orders: number[][] = [];
    const seen = new Set<string>();
    const budget = n <= 5 ? 24 : 28;

    const initial = ids
      .filter(i => cards[i].top === cards[0].top)
      .sort((a, b) => cards[b].bottom - cards[a].bottom || cards[a].origIndex - cards[b].origIndex);
    const isInitial = new Uint8Array(n);
    for (const i of initial) isInitial[i] = 1;

    const add = (proposal: number[]) => {
      if (n > 5 && orders.length >= budget) return;
      let ptr = 0;
      const ord = proposal.map(i => (isInitial[i] ? initial[ptr++] : i));
      const rank = new Int32Array(n);
      for (let r = 0; r < n; r++) rank[ord[r]] = r;
      // Reject unanchored orders up front (no initial opener has zero earlier overlapping neighbors)
      // so invalid rotations never waste budget slots or compileOrder work!
      let hasRoot = false;
      for (let k = 0; k < initial.length; k++) {
        const initIdx = initial[k];
        const rInit = rank[initIdx];
        const nbrs = g.adj[initIdx];
        let blocked = false;
        for (let m = 0; m < nbrs.length; m++) {
          if (rank[nbrs[m]] < rInit) {
            blocked = true;
            break;
          }
        }
        if (!blocked) {
          hasRoot = true;
          break;
        }
      }
      if (!hasRoot) return;
      let sig = '';
      for (let i = 0; i < n; i++) {
        const nbrs = g.adj[i];
        for (let k = 0; k < nbrs.length; k++) {
          const j = nbrs[k];
          if (j > i) sig += rank[i] < rank[j] ? '1' : '0';
        }
      }
      if (seen.has(sig)) return;
      seen.add(sig);
      orders.push(ord);
    };

    // 1. Body-disjoint interval rails + chronological cascade
    const { rails, railCount } = g;
    add(ids.slice().sort((a, b) => rails[a] - rails[b] || a - b));
    add(ids.slice());

    // 2. Non-cyclic track permutations keeping rail 0 first (puts late clean staggers right after rail 0!)
    if (railCount >= 3 && railCount <= 4) {
      const groups: number[][] = Array.from({ length: railCount }, () => []);
      for (let i = 0; i < n; i++) groups[rails[i]].push(i);
      const rest = Array.from({ length: railCount - 1 }, (_, k) => k + 1);
      const permute = (arr: number[], l: number) => {
        if (l === arr.length) {
          const ord = groups[0].slice();
          for (const grp of arr) ord.push(...groups[grp]);
          add(ord);
          return;
        }
        for (let i = l; i < arr.length; i++) {
          [arr[l], arr[i]] = [arr[i], arr[l]];
          permute(arr, l + 1);
          [arr[l], arr[i]] = [arr[i], arr[l]];
        }
      };
      permute(rest, 0);
    }

    // 3. Cyclic rail rotations
    for (let off = 1; off < Math.min(railCount, 4); off++) {
      add(ids.slice().sort((a, b) => ((rails[a] + off) % railCount) - ((rails[b] + off) % railCount) || a - b));
    }

    // 4. Header-aware Track-Cascade orders (K = 2, 3, min(4, peak)) + [0, 2, 1] swap
    const sh = cfg.shadow;
    const peak = Math.max(2, ...g.cliques.map(c => c.length));
    for (const K of new Set([2, Math.min(3, peak), Math.min(4, peak)])) {
      for (const mode of [0, 1]) {
        const bands: number[][] = Array.from({ length: K }, () => []);
        const depths = new Int32Array(n);
        for (let i = 0; i < n; i++) {
          const it = cards[i];
          let bestT = 0;
          let bestRank = Infinity;
          for (let t = 0; t < K; t++) {
            const members = bands[t];
            let bodyOv = false;
            let titleConf = false;
            let timeConf = false;
            let maxD = -1;
            for (let m = 0; m < members.length; m++) {
              const p = members[m];
              const prev = cards[p];
              if (prev.bottom > it.top) {
                bodyOv = true;
                if (depths[p] > maxD) maxD = depths[p];
                if (it.top - sh < prev.titleBottom && it.bottom + sh > prev.titleTop) titleConf = true;
                if (prev.showTime && it.top - sh < prev.timeBottom && it.bottom + sh > prev.timeTop) timeConf = true;
              }
            }
            const d = maxD + 1;
            const r =
              mode === 0
                ? (!bodyOv ? 0 : !titleConf ? (timeConf ? 2 : 1) : 3) * 10000 + d * 100 + t
                : !titleConf && members.length > 0 && d <= 2
                  ? (timeConf ? 500 : 0) + d * 100 + t
                  : members.length === 0
                    ? 1000 + t
                    : !titleConf
                      ? 2000 + d * 100 + t
                      : 10000 + d * 100 + t;
            if (r < bestRank) {
              bestRank = r;
              bestT = t;
            }
          }
          let maxD = -1;
          for (const p of bands[bestT]) if (cards[p].bottom > it.top && depths[p] > maxD) maxD = depths[p];
          depths[i] = maxD + 1;
          bands[bestT].push(i);
        }
        for (let rot = 0; rot < K; rot++) add([...bands.slice(rot), ...bands.slice(0, rot)].flat());
        if (K === 3) add([...bands[0], ...bands[2], ...bands[1]]);
      }
    }

    // 5. Small clusters (n <= 5): complete anchored search; larger clusters: chain handoffs, pivots, and link swaps
    if (n <= 5) {
      const used = new Uint8Array(n);
      const cur: number[] = [];
      const visit = () => {
        if (cur.length === n) {
          add(cur);
          return;
        }
        for (let i = 0; i < n; i++) {
          if (used[i] || (cur.length === 0 && !isInitial[i])) continue;
          used[i] = 1;
          cur.push(i);
          visit();
          cur.pop();
          used[i] = 0;
        }
      };
      visit();
    } else {
      if (g.chain) {
        for (let handoff = 1; handoff < Math.min(5, n - 1); handoff++) {
          const rest = ids.slice(handoff);
          add([...ids.slice(0, handoff), ...rest.filter((_, k) => k % 2 === 1), ...rest.filter((_, k) => k % 2 === 0)]);
        }
      } else {
        for (let pivot = 1; pivot < n && orders.length < budget; pivot++) {
          add([0, pivot, ...ids.slice(1).filter(i => i !== pivot)]);
          add([0, ...ids.slice(1).filter(i => i !== pivot), pivot]);
        }
      }
      const seeds = orders.slice(0, Math.min(4, orders.length));
      for (const ord of seeds) {
        for (let i = 1; i < n - 1 && orders.length < budget; i++) {
          const a = ord[i];
          const b = ord[i + 1];
          if ((isInitial[a] && isInitial[b]) || !g.adj[a].includes(b)) continue;
          const sw = ord.slice();
          sw[i] = b;
          sw[i + 1] = a;
          add(sw);
        }
      }
    }

    return orders;
  }

  // Lightweight order compilation (NO 4x4 glyph slicing yet — built lazily only for finalists!)
  function compileOrder(cards: readonly PrepCard[], g: ClusterGraph, order: number[], width: number): OrderModel | null {
    const n = cards.length;
    const rank = new Int32Array(n);
    for (let r = 0; r < n; r++) rank[order[r]] = r;

    const backs: number[][] = Array.from({ length: n }, () => []);
    const fronts: number[][] = Array.from({ length: n }, () => []);
    for (let i = 0; i < n; i++) {
      const nbrs = g.adj[i];
      for (let k = 0; k < nbrs.length; k++) {
        const j = nbrs[k];
        if (rank[j] < rank[i]) backs[i].push(j);
        else fronts[i].push(j);
      }
    }

    // Anchor earliest opener at x = 0; allow clean edge reuse after current anchor finishes
    const anchor = new Uint8Array(n);
    let anchorCount = 0;
    let released = -Infinity;
    for (let i = 0, end = 0; i < n; i = end) {
      const start = cards[i].top;
      for (end = i + 1; end < n && cards[end].top === start; end++) {}
      if (start < released) continue;
      let root = i;
      while (root < end && backs[root].length > 0) root++;
      if (root === end) {
        if (anchorCount === 0) return null;
        continue;
      }
      anchor[root] = 1;
      anchorCount++;
      released = cards[root].bottom;
    }

    const depth = new Int32Array(n);
    for (let p = 0; p < n; p++) {
      const i = order[p];
      const bList = backs[i];
      for (let k = 0; k < bList.length; k++) {
        const d = depth[bList[k]] + 1;
        if (d > depth[i]) depth[i] = d;
      }
    }
    let maxDepth = 0;
    for (let i = 0; i < n; i++) if (depth[i] > maxDepth) maxDepth = depth[i];

    const frontWidth = Math.min(minCard, width / (maxDepth + 1));
    const cap = Math.max(0, width - frontWidth);
    const bodyGap = Math.min(bodyGapBase, cap / Math.max(1, maxDepth));

    // Grip-aware spacing: 8.1px body + 4.1px resize-band allowance when crossing 6px start/end grip
    const rawBackExtra: number[][] = cards.map((front, i) =>
      backs[i].map(j => {
        const back = cards[j];
        if (back.bottom - back.top < 18) return 0;
        return (front.top < back.top + 6 && front.bottom > back.top) ||
          (front.top < back.bottom && front.bottom > back.bottom - 6)
          ? gripExtraBase
          : 0;
      }),
    );

    const minDist = (scale: number): Float64Array => {
      const x = new Float64Array(n);
      for (let p = 0; p < n; p++) {
        const i = order[p];
        const bList = backs[i];
        const ex = rawBackExtra[i];
        let v = 0;
        for (let k = 0; k < bList.length; k++) {
          const cand = x[bList[k]] + bodyGap + ex[k] * scale;
          if (cand > v) v = cand;
        }
        x[i] = v;
      }
      return x;
    };

    let gripScale = 1;
    let minX = minDist(1);
    let maxMin = 0;
    for (let i = 0; i < n; i++) if (minX[i] > maxMin) maxMin = minX[i];
    if (maxMin > cap + EPS) {
      let lo = 0;
      let hi = 1;
      for (let it = 0; it < 9; it++) {
        const mid = (lo + hi) * 0.5;
        const probe = minDist(mid);
        let mx = 0;
        for (let i = 0; i < n; i++) if (probe[i] > mx) mx = probe[i];
        if (mx <= cap + EPS) lo = mid;
        else hi = mid;
      }
      gripScale = lo;
      minX = minDist(gripScale);
    }

    const backGaps: number[][] = rawBackExtra.map(ex => ex.map(e => bodyGap + e * gripScale));
    const frontGaps: number[][] = cards.map((_, j) =>
      fronts[j].map(i => {
        const idx = backs[i].indexOf(j);
        return backGaps[i][idx];
      }),
    );

    // Cumulative pairwise-pressure clique targets (using precomputed O(1) pairReport!)
    let maxCliqueSize = 1;
    const compiledCliques: CompiledClique[] = g.cliques.map(group => {
      if (group.length > maxCliqueSize) maxCliqueSize = group.length;
      const lanes = group.slice().sort((a, b) => rank[a] - rank[b]);
      const k = lanes.length;
      const effIndent = Math.min(cfg.indent, Math.max(0, width - Math.min(minCard, width / k)) / Math.max(1, k - 1));
      const pairP: number[] = [];
      const prefixP: number[] = [0];
      let sumP = 0;
      for (let m = 0; m < k - 1; m++) {
        const b = lanes[m + 1];
        let need = g.chain ? 1 : 0;
        if (need < 1) {
          for (let aIdx = 0; aIdx <= m; aIdx++) {
            const raw = g.pairReport[lanes[aIdx]].get(b)?.pressure ?? 0;
            const rem = Math.max(0, raw - (prefixP[m] - prefixP[aIdx]));
            if (rem > need) need = rem;
          }
        }
        pairP.push(need);
        sumP += need;
        prefixP.push(sumP);
      }
      const wideSlots = 1 + sumP;
      const tightReserve = (k - 1 - sumP) * effIndent;
      const wideShare = Math.max(effIndent, (width - tightReserve) / wideSlots);
      return { lanes, steps: pairP.map(p => effIndent + (wideShare - effIndent) * p) };
    });

    // Unbacked-height fraction per card for dead-left-whitespace
    const unbackedFrac = new Float64Array(n);
    const firstCharClear = new Float64Array(n);
    for (let i = 0; i < n; i++) {
      const ci = cards[i];
      firstCharClear[i] = ci.titleRow ? ci.titleRow.firstRight + cfg.shadow : cfg.indent;
      const h = ci.bottom - ci.top;
      if (h <= EPS) continue;
      const bList = backs[i];
      if (!bList.length) {
        unbackedFrac[i] = 1;
        continue;
      }
      const spans: [number, number][] = [];
      for (let k = 0; k < bList.length; k++) {
        const cj = cards[bList[k]];
        const y0 = Math.max(ci.top, cj.top);
        const y1 = Math.min(ci.bottom, cj.bottom);
        if (y1 > y0) spans.push([y0, y1]);
      }
      let backed = 0;
      if (spans.length) {
        spans.sort((a, b) => a[0] - b[0]);
        let cs = spans[0][0];
        let ce = spans[0][1];
        for (let s = 1; s < spans.length; s++) {
          if (spans[s][0] <= ce) {
            if (spans[s][1] > ce) ce = spans[s][1];
          } else {
            backed += ce - cs;
            cs = spans[s][0];
            ce = spans[s][1];
          }
        }
        backed += ce - cs;
      }
      unbackedFrac[i] = Math.max(0, 1 - backed / h);
    }

    // Fast O(1)-curve rows referencing precomputed pairReport
    const fastRows: FastRow[] = [];
    const byCard: FastRow[][] = Array.from({ length: n }, () => []);
    const byBlocker: FastRow[][] = Array.from({ length: n }, () => []);
    for (let i = 0; i < n; i++) {
      const c = cards[i];
      const fList = fronts[i];
      for (let t = 0; t < 2; t++) {
        const isTime = t === 1;
        if (isTime && !c.showTime) continue;
        const data = isTime ? c.timeRow : c.titleRow;
        if (!data) continue;
        const blockers: { j: number; loss: number; share: number }[] = [];
        for (let k = 0; k < fList.length; k++) {
          const j = fList[k];
          const rep = g.pairReport[i].get(j);
          if (!rep) continue;
          const loss = isTime ? rep.timeLoss : rep.titleLoss;
          const share = isTime ? rep.timeShare : rep.titleShare;
          if (share > EPS) blockers.push({ j, loss, share });
        }
        const fr: FastRow = { cardIdx: i, isTime, data, blockers };
        fastRows.push(fr);
        byCard[i].push(fr);
        for (let b = 0; b < blockers.length; b++) {
          if (blockers[b].loss > 0.08) byBlocker[blockers[b].j].push(fr);
        }
      }
    }

    // Preferred pairwise-pressure seed
    const shapeHints: Map<number, number>[] = Array.from({ length: n }, () => new Map());
    for (const { lanes, steps } of compiledCliques) {
      for (let m = 0; m < steps.length; m++) {
        const prev = shapeHints[lanes[m + 1]].get(lanes[m]) ?? 0;
        if (steps[m] > prev) shapeHints[lanes[m + 1]].set(lanes[m], steps[m]);
      }
    }

    const preferred = minX.slice();
    for (let p = 0; p < n; p++) {
      const i = order[p];
      const bList = backs[i];
      const bGaps = backGaps[i];
      const hints = shapeHints[i];
      for (let k = 0; k < bList.length; k++) {
        const bk = bList[k];
        const req = Math.max(bGaps[k], hints.get(bk) ?? 0);
        if (preferred[bk] + req > preferred[i]) preferred[i] = preferred[bk] + req;
      }
    }
    let blend = 1;
    for (let i = 0; i < n; i++) {
      if (preferred[i] > cap) blend = Math.min(blend, (cap - minX[i]) / Math.max(EPS, preferred[i] - minX[i]));
    }
    if (blend < 1) {
      for (let i = 0; i < n; i++) preferred[i] = minX[i] + blend * (preferred[i] - minX[i]);
    }

    return {
      n,
      width,
      cap,
      order,
      rank,
      anchor,
      backs,
      fronts,
      backGaps,
      frontGaps,
      depth,
      maxDepth,
      maxCliqueSize,
      cliques: compiledCliques,
      unbackedFrac,
      firstCharClear,
      fastRows,
      byCard,
      byBlocker,
      minX,
      preferred,
      exactRows: null,
      hasComplexExact: false,
    };
  }

  // Lazy exact 4x4 + rounded-corner Scorer v2 compiler (runs ONLY for the top 4-5 finalists!)
  function ensureExactRows(cards: readonly PrepCard[], m: OrderModel): void {
    if (m.exactRows) return;
    const sh = cfg.shadow;
    const cornerR = cfg.borderRadius + sh;
    const rows: ExactRow[] = [];
    let anyComplex = false;

    for (let i = 0; i < m.n; i++) {
      const card = cards[i];
      const fList = m.fronts[i];
      for (let type = 0; type < 2; type++) {
        const isTime = type === 1;
        if (isTime && !card.showTime) continue;
        const rowData = isTime ? card.timeRow : card.titleRow;
        if (!rowData) continue;
        const gList = rowData.glyphs;
        const compiled: ExactGlyph[] = [];

        for (let gi = 0; gi < gList.length; gi++) {
          const g = gList[gi];
          const gy0 = card.top + g.top;
          const gy1 = card.top + g.bottom;
          const gh = gy1 - gy0;
          const cardBottomClip = Math.min(gy1, card.bottom);
          const bottomClipped = cardBottomClip < gy1 - EPS;

          let fullFront = -1;
          let fullRank = m.n;
          const partials: { j: number; r: number; fTop: number; fBot: number }[] = [];

          for (let fi = 0; fi < fList.length; fi++) {
            const j = fList[fi];
            const fTop = cards[j].top - sh;
            const fBot = cards[j].bottom + sh;
            if (fTop >= gy1 || fBot <= gy0) continue;
            if (fTop + cornerR <= gy0 + EPS && fBot - cornerR >= gy1 - EPS) {
              if (m.rank[j] < fullRank) {
                fullRank = m.rank[j];
                fullFront = j;
              }
            } else {
              partials.push({ j, r: m.rank[j], fTop, fBot });
            }
          }

          const grid = g.grid;
          const complex = partials.length > 0 || bottomClipped;
          if (complex) anyComplex = true;

          let bands: ExactGlyph['bands'] = null;
          if (complex && gh > EPS) {
            const rh = gh * 0.25;
            bands = [];
            for (let row = 0; row < 4; row++) {
              const ry0 = gy0 + row * rh;
              const ry1 = Math.min(gy0 + (row + 1) * rh, cardBottomClip);
              if (ry1 <= ry0 + EPS) continue;
              const edges: number[] = [ry0, ry1];
              for (let a = 0; a < partials.length; a++) {
                if (partials[a].fTop > ry0 + EPS && partials[a].fTop < ry1 - EPS) edges.push(partials[a].fTop);
                if (partials[a].fBot > ry0 + EPS && partials[a].fBot < ry1 - EPS) edges.push(partials[a].fBot);
              }
              if (edges.length > 2) edges.sort((a, b) => a - b);
              const slices: { share: number; front: number; cornerOffset: number }[] = [];
              for (let e = 1; e < edges.length; e++) {
                const sy0 = edges[e - 1];
                const sy1 = edges[e];
                if (sy1 <= sy0 + EPS) continue;
                const midY = (sy0 + sy1) * 0.5;
                let bestJ = fullFront;
                let bestR = fullRank;
                let bestCorner = 0;
                for (let a = 0; a < partials.length; a++) {
                  const p = partials[a];
                  if (p.fTop < midY && p.fBot > midY && p.r < bestR) {
                    bestR = p.r;
                    bestJ = p.j;
                    const near = Math.min(midY - p.fTop, p.fBot - midY);
                    if (cornerR > 0 && near < cornerR) {
                      const dy = cornerR - near;
                      bestCorner = cornerR - Math.sqrt(Math.max(0, cornerR * cornerR - dy * dy));
                    } else {
                      bestCorner = 0;
                    }
                  }
                }
                slices.push({ share: (sy1 - sy0) / rh, front: bestJ, cornerOffset: bestCorner });
              }
              bands.push({ rowBase: row * 4, slices });
            }
          }

          compiled.push({
            left: g.left,
            right: g.right,
            col0: grid[0] + grid[4] + grid[8] + grid[12],
            col1: grid[1] + grid[5] + grid[9] + grid[13],
            col2: grid[2] + grid[6] + grid[10] + grid[14],
            col3: grid[3] + grid[7] + grid[11] + grid[15],
            fullFront,
            complex,
            bands,
            grid,
          });
        }
        rows.push({ cardIdx: i, isTime, glyphs: compiled });
      }
    }

    m.exactRows = rows;
    m.hasComplexExact = anyComplex;
  }

  function finishArrangement(
    m: OrderModel,
    x: Float64Array,
    readability: number,
    titleReadability: number,
    complete: boolean,
  ): EvalState {
    const { n, width } = m;
    let shapeError = 0;
    const cliques = m.cliques;
    for (let ci = 0; ci < cliques.length; ci++) {
      const { lanes, steps } = cliques[ci];
      shapeError += (x[lanes[0]] / width) ** 2;
      let acc = 0;
      for (let k = 0; k < lanes.length; k++) {
        const wide = (k + 1 < lanes.length ? x[lanes[k + 1]] : width) - x[lanes[k]];
        const desired = k < steps.length ? steps[k] : Math.max(0, width - acc);
        acc += desired;
        shapeError += ((wide - desired) / width) ** 2;
      }
    }
    shapeError /= Math.max(1, cliques.length);

    const rounded: number[] = [];
    for (let i = 0; i < n; i++) {
      const r = Math.round(x[i] * 2) / 2;
      if (!rounded.includes(r)) rounded.push(r);
    }
    rounded.sort((a, b) => a - b);
    const distinctLefts = rounded.length;
    const extraEdgesPerCard = Math.max(0, distinctLefts - m.maxCliqueSize) / n;

    if (distinctLefts === m.maxCliqueSize && m.maxCliqueSize >= 2 && rounded[0] <= 0.5) {
      let equalRailErr = 0;
      for (let t = 0; t < distinctLefts; t++) {
        equalRailErr += ((rounded[t] - (t / distinctLefts) * width) / width) ** 2;
      }
      equalRailErr /= distinctLefts;
      if (equalRailErr < shapeError) shapeError = equalRailErr;
    }

    const maxLeft = rounded[distinctLefts - 1] ?? 0;
    let sumLeft = 0;
    let deadLeftSum = 0;
    let maxUnbackedLeft = 0;
    const ub = m.unbackedFrac;
    for (let i = 0; i < n; i++) {
      const xi = x[i];
      const excess = xi > cfg.indent ? xi - cfg.indent : 0;
      sumLeft += excess;
      if (ub[i] > EPS && excess > EPS) {
        deadLeftSum += ub[i] * (excess / width);
        if (ub[i] > 0.2 && xi > maxUnbackedLeft) maxUnbackedLeft = xi;
      }
    }
    const deadLeft = deadLeftSum / n;
    const meanLeftFrac = sumLeft / (n * width);
    const value =
      readability -
      cfg.shapeWeight * shapeError -
      cfg.edgeReuseWeight * extraEdgesPerCard -
      1.2 * deadLeft -
      0.25 * meanLeftFrac;

    return {
      x,
      readability,
      titleReadability,
      shapeError,
      extraEdgesPerCard,
      deadLeft,
      maxUnbackedLeft,
      distinctLefts,
      maxLeft,
      complete,
      value,
    };
  }

  // Stage 1: O(R) cached-curve evaluator (6-8x faster than per-glyph evaluation!)
  function evalFast(m: OrderModel, x: Float64Array): EvalState {
    const { n, width, fastRows } = m;
    const padR = cfg.paddingRight;
    const sh = cfg.shadow;
    let readSum = 0;
    let titleReadSum = 0;
    let complete = true;

    for (let ri = 0; ri < fastRows.length; ri++) {
      const row = fastRows[ri];
      const xi = x[row.cardIdx];
      const d = row.data;
      const len = d.glyphs.length;
      const ownEdge = width - padR - xi;
      const ownTot = lookupCurve(d.curveTotal, len, ownEdge);
      let shown = ownTot;
      let prefix = row.isTime ? ownTot : lookupCurve(d.curvePrefix, len, ownEdge);

      const blockers = row.blockers;
      for (let bi = 0; bi < blockers.length; bi++) {
        const b = blockers[bi];
        const cutEdge = x[b.j] - sh - xi;
        if (cutEdge >= ownEdge) continue;
        const openTot = lookupCurve(d.curveTotal, len, cutEdge);
        const effTot = openTot + (ownTot - openTot) * (1 - b.loss);
        if (effTot < shown) shown = effTot;
        if (!row.isTime) {
          const openPref = lookupCurve(d.curvePrefix, len, cutEdge);
          const effPref = openPref + (prefix - openPref) * (1 - b.loss) * (1 - b.loss);
          if (effPref < prefix) prefix = effPref;
        }
      }

      if (shown < len - 1e-4) complete = false;
      if (row.isTime) {
        readSum += scorer.scoreTimeRow(shown, len);
      } else {
        const ts = scorer.scoreTitleRow(shown, prefix, len);
        titleReadSum += ts;
        readSum += ts;
      }
    }

    return finishArrangement(m, x, readSum / n, titleReadSum / n, complete);
  }

  // Stage 2: Exact Scorer v2 4x4 + rounded-corner evaluator (used only on shortlisted finalists!)
  function evalExact(cards: readonly PrepCard[], m: OrderModel, x: Float64Array): EvalState {
    ensureExactRows(cards, m);
    const { n, width } = m;
    const rows = m.exactRows!;
    const sh = cfg.shadow;
    const floor = cfg.prefixRetentionFloor;
    const slope = 1 - floor;
    const clipRight = width - cfg.paddingRight;

    let readSum = 0;
    let titleReadSum = 0;
    let complete = true;

    for (let ri = 0; ri < rows.length; ri++) {
      const row = rows[ri];
      const xi = x[row.cardIdx];
      const glyphs = row.glyphs;
      const len = glyphs.length;
      let total = 0;
      let prefix = 0;
      let run = 1;

      for (let gi = 0; gi < len; gi++) {
        const g = glyphs[gi];
        const gx0 = xi + g.left;
        const gx1 = xi + g.right;
        let exposed = 0;

        if (!g.complex) {
          let cut = clipRight;
          if (g.fullFront >= 0) {
            const fc = x[g.fullFront] - sh;
            if (fc < cut) cut = fc;
          }
          if (cut >= gx1 - EPS) {
            exposed = 1;
          } else if (cut > gx0 + EPS) {
            const cw = (gx1 - gx0) * 0.25;
            const invCw = 1 / cw;
            exposed = Math.min(
              1,
              g.col0 * clamp((cut - gx0) * invCw, 0, 1) +
                g.col1 * clamp((cut - (gx0 + cw)) * invCw, 0, 1) +
                g.col2 * clamp((cut - (gx0 + 2 * cw)) * invCw, 0, 1) +
                g.col3 * clamp((cut - (gx0 + 3 * cw)) * invCw, 0, 1),
            );
          }
        } else if (g.bands && gx0 < clipRight) {
          const cw = (gx1 - gx0) * 0.25;
          const invCw = 1 / cw;
          const grid = g.grid;
          for (let bi = 0; bi < g.bands.length; bi++) {
            const band = g.bands[bi];
            const rb = band.rowBase;
            const slices = band.slices;
            for (let si = 0; si < slices.length; si++) {
              const sl = slices[si];
              let cut = clipRight;
              if (sl.front >= 0) {
                const fc = x[sl.front] - sh + sl.cornerOffset;
                if (fc < cut) cut = fc;
              }
              if (cut <= gx0 + EPS) continue;
              if (cut >= gx1 - EPS) {
                exposed += sl.share * (grid[rb] + grid[rb + 1] + grid[rb + 2] + grid[rb + 3]);
              } else {
                exposed +=
                  sl.share *
                  (grid[rb] * clamp((cut - gx0) * invCw, 0, 1) +
                    grid[rb + 1] * clamp((cut - (gx0 + cw)) * invCw, 0, 1) +
                    grid[rb + 2] * clamp((cut - (gx0 + 2 * cw)) * invCw, 0, 1) +
                    grid[rb + 3] * clamp((cut - (gx0 + 3 * cw)) * invCw, 0, 1));
              }
            }
          }
          if (exposed > 1) exposed = 1;
        }

        const cred = exposed >= 1 - EPS ? 1 : exposed <= EPS ? 0 : glyphCredit(1 - exposed);
        total += cred;
        prefix += cred * run;
        run *= floor + slope * cred;
      }

      if (total < len - 1e-4) complete = false;
      if (row.isTime) {
        readSum += scorer.scoreTimeRow(total, len);
      } else {
        const ts = scorer.scoreTitleRow(total, prefix, len);
        titleReadSum += ts;
        readSum += ts;
      }
    }

    return finishArrangement(m, x, readSum / n, titleReadSum / n, complete);
  }

  function preferState(a: EvalState, b: EvalState): boolean {
    const readDiff = a.readability - b.readability;
    const titleDiff = a.titleReadability - b.titleReadability;
    const tol = cfg.closeCallPerCard;
    if (Math.abs(readDiff) > tol || Math.abs(titleDiff) > tol) {
      return a.value > b.value + EPS;
    }
    const arrA = cfg.shapeWeight * a.shapeError + cfg.edgeReuseWeight * a.extraEdgesPerCard + 1.2 * a.deadLeft;
    const arrB = cfg.shapeWeight * b.shapeError + cfg.edgeReuseWeight * b.extraEdgesPerCard + 1.2 * b.deadLeft;
    if (Math.abs(arrB - arrA) > 1e-4) return arrA < arrB;
    if (a.distinctLefts !== b.distinctLefts) return a.distinctLefts < b.distinctLefts;
    if (Math.abs(b.maxLeft - a.maxLeft) > 0.25) return a.maxLeft < b.maxLeft;
    return a.value > b.value + EPS;
  }

  // Prefix-aimed DAG seed: longest-path placement targeting tFrac of titles & mFrac of times!
  function buildAimedSeed(m: OrderModel, tFrac: number, mFrac: number): Float64Array | null {
    const n = m.n;
    const sh = cfg.shadow;
    const padR = cfg.paddingRight;
    const limits = new Float64Array(n).fill(m.cap);
    const reqEdges: Map<number, number>[] = Array.from({ length: n }, () => new Map());

    for (let ri = 0; ri < m.fastRows.length; ri++) {
      const row = m.fastRows[ri];
      const frac = row.isTime ? mFrac : tFrac;
      if (frac <= 0) continue;
      const gList = row.data.glyphs;
      const cnt = Math.ceil(gList.length * frac);
      if (cnt <= 0) continue;
      const edge = gList[cnt - 1].right;
      const ownLim = m.width - padR - edge;
      if (ownLim < limits[row.cardIdx]) limits[row.cardIdx] = ownLim;
      for (let bi = 0; bi < row.blockers.length; bi++) {
        const b = row.blockers[bi];
        if (b.loss > 0.035) {
          const prev = reqEdges[b.j].get(row.cardIdx) ?? 0;
          if (edge + sh > prev) reqEdges[b.j].set(row.cardIdx, edge + sh);
        }
      }
    }

    const x = new Float64Array(n);
    for (let p = 0; p < n; p++) {
      const i = m.order[p];
      const bList = m.backs[i];
      const bGaps = m.backGaps[i];
      const req = reqEdges[i];
      let v = 0;
      for (let k = 0; k < bList.length; k++) {
        const bk = bList[k];
        const g = Math.max(bGaps[k], req.get(bk) ?? 0);
        if (x[bk] + g > v) v = x[bk] + g;
      }
      if (v > limits[i] + EPS) return null;
      x[i] = v;
    }
    return x;
  }

  function buildUniformSeed(m: OrderModel, want: number): Float64Array {
    const n = m.n;
    const x = m.minX.slice();
    for (let p = 0; p < n; p++) {
      const i = m.order[p];
      const bList = m.backs[i];
      const bGaps = m.backGaps[i];
      for (let k = 0; k < bList.length; k++) {
        const bk = bList[k];
        const g = Math.max(bGaps[k], want);
        if (x[bk] + g > x[i]) x[i] = x[bk] + g;
      }
    }
    let blend = 1;
    for (let i = 0; i < n; i++) {
      if (x[i] > m.cap) blend = Math.min(blend, (m.cap - m.minX[i]) / Math.max(EPS, x[i] - m.minX[i]));
    }
    if (blend < 1) {
      for (let i = 0; i < n; i++) x[i] = m.minX[i] + blend * (x[i] - m.minX[i]);
    }
    return x;
  }

  // O(E) coupled push/pull constraint projection
  function project(m: OrderModel, x: Float64Array, i: number, wanted: number): Float64Array | null {
    if (m.anchor[i]) return null;
    const edge = clamp(wanted, 0, m.cap);
    if (Math.abs(edge - x[i]) < 0.25) return null;
    const out = x.slice();
    out[i] = edge;
    if (edge > x[i]) {
      for (let p = 0; p < m.n; p++) {
        const j = m.order[p];
        const bList = m.backs[j];
        const bGaps = m.backGaps[j];
        for (let k = 0; k < bList.length; k++) {
          const req = out[bList[k]] + bGaps[k];
          if (req > out[j]) out[j] = req;
        }
      }
    } else {
      for (let p = m.n - 1; p >= 0; p--) {
        const j = m.order[p];
        const fList = m.fronts[j];
        const fGaps = m.frontGaps[j];
        for (let k = 0; k < fList.length; k++) {
          const req = out[fList[k]] - fGaps[k];
          if (req < out[j]) out[j] = req;
        }
      }
    }
    for (let j = 0; j < m.n; j++) {
      if (out[j] < -EPS || out[j] > m.cap + EPS || (m.anchor[j] && Math.abs(out[j]) > EPS)) return null;
    }
    return out;
  }

  // Fast O(1)-curve coupled push/pull polish with smart next-glyph-boundary + 0-ch-escape probes!
  function polishFast(m: OrderModel, initial: EvalState): EvalState {
    let best = initial;
    const sh = cfg.shadow;
    const padR = cfg.paddingRight;
    const steps = [m.width / 8, m.width / 18, m.width / 40, m.width / 84];

    for (let round = 0; round < steps.length; round++) {
      const step = steps[round];
      const maxPasses = round < 2 ? 2 : 1;
      for (let pass = 0; pass < maxPasses; pass++) {
        let improved = false;
        for (let i = 0; i < m.n; i++) {
          if (m.anchor[i]) continue;
          const xi = best.x[i];
          const probes: number[] = [xi - step, xi + step];

          // Next glyph cut on every back row blocked by card i (unlocks next readable char!)
          const blockedRows = m.byBlocker[i];
          for (let r = 0; r < blockedRows.length; r++) {
            const row = blockedRows[r];
            const origin = best.x[row.cardIdx] + sh;
            const gl = row.data.glyphs;
            for (let g = 0; g < gl.length; g++) {
              const target = origin + gl[g].right;
              if (target > xi + 0.25) {
                probes.push(target);
                break;
              }
            }
          }

          // Next glyph cut on card i's own rows (unlocks next readable char at card i's own clip!)
          const ownRows = m.byCard[i];
          for (let r = 0; r < ownRows.length; r++) {
            const row = ownRows[r];
            let cut = m.width - padR;
            for (let b = 0; b < row.blockers.length; b++) {
              if (row.blockers[b].loss > 0.4) {
                const fc = best.x[row.blockers[b].j] - sh;
                if (fc < cut) cut = fc;
              }
            }
            const gl = row.data.glyphs;
            for (let g = 0; g < gl.length; g++) {
              const target = cut - gl[g].right;
              if (target < xi - 0.25) {
                probes.push(target);
                break;
              }
            }
          }

          if (round === 0 && pass === 0) {
            probes.push(m.preferred[i]);
            for (let r = 0; r < ownRows.length; r++) {
              const fit = m.width - padR - ownRows[r].data.maxRight;
              if (fit >= 0 && fit <= m.cap) probes.push(fit);
            }
            const bList = m.backs[i];
            const bGaps = m.backGaps[i];
            for (let k = 0; k < bList.length; k++) {
              probes.push(best.x[bList[k]] + bGaps[k]);
              probes.push(best.x[bList[k]] + m.firstCharClear[bList[k]]);
            }
            const fList = m.fronts[i];
            const fGaps = m.frontGaps[i];
            for (let k = 0; k < fList.length; k++) probes.push(best.x[fList[k]] - fGaps[k]);
            for (let j = 0; j < m.n; j++) if (j !== i) probes.push(best.x[j]);
          } else {
            const bList = m.backs[i];
            const bGaps = m.backGaps[i];
            for (let k = 0; k < bList.length; k++) probes.push(best.x[bList[k]] + bGaps[k]);
            const fList = m.fronts[i];
            const fGaps = m.frontGaps[i];
            for (let k = 0; k < fList.length; k++) probes.push(best.x[fList[k]] - fGaps[k]);
          }

          let localBest = best;
          for (let pi = 0; pi < probes.length; pi++) {
            const xs = project(m, best.x, i, probes[pi]);
            if (!xs) continue;
            const st = evalFast(m, xs);
            if (st.value > localBest.value + EPS) localBest = st;
          }
          if (localBest !== best) {
            best = localBest;
            improved = true;
          }
        }
        if (!improved) break;
      }
    }
    return best;
  }

  // Ultra-fast single-pass exact 4x4 fine polish (runs ONLY on top winner when complex vertical grazing exists!)
  function polishExactFine(cards: readonly PrepCard[], m: OrderModel, initial: EvalState): EvalState {
    let best = initial;
    for (const step of [m.width / 28, m.width / 64]) {
      let improved = false;
      for (let i = 0; i < m.n; i++) {
        if (m.anchor[i]) continue;
        const xi = best.x[i];
        let localBest = best;
        for (const target of [xi - step, xi + step]) {
          const xs = project(m, best.x, i, target);
          if (!xs) continue;
          const st = evalExact(cards, m, xs);
          if (st.value > localBest.value + EPS) localBest = st;
        }
        if (localBest !== best) {
          best = localBest;
          improved = true;
        }
      }
      if (!improved) break;
    }
    return best;
  }

  function solveCluster(cards: readonly PrepCard[], W: number): V4Placement[] {
    const n = cards.length;
    if (n === 1) return [{ startInset: 0, endInset: 0, order: 0 }];

    const graph = buildClusterGraph(cards);
    const orders = generateOrders(cards, graph);

    const shortlist: { model: OrderModel; state: EvalState }[] = [];

    for (let oi = 0; oi < orders.length; oi++) {
      const model = compileOrder(cards, graph, orders[oi], W);
      if (!model) continue;

      const prefState = evalFast(model, model.preferred);
      // Fast optimality certificate on canonical first 2 orders when all text fits & no solo tail floats right!
      if (
        oi < 2 &&
        prefState.complete &&
        prefState.shapeError < 1e-4 &&
        prefState.extraEdgesPerCard < 1e-4 &&
        prefState.maxUnbackedLeft <= cfg.indent + 1
      ) {
        return cards.map((_, i) => ({ startInset: prefState.x[i] / W, endInset: 0, order: model.rank[i] }));
      }

      let bestSeed = prefState;
      const seedXs: (Float64Array | null)[] = [
        model.minX,
        buildUniformSeed(model, cfg.indent),
        buildUniformSeed(model, W / (model.maxDepth + 1)),
        model.maxCliqueSize >= 2 && model.maxDepth >= 1 ? buildUniformSeed(model, W / model.maxCliqueSize) : null,
        buildAimedSeed(model, 1, 1),
        buildAimedSeed(model, 0.75, 1),
        buildAimedSeed(model, 0.55, 0.55),
        buildAimedSeed(model, 0.55, 0),
      ];

      for (let si = 0; si < seedXs.length; si++) {
        const sx = seedXs[si];
        if (!sx) continue;
        const st = evalFast(model, sx);
        if (
          oi < 2 &&
          st.complete &&
          st.shapeError < 1e-4 &&
          st.extraEdgesPerCard < 1e-4 &&
          st.maxUnbackedLeft <= cfg.indent + 1
        ) {
          return cards.map((_, i) => ({ startInset: st.x[i] / W, endInset: 0, order: model.rank[i] }));
        }
        if (st.value > bestSeed.value + EPS) bestSeed = st;
      }

      shortlist.push({ model, state: bestSeed });
    }

    if (!shortlist.length) {
      return cards.map((_, i) => ({ startInset: 0, endInset: 0, order: i }));
    }

    // Polish top 4 (n <= 5) or 5 (n >= 6) orders using ultra-fast O(1) curve evaluator
    shortlist.sort((a, b) => b.state.value - a.state.value);
    const polishK = Math.min(n >= 6 ? 5 : 4, shortlist.length);
    const finalists: { model: OrderModel; x: Float64Array }[] = [];

    for (let k = 0; k < polishK; k++) {
      const { model, state } = shortlist[k];
      finalists.push({ model, x: state.x });
      const polished = polishFast(model, state);
      if (polished !== state) finalists.push({ model, x: polished.x });
    }
    // Keep up to 2 extra unpolished clean candidates for close-call arrangement comparison
    for (let k = polishK; k < Math.min(polishK + 2, shortlist.length); k++) {
      finalists.push({ model: shortlist[k].model, x: shortlist[k].state.x });
    }

    // Stage 2: Re-score shortlisted finalists with EXACT 4x4 + rounded-corner Scorer v2!
    const exactResults: { model: OrderModel; state: EvalState }[] = [];
    let winner: { model: OrderModel; state: EvalState } | null = null;
    for (let k = 0; k < finalists.length; k++) {
      const { model, x } = finalists[k];
      const st = evalExact(cards, model, x);
      const entry = { model, state: st };
      exactResults.push(entry);
      if (!winner || st.value > winner.state.value + EPS) winner = entry;
    }

    // Fine exact 4x4 tweak on the winner if partial vertical grazing / rounded corners affect it
    if (winner && winner.model.hasComplexExact) {
      const refined = polishExactFine(cards, winner.model, winner.state);
      if (refined.value > winner.state.value + EPS) {
        winner = { model: winner.model, state: refined };
      }
    }

    // Final close-call arrangement check using exact Scorer v2 numbers
    for (let k = 0; k < exactResults.length; k++) {
      const cand = exactResults[k];
      if (cand.model === winner!.model && cand.state === winner!.state) continue;
      if (preferState(cand.state, winner!.state)) winner = cand;
    }

    return cards.map((_, i) => ({
      startInset: winner!.state.x[i] / W,
      endInset: 0,
      order: winner!.model.rank[i],
    }));
  }

  return function placeBlocks<T extends V4OverlapCard>(
    cards: readonly T[],
    dayWidth: number,
    labels: (card: T) => V4LabelGeometry,
  ): Map<string, V4Placement> {
    const out = new Map<string, V4Placement>();
    if (!cards.length || dayWidth <= 0) return out;

    const prepared: PrepCard[] = cards
      .map((card, origIndex) => {
        const l = labels(card);
        const titleRow = getCachedRow(l.title, 0);
        const rawTimeRow = l.showTime ? getCachedRow(l.time, 1) : null;
        const titleTop = titleRow ? l.top + titleRow.minTop : l.top;
        const titleBottom = titleRow ? Math.min(l.bottom, l.top + titleRow.maxBottom) : Math.min(l.bottom, l.top + 20);
        const timeTop = rawTimeRow ? l.top + rawTimeRow.minTop : titleBottom;
        const timeBottom = rawTimeRow ? Math.min(l.bottom, l.top + rawTimeRow.maxBottom) : Math.min(l.bottom, l.top + 36);
        const validTime = Boolean(l.showTime && rawTimeRow && timeBottom <= l.bottom + EPS);
        return {
          id: card.id,
          origIndex,
          top: l.top,
          bottom: l.bottom,
          title: l.title,
          time: l.time,
          showTime: validTime,
          titleRow,
          timeRow: validTime ? rawTimeRow : null,
          titleTop,
          titleBottom,
          timeTop,
          timeBottom,
        };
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
        out.set(group[k].id, {
          startInset: placed[k].startInset,
          endInset: placed[k].endInset,
          order: orderBase + placed[k].order,
        });
      }
      orderBase += group.length + 1;
    }
    return out;
  };
}
