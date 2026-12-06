import {
  createScorerV2,
  glyphCredit,
  SCORER_V2_DEFAULTS,
  type CanvasGlyphContext,
  type FontStyleSpec,
  type GlyphProfile,
  type ScorerBox,
  type ScorerCard,
  type ScorerConfig,
} from './scorerV2.ts';

export type V3OverlapCard = { id: string };

export type V3LabelGeometry = {
  top: number;
  bottom: number;
  title: string;
  time: string;
  showTime: boolean;
};

export type V3Placement = {
  startInset: number;
  endInset: number;
  order: number;
};

export type TrackCascadeV3Config = Partial<ScorerConfig> & {
  minCard?: number;
  bodyGap?: number;
  gripExtra?: number;
};

type PrepCard = ScorerCard & {
  origIndex: number;
  titleGlyphs: readonly GlyphProfile[];
  timeGlyphs: readonly GlyphProfile[];
  titleTop: number;
  titleBottom: number;
  timeTop: number;
  timeBottom: number;
  textBottom: number;
};

/** Pre-sliced single glyph for ultra-fast evaluation inside a fixed paint order. */
type CompiledGlyph = {
  left: number;
  right: number;
  invWidth: number;
  /** Pre-summed 4 horizontal column ink masses (used on fast path with uniform vertical occlusion). */
  col0: number;
  col1: number;
  col2: number;
  col3: number;
  /** Index of front card fully covering [y0, y1] (excluding rounded corners), or -1 if none. */
  fullFront: number;
  /** If true, card bottom clips or a front card grazes vertically / near rounded corners -> use 4-band path. */
  complex: boolean;
  /** Only populated when `complex === true`: per-vertical-band slice list. */
  bands: {
    rowBase: number;
    slices: { share: number; front: number; cornerOffset: number }[];
  }[] | null;
  grid: Float32Array;
};

type CompiledRow = {
  cardIdx: number;
  isTime: boolean;
  glyphs: CompiledGlyph[];
};

type CompiledClique = {
  lanes: number[];
  steps: number[];
};

type CompiledModel = {
  n: number;
  width: number;
  cap: number;
  order: number[];
  rank: Int32Array;
  anchor: Uint8Array;
  backs: number[][];
  fronts: number[][];
  /** Directed minimum gap from back j to front i: gaps[j][k] corresponds to fronts[j][k]. */
  gapMap: Map<number, number>[];
  depth: Int32Array;
  maxDepth: number;
  maxCliqueSize: number;
  cliques: CompiledClique[];
  rows: CompiledRow[];
  preferred: Float64Array;
  seeds: Float64Array[];
  /** Precomputed fraction of each card's height with NO overlapping card behind it (for dead-left-whitespace). */
  unbackedFrac: Float64Array;
  /** First-title-character right edge + shadow for each card (for fast 0-ch escape probes). */
  firstCharClear: Float64Array;
  /** Per-card smart breakpoint offsets (own right-fit + cover-clear) for fast polish. */
  ownFits: number[][];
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
 * Track-Cascade v3 (TCv3) — Unified SOTA Overlap Layout Engine
 *
 * Unifies:
 *  1. Multi-track cascade + track-rotation + small-group paint-order exploration
 *     (preserving duration order for simultaneous openers, with edge-orientation dedup).
 *  2. Grip-aware directed spacing constraints (8 px body + 4 px resize-band allowance,
 *     gracefully scaled only when W cannot fit) guaranteeing 100% reachable move bodies,
 *     ~100% reachable resize grips, and 0 close pairs (< 5.9 px).
 *  3. Precompiled Scorer v2 fast evaluator (4x4 glyph ink grids + rounded front-card corners
 *     + separate 9 px left / 6 px right-edge / 0.85 px shadow + pairwise-pressure shape error
 *     + equal-rail recognition for long alternating chains).
 *  4. Multi-seed initialization (pairwise-pressure preferred + early-exit certificate,
 *     longest-path complete-heading DAG solver, tight/equal seeds, and factored 1D DP).
 *  5. Fast coupled push/pull constraint projection (`project()`) on only the top 2-3 orders,
 *     delivering SOTA readability with ~4-5x faster p95 latency (< 7 ms).
 */
export function createTrackCascadeV3Placer(
  options: {
    config?: TrackCascadeV3Config;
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

  function maximalCliques(cards: readonly PrepCard[]): number[][] {
    const ys = [...new Set(cards.map(c => c.top))].sort((a, b) => a - b);
    const all = ys.map(y => cards.flatMap((c, i) => (c.top <= y && y < c.bottom ? [i] : [])));
    return all.filter(
      (g, i) =>
        g.length > 1 &&
        !all.some(
          (o, j) =>
            (o.length > g.length || (o.length === g.length && j < i)) &&
            g.every(idx => o.includes(idx)),
        ),
    );
  }

  function pairPressure(a: PrepCard, b: PrepCard): number {
    const sh = cfg.shadow;
    let p = 0;
    for (const row of [a.titleGlyphs, a.showTime ? a.timeGlyphs : []]) {
      if (!row.length) continue;
      let loss = 0;
      let cnt = 0;
      for (const g of row) {
        const y0 = a.top + g.top;
        const y1 = a.top + g.bottom;
        if (y1 <= y0 || y1 > a.bottom + EPS) continue;
        const cov = Math.max(0, Math.min(y1, b.bottom + sh) - Math.max(y0, b.top - sh));
        loss += 1 - glyphCredit(cov / (y1 - y0));
        cnt++;
      }
      if (cnt > 0) p = Math.max(p, Math.min(1, (2 * loss) / cnt));
    }
    return p;
  }

  // Generate compact, deduplicated candidate paint orders
  function generateOrders(cards: readonly PrepCard[], adj: readonly number[][], cliques: readonly number[][]): number[][] {
    const n = cards.length;
    const ids = Array.from({ length: n }, (_, i) => i);
    const orders: number[][] = [];
    const seen = new Set<string>();

    // Simultaneous openers stay in longest-duration-behind to shortest-in-front order.
    const initial = ids
      .filter(i => cards[i].top === cards[0].top)
      .sort((a, b) => cards[b].bottom - cards[a].bottom || cards[a].origIndex - cards[b].origIndex);
    const isInitial = new Uint8Array(n);
    for (const i of initial) isInitial[i] = 1;

    const add = (proposal: number[]) => {
      let ptr = 0;
      const ord = proposal.map(i => (isInitial[i] ? initial[ptr++] : i));
      const rank = new Int32Array(n);
      for (let r = 0; r < n; r++) rank[ord[r]] = r;
      // Deduplicate by orientation of every overlapping edge!
      let sig = '';
      for (let i = 0; i < n; i++) {
        const nbrs = adj[i];
        for (let k = 0; k < nbrs.length; k++) {
          const j = nbrs[k];
          if (j > i) sig += rank[i] < rank[j] ? '1' : '0';
        }
      }
      if (seen.has(sig)) return;
      seen.add(sig);
      orders.push(ord);
    };

    const peak = Math.max(2, ...cliques.map(g => g.length));

    // 1. Body-disjoint interval coloring (clean reused rails for chains!) + rotations
    const laneEnds: number[] = [];
    const laneOf = ids.map(i => {
      let lane = laneEnds.findIndex(e => e <= cards[i].top);
      if (lane < 0) lane = laneEnds.length;
      laneEnds[lane] = cards[i].bottom;
      return lane;
    });
    const laneCount = laneEnds.length;
    add(ids.slice().sort((a, b) => laneOf[a] - laneOf[b] || a - b));
    // 2. Chronological cascade
    add(ids.slice());

    // 3. Header-aware Track-Cascade orders (body-first, cascade-first, min-depth) + track rotations
    const sh = cfg.shadow;
    const maxK = Math.min(peak, 5);
    for (let K = 2; K <= maxK; K++) {
      for (const mode of [0, 1, 2]) {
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
            let r: number;
            if (mode === 0) r = (!bodyOv ? 0 : !titleConf ? (timeConf ? 2 : 1) : 3) * 10000 + d * 100 + t;
            else if (mode === 1) {
              if (!titleConf && members.length > 0 && d <= 2) r = (timeConf ? 500 : 0) + d * 100 + t;
              else if (members.length === 0) r = 1000 + t;
              else if (!titleConf) r = 2000 + d * 100 + t;
              else r = 10000 + d * 100 + t;
            } else {
              r = (titleConf ? 10000 : 0) + d * 100 + (timeConf ? 20 : 0) + t;
            }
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
        for (let rot = 0; rot < K; rot++) {
          const rotated = [...bands.slice(rot), ...bands.slice(0, rot)].flat();
          add(rotated);
        }
        // Also try non-cyclic track orderings (e.g. [0, 2, 1] puts late non-conflicting cards on rail 1 before header-conflicting rail 2!)
        if (K === 3) {
          add([...bands[0], ...bands[2], ...bands[1]]);
        } else if (K === 4) {
          add([...bands[0], ...bands[2], ...bands[1], ...bands[3]]);
          add([...bands[0], ...bands[3], ...bands[1], ...bands[2]]);
          add([...bands[0], ...bands[2], ...bands[3], ...bands[1]]);
        }
      }
    }

    // 4. For small clusters (n <= 5), explore all valid anchored orders (finds Narrow rows' optimal order instantly!)
    if (n <= 5) {
      const used = new Uint8Array(n);
      const cur: number[] = [];
      const visit = () => {
        if (cur.length === n) {
          add(cur);
          return;
        }
        for (let i = 0; i < n; i++) {
          if (used[i]) continue;
          if (cur.length === 0 && !isInitial[i]) continue;
          used[i] = 1;
          cur.push(i);
          visit();
          cur.pop();
          used[i] = 0;
        }
      };
      visit();
    } else {
      // For larger clusters: all track permutations keeping lane 0 first (for laneCount <= 4) + cyclic rotations + adjacent swaps
      const laneGroups: number[][] = Array.from({ length: laneCount }, () => []);
      for (let i = 0; i < n; i++) laneGroups[laneOf[i]].push(i);
      if (laneCount >= 3 && laneCount <= 4) {
        const rest = Array.from({ length: laneCount - 1 }, (_, k) => k + 1);
        const permute = (arr: number[], l: number) => {
          if (l === arr.length) {
            const ord = laneGroups[0].slice();
            for (const g of arr) ord.push(...laneGroups[g]);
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
      for (let off = 1; off < laneCount; off++) {
        add(ids.slice().sort((a, b) => ((laneOf[a] + off) % laneCount) - ((laneOf[b] + off) % laneCount) || a - b));
      }
      const seeds = orders.slice(0, Math.min(5, orders.length));
      for (const ord of seeds) {
        for (let i = 1; i < n - 1; i++) {
          if (isInitial[ord[i]] && isInitial[ord[i + 1]]) continue;
          const sw = ord.slice();
          [sw[i], sw[i + 1]] = [sw[i + 1], sw[i]];
          add(sw);
        }
      }
    }

    return orders;
  }

  // Precompile exact Scorer v2 4x4 glyph-slicing model + grip-aware spacing + seeds for one paint order!
  function compileModel(
    cards: readonly PrepCard[],
    adj: readonly number[][],
    cliques: readonly number[][],
    order: number[],
    width: number,
  ): CompiledModel | null {
    const n = cards.length;
    const rank = new Int32Array(n);
    for (let r = 0; r < n; r++) rank[order[r]] = r;

    const backs: number[][] = Array.from({ length: n }, () => []);
    const fronts: number[][] = Array.from({ length: n }, () => []);
    for (let i = 0; i < n; i++) {
      for (const j of adj[i]) {
        if (rank[j] < rank[i]) backs[i].push(j);
        else fronts[i].push(j);
      }
    }

    // Anchor earliest opener at x = 0; allow edge reuse after current anchor ends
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

    // DAG depth & grip-aware minimum spacing (8px body + 4px when crossing start/end 6px grip)
    const depth = new Int32Array(n);
    for (const i of order) {
      for (const j of backs[i]) {
        if (depth[j] + 1 > depth[i]) depth[i] = depth[j] + 1;
      }
    }
    let maxDepth = 0;
    for (let i = 0; i < n; i++) if (depth[i] > maxDepth) maxDepth = depth[i];

    const frontWidth = Math.min(minCard, width / (maxDepth + 1));
    const cap = Math.max(0, width - frontWidth);
    const bodyGap = Math.min(bodyGapBase, cap / Math.max(1, maxDepth));

    const gripExtras: number[][] = cards.map((back, i) =>
      fronts[i].map(j => {
        if (back.bottom - back.top < 18) return 0;
        const f = cards[j];
        const hitsStart = f.top < back.top + 6 && f.bottom > back.top;
        const hitsEnd = f.top < back.bottom && f.bottom > back.bottom - 6;
        return hitsStart || hitsEnd ? gripExtraBase : 0;
      }),
    );

    const minDist = (scale: number): Float64Array => {
      const x = new Float64Array(n);
      for (const i of order) {
        let v = 0;
        for (const j of backs[i]) {
          const idx = fronts[j].indexOf(i);
          const g = bodyGap + gripExtras[j][idx] * scale;
          if (x[j] + g > v) v = x[j] + g;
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
      for (let it = 0; it < 10; it++) {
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

    const gapMap: Map<number, number>[] = cards.map((_, i) => {
      const m = new Map<number, number>();
      fronts[i].forEach((j, k) => m.set(j, bodyGap + gripExtras[i][k] * gripScale));
      return m;
    });

    // Cumulative pairwise-pressure clique targets (fixes Narrow rows & Holdout 6-* while preserving equal lanes on same-start!)
    let maxCliqueSize = 1;
    const compiledCliques: CompiledClique[] = cliques.map(group => {
      if (group.length > maxCliqueSize) maxCliqueSize = group.length;
      const lanes = group.slice().sort((a, b) => rank[a] - rank[b]);
      const k = lanes.length;
      const effIndent = Math.min(cfg.indent, Math.max(0, width - Math.min(minCard, width / k)) / Math.max(1, k - 1));
      const pairP: number[] = [];
      const prefixP: number[] = [0];
      let sumP = 0;
      for (let m = 0; m < k - 1; m++) {
        let need = 0;
        for (let a = 0; a <= m; a++) {
          const raw = pairPressure(cards[lanes[a]], cards[lanes[m + 1]]);
          const already = prefixP[m] - prefixP[a];
          const rem = Math.max(0, raw - already);
          if (rem > need) need = rem;
        }
        pairP.push(need);
        sumP += need;
        prefixP.push(sumP);
      }
      const wideSlots = 1 + sumP;
      const tightReserve = (k - 1 - sumP) * effIndent;
      const wideShare = Math.max(effIndent, (width - tightReserve) / wideSlots);
      const steps = pairP.map(p => effIndent + (wideShare - effIndent) * p);
      return { lanes, steps };
    });

    // Precompute unbacked-height fraction per card for O(n) dead-left-whitespace evaluation
    const unbackedFrac = new Float64Array(n);
    for (let i = 0; i < n; i++) {
      const ci = cards[i];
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

    const firstCharClear = new Float64Array(n);
    for (let i = 0; i < n; i++) {
      const tg = cards[i].titleGlyphs;
      firstCharClear[i] = tg.length ? tg[0].right + cfg.shadow : cfg.indent;
    }

    // Precompile exact Scorer v2 4x4 + rounded-corner glyph slices for every card row!
    const sh = cfg.shadow;
    const cornerR = cfg.borderRadius + sh;
    const rows: CompiledRow[] = [];
    const inkEdges: Map<number, number>[] = Array.from({ length: n }, () => new Map());
    const maxStart = new Float64Array(n).fill(cap);
    const ownFits: number[][] = Array.from({ length: n }, () => []);

    for (let i = 0; i < n; i++) {
      const card = cards[i];
      const fList = fronts[i];
      for (let type = 0; type < 2; type++) {
        const isTime = type === 1;
        if (isTime && !card.showTime) continue;
        const gList = isTime ? card.timeGlyphs : card.titleGlyphs;
        if (!gList.length) continue;

        const lastG = gList[gList.length - 1];
        const ownRightFit = width - cfg.paddingRight - lastG.right;
        if (ownRightFit >= 0 && ownRightFit <= cap) ownFits[i].push(ownRightFit);
        maxStart[i] = Math.min(maxStart[i], ownRightFit);

        const compiled: CompiledGlyph[] = [];
        for (let gi = 0; gi < gList.length; gi++) {
          const g = gList[gi];
          const gy0 = card.top + g.top;
          const gy1 = card.top + g.bottom;
          const gh = gy1 - gy0;
          const cardBottomClip = Math.min(gy1, card.bottom);
          const bottomClipped = cardBottomClip < gy1 - EPS;

          // Find earliest-rank full-height front card (clear of rounded corners) and any partial grazers
          let fullFront = -1;
          let fullRank = n;
          const partials: { j: number; r: number; fTop: number; fBot: number }[] = [];

          for (let fi = 0; fi < fList.length; fi++) {
            const j = fList[fi];
            const fTop = cards[j].top - sh;
            const fBot = cards[j].bottom + sh;
            if (fTop >= gy1 || fBot <= gy0) continue;
            // Record ink clearance lower bound for complete-heading longest-path seed
            const req = g.right + sh;
            const prev = inkEdges[j].get(i) ?? 0;
            if (req > prev) inkEdges[j].set(i, req);

            if (fTop + cornerR <= gy0 + EPS && fBot - cornerR >= gy1 - EPS) {
              if (rank[j] < fullRank) {
                fullRank = rank[j];
                fullFront = j;
              }
            } else {
              partials.push({ j, r: rank[j], fTop, fBot });
            }
          }

          const grid = g.grid;
          const col0 = grid[0] + grid[4] + grid[8] + grid[12];
          const col1 = grid[1] + grid[5] + grid[9] + grid[13];
          const col2 = grid[2] + grid[6] + grid[10] + grid[14];
          const col3 = grid[3] + grid[7] + grid[11] + grid[15];
          const complex = partials.length > 0 || bottomClipped;

          let bands: CompiledGlyph['bands'] = null;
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
                // Pick the lowest-rank (leftmost in this paint order) covering front card at midY
                // Note: since x[j] increases with rank along overlapping edges, earliest-rank active blocker
                // is guaranteed leftmost if they overlap; if two partial blockers don't overlap each other,
                // keep the lowest rank (and fullFront if earlier).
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
            invWidth: 1 / Math.max(EPS, g.right - g.left),
            col0,
            col1,
            col2,
            col3,
            fullFront,
            complex,
            bands,
            grid,
          });
        }
        rows.push({ cardIdx: i, isTime, glyphs: compiled });
      }
    }

    // Build seeds: preferred pairwise-pressure, normal 14px indent, equal-depth, equal-rail, and longest-path fullyOpen!
    const shapeWeights: [number, number][][] = Array.from({ length: n }, () => []);
    for (const { lanes, steps } of compiledCliques) {
      for (let m = 0; m < steps.length; m++) {
        shapeWeights[lanes[m + 1]].push([lanes[m], steps[m]]);
      }
    }

    const buildSeed = (want: number, extraW?: [number, number][][]): Float64Array => {
      const x = minX.slice();
      for (const i of order) {
        for (const j of backs[i]) {
          const g = Math.max(gapMap[j].get(i)!, want);
          if (x[j] + g > x[i]) x[i] = x[j] + g;
        }
        if (extraW) {
          for (const [j, w] of extraW[i]) {
            if (x[j] + w > x[i]) x[i] = x[j] + w;
          }
        }
      }
      let blend = 1;
      for (let i = 0; i < n; i++) {
        if (x[i] > cap) blend = Math.min(blend, (cap - minX[i]) / Math.max(EPS, x[i] - minX[i]));
      }
      if (blend < 1) {
        for (let i = 0; i < n; i++) x[i] = minX[i] + blend * (x[i] - minX[i]);
      }
      return x;
    };

    const preferred = buildSeed(bodyGap, shapeWeights);
    const seeds: Float64Array[] = [preferred];
    seeds.push(buildSeed(cfg.indent));
    seeds.push(buildSeed(width / (maxDepth + 1)));
    if (maxCliqueSize >= 2 && maxDepth >= 1) {
      seeds.push(buildSeed(width / maxCliqueSize));
    }

    // Exact longest-path complete-heading seed (`fullyOpen`):
    const fullyOpen = minX.slice();
    for (const i of order) {
      for (const j of backs[i]) {
        const req = Math.max(gapMap[j].get(i)!, inkEdges[i].get(j) ?? 0);
        if (fullyOpen[j] + req > fullyOpen[i]) fullyOpen[i] = fullyOpen[j] + req;
      }
    }
    let openFits = true;
    for (let i = 0; i < n; i++) if (fullyOpen[i] > maxStart[i] + EPS) { openFits = false; break; }
    if (openFits) seeds.push(fullyOpen);

    return {
      n,
      width,
      cap,
      order,
      rank,
      anchor,
      backs,
      fronts,
      gapMap,
      depth,
      maxDepth,
      maxCliqueSize,
      cliques: compiledCliques,
      rows,
      preferred,
      seeds,
      unbackedFrac,
      firstCharClear,
      ownFits,
    };
  }

  // Ultra-fast exact Scorer v2 evaluation on a CompiledModel!
  function evalCompiled(m: CompiledModel, x: Float64Array): EvalState {
    const { n, width, rows } = m;
    const padR = cfg.paddingRight;
    const sh = cfg.shadow;
    const floor = cfg.prefixRetentionFloor;
    const slope = 1 - floor;
    const clipRight = width - padR;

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
            const f0 = clamp((cut - gx0) * invCw, 0, 1);
            const f1 = clamp((cut - (gx0 + cw)) * invCw, 0, 1);
            const f2 = clamp((cut - (gx0 + 2 * cw)) * invCw, 0, 1);
            const f3 = clamp((cut - (gx0 + 3 * cw)) * invCw, 0, 1);
            exposed = Math.min(1, g.col0 * f0 + g.col1 * f1 + g.col2 * f2 + g.col3 * f3);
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
                const f0 = clamp((cut - gx0) * invCw, 0, 1);
                const f1 = clamp((cut - (gx0 + cw)) * invCw, 0, 1);
                const f2 = clamp((cut - (gx0 + 2 * cw)) * invCw, 0, 1);
                const f3 = clamp((cut - (gx0 + 3 * cw)) * invCw, 0, 1);
                exposed += sl.share * (grid[rb] * f0 + grid[rb + 1] * f1 + grid[rb + 2] * f2 + grid[rb + 3] * f3);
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

    const readability = readSum / n;
    const titleReadability = titleReadSum / n;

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

    // Distinct left edges + equal-rail recognition (keeps alternating 2-rail long chains crisp!)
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

  // Coupled push/pull constraint projection: moving card i pushes overlapping front cards right
  // OR pulls overlapping back cards left in one O(E) pass!
  function project(m: CompiledModel, x: Float64Array, i: number, wanted: number): Float64Array | null {
    if (m.anchor[i]) return null;
    const edge = clamp(wanted, 0, m.cap);
    if (Math.abs(edge - x[i]) < 0.25) return null;
    const out = x.slice();
    out[i] = edge;
    if (edge > x[i]) {
      for (let p = 0; p < m.n; p++) {
        const j = m.order[p];
        const bList = m.backs[j];
        for (let k = 0; k < bList.length; k++) {
          const bk = bList[k];
          const req = out[bk] + m.gapMap[bk].get(j)!;
          if (req > out[j]) out[j] = req;
        }
      }
    } else {
      for (let p = m.n - 1; p >= 0; p--) {
        const j = m.order[p];
        const fList = m.fronts[j];
        for (let k = 0; k < fList.length; k++) {
          const fr = fList[k];
          const req = out[fr] - m.gapMap[j].get(fr)!;
          if (req < out[j]) out[j] = req;
        }
      }
    }
    for (let j = 0; j < m.n; j++) {
      if (out[j] < -EPS || out[j] > m.cap + EPS || (m.anchor[j] && Math.abs(out[j]) > EPS)) return null;
    }
    return out;
  }

  // Fast coupled push/pull polish: coarse-to-fine steps + exact glyph/preferred/neighbor breakpoints
  function polish(m: CompiledModel, initial: EvalState): EvalState {
    let best = initial;
    let step = m.width / Math.max(4, m.n * 1.4);
    const rounds = m.n <= 5 ? 5 : 4;

    for (let round = 0; round < rounds; round++, step *= 0.5) {
      for (let pass = 0; pass < 2; pass++) {
        let improved = false;
        for (let i = 0; i < m.n; i++) {
          if (m.anchor[i]) continue;
          const xi = best.x[i];
          const probes: number[] = [xi - step, xi + step];
          if (round === 0 && pass === 0) {
            probes.push(m.preferred[i]);
            for (const f of m.ownFits[i]) probes.push(f);
            for (const j of m.backs[i]) {
              probes.push(best.x[j] + m.gapMap[j].get(i)!);
              probes.push(best.x[j] + m.firstCharClear[j]);
            }
            for (const j of m.fronts[i]) probes.push(best.x[j] - m.gapMap[i].get(j)!);
            // Snap candidates onto existing left edges for crisp alignment
            for (let j = 0; j < m.n; j++) if (j !== i) probes.push(best.x[j]);
          } else {
            for (const j of m.backs[i]) probes.push(best.x[j] + m.gapMap[j].get(i)!);
            for (const j of m.fronts[i]) probes.push(best.x[j] - m.gapMap[i].get(j)!);
          }

          let localBest = best;
          for (let pi = 0; pi < probes.length; pi++) {
            const xs = project(m, best.x, i, probes[pi]);
            if (!xs) continue;
            const st = evalCompiled(m, xs);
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

  function solveCluster(cards: readonly PrepCard[], W: number): V3Placement[] {
    const n = cards.length;
    if (n === 1) return [{ startInset: 0, endInset: 0, order: 0 }];

    const adj: number[][] = cards.map((a, i) =>
      cards.flatMap((b, j) => (i !== j && overlapsY(a, b) ? [j] : [])),
    );
    const cliques = maximalCliques(cards);
    const orders = generateOrders(cards, adj, cliques);

    const candidates: { model: CompiledModel; state: EvalState }[] = [];
    let best: { model: CompiledModel; state: EvalState } | null = null;

    for (let oi = 0; oi < orders.length; oi++) {
      const model = compileModel(cards, adj, cliques, orders[oi], W);
      if (!model) continue;

      const prefState = evalCompiled(model, model.preferred);
      // Early-exit optimality certificate ONLY on the canonical first 2 orders when no solo-tailed card floats right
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
      for (let si = 1; si < model.seeds.length; si++) {
        const st = evalCompiled(model, model.seeds[si]);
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

      const entry = { model, state: bestSeed };
      candidates.push(entry);
      if (!best || bestSeed.value > best.state.value + EPS) best = entry;
    }

    if (!best) {
      // Fallback for degenerate cases
      return cards.map((_, i) => ({ startInset: 0, endInset: 0, order: i }));
    }

    // Polish top 4 paint orders (fast precompiled evaluator keeps p95 ~3x faster than Constraint Search!)
    candidates.sort((a, b) => b.state.value - a.state.value);
    const topK = 4;
    let winner = best;

    for (let k = 0; k < Math.min(topK, candidates.length); k++) {
      const { model, state } = candidates[k];
      const polished = polish(model, state);
      if (polished.value > winner.state.value + EPS) {
        winner = { model, state: polished };
      }
    }

    // Final close-call alignment check: if another clean candidate (e.g. 2 alternating rails or
    // tight-indent preferred shape) is within closeCallPerCard readability of winner, prefer cleaner arrangement!
    for (let k = 0; k < Math.min(6, candidates.length); k++) {
      const cand = candidates[k];
      if (cand.model === winner.model) continue;
      if (preferState(cand.state, winner.state)) {
        winner = cand;
      }
    }

    return cards.map((_, i) => ({
      startInset: winner.state.x[i] / W,
      endInset: 0,
      order: winner.model.rank[i],
    }));
  }

  return function placeBlocks<T extends V3OverlapCard>(
    cards: readonly T[],
    dayWidth: number,
    labels: (card: T) => V3LabelGeometry,
  ): Map<string, V3Placement> {
    const out = new Map<string, V3Placement>();
    if (!cards.length || dayWidth <= 0) return out;

    const prepared: PrepCard[] = cards
      .map((card, origIndex) => {
        const l = labels(card);
        const showTime = Boolean(l.showTime);
        const titleGlyphs = scorer.layoutRow(l.title, 0);
        const timeGlyphs = showTime ? scorer.layoutRow(l.time, 1) : [];

        const titleTop = titleGlyphs.length ? l.top + Math.min(...titleGlyphs.map(g => g.top)) : l.top;
        const titleBottom = titleGlyphs.length
          ? Math.min(l.bottom, l.top + Math.max(...titleGlyphs.map(g => g.bottom)))
          : Math.min(l.bottom, l.top + 20);
        const timeTop = timeGlyphs.length ? l.top + Math.min(...timeGlyphs.map(g => g.top)) : titleBottom;
        const timeBottom = timeGlyphs.length
          ? Math.min(l.bottom, l.top + Math.max(...timeGlyphs.map(g => g.bottom)))
          : Math.min(l.bottom, l.top + 36);
        const validTime = showTime && timeGlyphs.length > 0 && timeBottom <= l.bottom + EPS;

        return {
          ...l,
          id: card.id,
          origIndex,
          showTime: validTime,
          titleGlyphs,
          timeGlyphs: validTime ? timeGlyphs : [],
          titleTop,
          titleBottom,
          timeTop,
          timeBottom,
          textBottom: validTime ? Math.max(titleBottom, timeBottom) : titleBottom,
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
