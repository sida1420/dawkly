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
  type ScoreReport,
} from './scorerV2.ts';

export type V2OverlapCard = {
  id: string;
};

export type V2LabelGeometry = {
  top: number;
  bottom: number;
  title: string;
  time: string;
  showTime: boolean;
};

export type V2Placement = {
  startInset: number;
  endInset: number;
  order: number;
};

export type TrackCascadeV2Config = Partial<ScorerConfig> & {
  minCard?: number;
  subBandGainPerCard?: number;
};

type PrepCard = ScorerCard & {
  titleGlyphs: readonly GlyphProfile[];
  timeGlyphs: readonly GlyphProfile[];
  /** Vertical ink bounds relative to card.top (used for exact header-conflict detection). */
  titleTop: number;
  titleBottom: number;
  timeTop: number;
  timeBottom: number;
  /** Exact prefix cumulative end widths (ink right edge relative to box.left) for O(1) DP scoring. */
  tEnds: Float64Array;
  mEnds: Float64Array;
};

const EPS = 1e-6;
const overlapsY = (a: { top: number; bottom: number }, b: { top: number; bottom: number }) =>
  a.top < b.bottom && b.top < a.bottom;

/**
 * Track-Cascade v2 Solver
 *
 * Combines:
 *  - Multi-track cascade decomposition (`order = track * n + i`, `endInset = 0`)
 *    which eliminates single-stack staircase collapse and unbounded chain drift
 *    while guaranteeing the rightward-indent invariant across every overlapping pair.
 *  - Factored 1D Dynamic Programming for global track boundary optimization
 *    (using exact 9px left / 6px right-edge vs 0.85px front-shadow geometry).
 *  - Scorer v2 exact physical glyph evaluation (4x4 ink density grids + rounded
 *    corners), smooth prefix-aware readability, pressure-interpolated clique
 *    arrangement error, per-card close-call tie-breaking, and early-exit optimality.
 */
export function createTrackCascadeV2Placer(
  options: {
    config?: TrackCascadeV2Config;
    fonts?: readonly [FontStyleSpec, FontStyleSpec];
    canvas?: CanvasGlyphContext;
  } = {},
) {
  const minCard = options.config?.minCard ?? 20;
  const scorerCfg: ScorerConfig = { ...SCORER_V2_DEFAULTS, ...options.config };
  const subBandGainPerCard = options.config?.subBandGainPerCard ?? scorerCfg.closeCallPerCard;
  const scorer = createScorerV2({
    config: scorerCfg,
    fonts: options.fonts,
    canvas: options.canvas,
  });

  function maxOverlap(intervals: readonly [number, number][]): number {
    const pts: { y: number; d: number }[] = [];
    for (const [s, e] of intervals) {
      if (e > s) {
        pts.push({ y: s, d: 1 });
        pts.push({ y: e, d: -1 });
      }
    }
    pts.sort((a, b) => a.y - b.y || a.d - b.d);
    let cur = 0;
    let best = 1;
    for (const p of pts) {
      cur += p.d;
      if (cur > best) best = cur;
    }
    return best;
  }

  // Fast 1D smooth credit estimate along a row given horizontal cut distance `availRight`
  // measured from box.left (so day right edge = W - L - paddingRight, front card = L_front - L - shadow).
  function fastRowCredit(glyphs: readonly GlyphProfile[], cutFromLeft: number): number {
    const len = glyphs.length;
    if (len === 0) return 0;
    if (cutFromLeft >= glyphs[len - 1].right - EPS) return len;
    if (cutFromLeft <= glyphs[0].left + EPS) return 0;
    let sum = 0;
    for (let i = 0; i < len; i++) {
      const g = glyphs[i];
      if (cutFromLeft >= g.right - EPS) {
        sum += 1;
      } else if (cutFromLeft <= g.left + EPS) {
        break;
      } else {
        const w = Math.max(EPS, g.right - g.left);
        const shown = (cutFromLeft - g.left) / w;
        sum += glyphCredit(1 - shown);
      }
    }
    return sum;
  }

  function fastCardScore(it: PrepCard, tCutFromLeft: number, mCutFromLeft: number): number {
    const tc = fastRowCredit(it.titleGlyphs, tCutFromLeft);
    let s = scorer.scoreTitleRow(tc, tc, it.titleGlyphs.length);
    if (it.showTime && it.timeGlyphs.length) {
      const mc = fastRowCredit(it.timeGlyphs, mCutFromLeft);
      s += scorer.scoreTimeRow(mc, it.timeGlyphs.length);
    }
    return s;
  }

  // Assign cards in a cluster to K tracks using one of 3 clean structural policies:
  // 0: body-first (disjoint body d=0 -> no title conflict -> no time conflict)
  // 1: cascade-first (reuse shallow non-conflicting track before opening new track)
  // 2: min-depth (balance depth evenly across tracks while keeping titles conflict-free)
  function assignTracks(items: readonly PrepCard[], K: number, mode: 0 | 1 | 2) {
    const n = items.length;
    const track = new Int32Array(n);
    const depth = new Int32Array(n);
    const trackItems: number[][] = Array.from({ length: K }, () => []);
    const sh = scorerCfg.shadow;

    for (let i = 0; i < n; i++) {
      const it = items[i];
      let bestT = 0;
      let bestRank = Infinity;

      for (let t = 0; t < K; t++) {
        const members = trackItems[t];
        let bodyOv = false;
        let titleConflict = false;
        let timeConflict = false;
        let maxD = -1;
        for (let m = 0; m < members.length; m++) {
          const prevIdx = members[m];
          const prev = items[prevIdx];
          if (prev.bottom > it.top) {
            bodyOv = true;
            if (depth[prevIdx] > maxD) maxD = depth[prevIdx];
            if (it.top - sh < prev.titleBottom && it.bottom + sh > prev.titleTop) titleConflict = true;
            if (prev.showTime && it.top - sh < prev.timeBottom && it.bottom + sh > prev.timeTop) timeConflict = true;
          }
        }
        const d = maxD + 1;
        let rank: number;
        if (mode === 0) {
          const tier = !bodyOv ? 0 : !titleConflict ? (timeConflict ? 2 : 1) : 3;
          rank = tier * 10000 + d * 100 + t;
        } else if (mode === 1) {
          const isEmpty = members.length === 0;
          if (!titleConflict && !isEmpty && d <= 2) rank = (timeConflict ? 500 : 0) + d * 100 + t;
          else if (isEmpty) rank = 1000 + t;
          else if (!titleConflict) rank = 2000 + d * 100 + t;
          else rank = 10000 + d * 100 + t;
        } else {
          rank = (titleConflict ? 10000 : 0) + d * 100 + (timeConflict ? 20 : 0) + t;
        }
        if (rank < bestRank) {
          bestRank = rank;
          bestT = t;
        }
      }

      let maxD = -1;
      for (const prevIdx of trackItems[bestT]) {
        if (items[prevIdx].bottom > it.top && depth[prevIdx] > maxD) maxD = depth[prevIdx];
      }
      track[i] = bestT;
      depth[i] = maxD + 1;
      trackItems[bestT].push(i);
    }

    const used: number[] = [];
    for (let t = 0; t < K; t++) if (trackItems[t].length > 0) used.push(t);
    const actualK = used.length;
    if (actualK < K) {
      const remap = new Int32Array(K);
      used.forEach((oldT, newT) => { remap[oldT] = newT; });
      for (let i = 0; i < n; i++) track[i] = remap[track[i]];
    }
    return { track, depth, K: actualK };
  }

  // Safe DAG indent & front width ensuring 0 bounds violations and maximal reachable handles even at W=90-110px.
  function computeSafeSpacing(
    items: readonly PrepCard[],
    W: number,
    track: Int32Array,
    depth: Int32Array,
    K: number,
  ) {
    const n = items.length;
    const maxDepth = new Int32Array(K);
    for (let i = 0; i < n; i++) {
      if (depth[i] > maxDepth[track[i]]) maxDepth[track[i]] = depth[i];
    }
    let totalDepth = 0;
    for (let t = 0; t < K; t++) totalDepth += maxDepth[t];
    const totalSlots = K + totalDepth; // K tracks + totalDepth internal steps
    const frontW = Math.min(minCard, W / Math.max(1, totalSlots));
    // Guarantee every step >= indent when space allows, else distribute evenly so NO step collapses below another!
    const availForSteps = Math.max(0, W - frontW);
    const totalSteps = Math.max(1, K - 1 + totalDepth);
    const g = totalDepth > 0 || K > 1
      ? Math.min(scorerCfg.indent, availForSteps / totalSteps)
      : scorerCfg.indent;
    const minTrackStep = Math.max(frontW, g);
    const minTrackW = new Float64Array(K);
    let minTotalW = 0;
    for (let t = 0; t < K; t++) {
      const tail = t === K - 1 ? frontW : minTrackStep;
      minTrackW[t] = maxDepth[t] * g + tail;
      minTotalW += minTrackW[t];
    }
    return { maxDepth, g, frontW, minTrackW, minTotalW };
  }

  type CandidateLayout = {
    L: Float64Array;
    order: Int32Array;
    track: Int32Array;
    depth: Int32Array;
    B: Float64Array;
    g: number;
    K: number;
    frontW: number;
    minTrackW: Float64Array;
    report: ScoreReport;
  };

  function makeBoxes(L: Float64Array, order: Int32Array, W: number): ScorerBox[] {
    const out: ScorerBox[] = new Array(L.length);
    for (let i = 0; i < L.length; i++) out[i] = { left: L[i], right: W, order: order[i] };
    return out;
  }

  function optimizeTrackCandidate(
    items: readonly PrepCard[],
    W: number,
    track: Int32Array,
    depth: Int32Array,
    K: number,
  ): CandidateLayout | null {
    const n = items.length;
    const { g, frontW, minTrackW, minTotalW } = computeSafeSpacing(items, W, track, depth, K);
    if (minTotalW > W + 1e-4) return null;

    const byTrack: number[][] = Array.from({ length: K }, () => []);
    for (let i = 0; i < n; i++) byTrack[track[i]].push(i);

    const order = new Int32Array(n);
    for (let i = 0; i < n; i++) order[i] = track[i] * n + i;

    const sh = scorerCfg.shadow;
    const padR = scorerCfg.paddingRight;

    // Precompute exact nearest-track front occluders for fast DP scoring
    // Distinguish day right-edge clip (W - L - padR) from front-card cover clip (L_front - L - sh)!
    const sameTitleCut = new Float64Array(n).fill(Infinity);
    const sameTimeCut = new Float64Array(n).fill(Infinity);
    const titleBlockTrack = new Int32Array(n).fill(K);
    const titleBlockDepth = new Int32Array(n).fill(0);
    const timeBlockTrack = new Int32Array(n).fill(K);
    const timeBlockDepth = new Int32Array(n).fill(0);

    for (let i = 0; i < n; i++) {
      const a = items[i];
      const ti = track[i];
      for (let j = 0; j < n; j++) {
        if (i === j) continue;
        const tj = track[j];
        if (tj < ti || (tj === ti && j <= i)) continue;
        const b = items[j];
        if (!overlapsY(a, b)) continue;
        const hitsTitle = b.top - sh < a.titleBottom && b.bottom + sh > a.titleTop;
        const hitsTime = a.showTime && b.top - sh < a.timeBottom && b.bottom + sh > a.timeTop;
        if (tj === ti) {
          const cut = (depth[j] - depth[i]) * g - sh;
          if (hitsTitle && cut < sameTitleCut[i]) sameTitleCut[i] = cut;
          if (hitsTime && cut < sameTimeCut[i]) sameTimeCut[i] = cut;
        } else {
          if (hitsTitle && (tj < titleBlockTrack[i] || (tj === titleBlockTrack[i] && depth[j] < titleBlockDepth[i]))) {
            titleBlockTrack[i] = tj;
            titleBlockDepth[i] = depth[j];
          }
          if (hitsTime && (tj < timeBlockTrack[i] || (tj === timeBlockTrack[i] && depth[j] < timeBlockDepth[i]))) {
            timeBlockTrack[i] = tj;
            timeBlockDepth[i] = depth[j];
          }
        }
      }
    }

    const B = new Float64Array(K + 1);
    B[K] = W;

    if (K > 1) {
      // Fast factored 1D DP using exact 9px / 6px / 0.85px geometry!
      const step = K === 2 ? 2 : (W <= 180 ? 4 : 5);
      const S = Math.ceil(W / step);
      const pos = new Float64Array(S + 1);
      for (let s = 0; s <= S; s++) pos[s] = Math.min(W, s * step);
      pos[S] = W;

      const minPos = new Float64Array(K + 1);
      const maxPos = new Float64Array(K + 1);
      for (let t = 1; t <= K; t++) minPos[t] = minPos[t - 1] + minTrackW[t - 1];
      minPos[K] = W;
      maxPos[K] = W;
      for (let t = K - 1; t >= 1; t--) maxPos[t] = maxPos[t + 1] - minTrackW[t];

      let dp = new Float64Array(S + 1).fill(-Infinity);
      dp[0] = 0;
      const parent = Array.from({ length: K }, () => new Int32Array(S + 1).fill(-1));
      const lastDiffers = pos[S] !== S * step;

      for (let t = 0; t < K; t++) {
        const next = new Float64Array(S + 1).fill(-Infinity);
        const xLo = t === 0 ? 0 : Math.floor(minPos[t] / step);
        const xHi = t === 0 ? 0 : Math.min(S, Math.ceil(maxPos[t] / step));
        const yLo = t === K - 1 ? S : Math.floor(minPos[t + 1] / step);
        const yHi = t === K - 1 ? S : Math.min(S, Math.ceil(maxPos[t + 1] / step));

        const localCards: number[] = [];
        const xOnlyCards: number[] = [];
        const xyCards: number[] = [];
        for (const i of byTrack[t]) {
          const tbt = titleBlockTrack[i];
          const mbt = items[i].showTime ? timeBlockTrack[i] : tbt;
          if (tbt === t + 1 && mbt === t + 1) localCards.push(i);
          else if (tbt === K && mbt === K) xOnlyCards.push(i);
          else xyCards.push(i);
        }

        const xTable = new Float64Array(S + 1);
        if (xOnlyCards.length) {
          for (let xi = xLo; xi <= xHi; xi++) {
            const x = pos[xi];
            let s = 0;
            for (let m = 0; m < xOnlyCards.length; m++) {
              const i = xOnlyCards[m];
              const ownEdge = W - (x + depth[i] * g) - padR;
              s += fastCardScore(items[i], Math.min(sameTitleCut[i], ownEdge), Math.min(sameTimeCut[i], ownEdge));
            }
            xTable[xi] = s;
          }
        }

        const localTable = new Float64Array(S + 1);
        const localTableLast = new Float64Array(S + 1);
        if (localCards.length) {
          for (let d = 0; d <= S; d++) {
            const w = d * step;
            let s = 0;
            for (let m = 0; m < localCards.length; m++) {
              const i = localCards[m];
              const tCut = Math.min(sameTitleCut[i], w + (titleBlockDepth[i] - depth[i]) * g - sh);
              const mCut = items[i].showTime
                ? Math.min(sameTimeCut[i], w + (timeBlockDepth[i] - depth[i]) * g - sh)
                : tCut;
              s += fastCardScore(items[i], tCut, mCut);
            }
            localTable[d] = s;
          }
          if (yHi === S && lastDiffers) {
            for (let xi = xLo; xi <= xHi; xi++) {
              const w = W - pos[xi];
              let s = 0;
              for (let m = 0; m < localCards.length; m++) {
                const i = localCards[m];
                const tCut = Math.min(sameTitleCut[i], w + (titleBlockDepth[i] - depth[i]) * g - sh);
                const mCut = items[i].showTime
                  ? Math.min(sameTimeCut[i], w + (timeBlockDepth[i] - depth[i]) * g - sh)
                  : tCut;
                s += fastCardScore(items[i], tCut, mCut);
              }
              localTableLast[xi] = s;
            }
          }
        }

        const yReg = new Float64Array(S + 1);
        if (t + 1 < K) {
          const eqTarget = ((t + 1) / K) * W;
          for (let yi = yLo; yi <= yHi; yi++) {
            const dev = (pos[yi] - eqTarget) / W;
            yReg[yi] = -scorerCfg.shapeWeight * dev * dev;
          }
        }

        for (let xi = xLo; xi <= xHi; xi++) {
          const base0 = dp[xi];
          if (base0 === -Infinity) continue;
          const base = base0 + xTable[xi];
          const x = pos[xi];
          for (let yi = yLo; yi <= yHi; yi++) {
            const y = pos[yi];
            if (y - x < minTrackW[t] - 1e-6) continue;
            let val = base + yReg[yi] + (yi === S && lastDiffers ? localTableLast[xi] : localTable[yi - xi]);
            if (xyCards.length) {
              for (let m = 0; m < xyCards.length; m++) {
                const i = xyCards[m];
                const Li = x + depth[i] * g;
                const ownEdge = W - Li - padR;
                const tbt = titleBlockTrack[i];
                const tRight = tbt === K ? ownEdge
                  : (tbt === t + 1 ? y : y + ((tbt - (t + 1)) / (K - (t + 1))) * (W - y)) + titleBlockDepth[i] * g - Li - sh;
                const tCut = Math.min(sameTitleCut[i], ownEdge, tRight);
                let mCut = tCut;
                if (items[i].showTime) {
                  const mbt = timeBlockTrack[i];
                  const mRight = mbt === K ? ownEdge
                    : (mbt === t + 1 ? y : y + ((mbt - (t + 1)) / (K - (t + 1))) * (W - y)) + timeBlockDepth[i] * g - Li - sh;
                  mCut = Math.min(sameTimeCut[i], ownEdge, mRight);
                }
                val += fastCardScore(items[i], tCut, mCut);
              }
            }
            if (val > next[yi]) {
              next[yi] = val;
              parent[t][yi] = xi;
            }
          }
        }
        dp = next;
      }

      let cur = S;
      if (dp[S] === -Infinity) {
        let acc = 0;
        const slack = Math.max(0, W - minTotalW);
        for (let t = 0; t < K; t++) {
          B[t] = acc;
          acc += minTrackW[t] + slack / K;
        }
      } else {
        for (let t = K - 1; t >= 1; t--) {
          cur = parent[t][cur];
          B[t] = pos[cur];
        }
      }
    }

    const L = new Float64Array(n);
    const fillL = () => {
      for (let i = 0; i < n; i++) L[i] = B[track[i]] + depth[i] * g;
    };
    fillL();

    // Check equal-width arrangement too, scored with exact Scorer v2!
    let report = scorer.score(items, makeBoxes(L, order, W), W);
    if (K > 1) {
      const Beq = new Float64Array(K + 1);
      let eqOk = true;
      for (let t = 0; t <= K; t++) Beq[t] = (t / K) * W;
      for (let t = 0; t < K; t++) if (Beq[t + 1] - Beq[t] < minTrackW[t] - 1e-6) eqOk = false;
      if (eqOk) {
        const Leq = new Float64Array(n);
        for (let i = 0; i < n; i++) Leq[i] = Beq[track[i]] + depth[i] * g;
        const eqRep = scorer.score(items, makeBoxes(Leq, order, W), W);
        if (scorer.compare(eqRep, report) > 0) {
          B.set(Beq);
          L.set(Leq);
          report = eqRep;
        }
      }
    }

    return { L, order, track, depth, B, g, K, frontW, minTrackW, report };
  }

  // Exact Scorer v2 boundary polish (1px + exact tight/equal targets) on the winning candidate!
  function polishBoundariesExact(items: readonly PrepCard[], W: number, cand: CandidateLayout): CandidateLayout {
    const { B, L, order, track, depth, g, K, minTrackW } = cand;
    const n = items.length;
    if (K <= 1) return cand;

    let bestRep = cand.report;
    const step = K === 2 ? 3 : 5;

    for (let pass = 0; pass < 2; pass++) {
      let moved = false;
      for (let t = 1; t < K; t++) {
        const lo = B[t - 1] + minTrackW[t - 1];
        const hi = B[t + 1] - minTrackW[t];
        if (lo >= hi - 1e-4) continue;
        const orig = B[t];
        const probes = new Set<number>([lo, hi]);
        const eqX = (t / K) * W;
        if (eqX >= lo && eqX <= hi) probes.add(eqX);
        const base = Math.round(orig);
        for (let dx = -step; dx <= step; dx++) {
          const v = base + dx;
          if (v >= lo && v <= hi) probes.add(v);
        }

        let bestX = orig;
        for (const v of probes) {
          if (Math.abs(v - orig) < 1e-4) continue;
          B[t] = v;
          for (let i = 0; i < n; i++) L[i] = B[track[i]] + depth[i] * g;
          const rep = scorer.score(items, makeBoxes(L, order, W), W);
          if (rep.value > bestRep.value + EPS) {
            bestRep = rep;
            bestX = v;
            moved = true;
          }
        }
        B[t] = bestX;
      }
      if (!moved) break;
    }

    for (let i = 0; i < n; i++) L[i] = B[track[i]] + depth[i] * g;

    // Final close-call check against exact equal boundaries AND exact tight-indent boundaries!
    const trySnap = (Bcand: Float64Array) => {
      for (let t = 0; t < K; t++) if (Bcand[t + 1] - Bcand[t] < minTrackW[t] - 1e-4) return;
      const Lc = new Float64Array(n);
      for (let i = 0; i < n; i++) Lc[i] = Bcand[track[i]] + depth[i] * g;
      const rep = scorer.score(items, makeBoxes(Lc, order, W), W);
      if (scorer.compare(rep, bestRep) > 0) {
        B.set(Bcand);
        L.set(Lc);
        bestRep = rep;
      }
    };

    const Beq = new Float64Array(K + 1);
    for (let t = 0; t <= K; t++) Beq[t] = (t / K) * W;
    trySnap(Beq);

    const Btight = new Float64Array(K + 1);
    for (let t = 1; t < K; t++) Btight[t] = Btight[t - 1] + minTrackW[t - 1];
    Btight[K] = W;
    trySnap(Btight);

    return { ...cand, report: bestRep };
  }

  // Guarded per-card sub-band refinement using exact Scorer v2:
  // Only moves a card off its shared track column if it improves readability by > subBandGainPerCard
  // (or improves exact Scorer v2 `value` while snapping to an existing left edge!).
  function refineSubBandsExact(items: readonly PrepCard[], W: number, cand: CandidateLayout): CandidateLayout {
    const n = items.length;
    const { L, order, track, depth, g, frontW } = cand;
    let bestRep = cand.report;

    for (let i = 0; i < n; i++) {
      if (track[i] === 0 && depth[i] === 0) continue; // Keep primary Track 0 anchored at 0!
      let lo = 0;
      let hi = W - frontW;
      const a = items[i];
      for (let j = 0; j < n; j++) {
        if (i === j || !overlapsY(a, items[j])) continue;
        if (order[j] < order[i]) lo = Math.max(lo, L[j] + g);
        else hi = Math.min(hi, L[j] - g);
      }
      if (lo >= hi - 1) continue;

      const orig = L[i];
      const cands = new Set<number>([lo, hi]);
      // Existing left edges (free alignment snap!)
      for (let j = 0; j < n; j++) if (L[j] >= lo && L[j] <= hi) cands.add(L[j]);
      // Exact right-fit breakpoints for card i's own title & time
      const tNeed = a.titleGlyphs.length ? a.titleGlyphs[a.titleGlyphs.length - 1].right + scorerCfg.paddingRight : 0;
      const mNeed = a.showTime && a.timeGlyphs.length ? a.timeGlyphs[a.timeGlyphs.length - 1].right + scorerCfg.paddingRight : 0;
      for (const need of [tNeed, mNeed]) {
        if (need > 0) {
          const v = W - need;
          if (v >= lo && v <= hi) cands.add(v);
        }
      }
      // Exact cover-clear breakpoints for any back card whose row card i cuts
      for (let j = 0; j < n; j++) {
        if (order[j] >= order[i] || !overlapsY(a, items[j])) continue;
        const b = items[j];
        if (a.top - scorerCfg.shadow < b.titleBottom && b.titleGlyphs.length) {
          const v = L[j] + b.titleGlyphs[b.titleGlyphs.length - 1].right + scorerCfg.shadow;
          if (v >= lo && v <= hi) cands.add(v);
        }
        if (b.showTime && a.top - scorerCfg.shadow < b.timeBottom && b.timeGlyphs.length) {
          const v = L[j] + b.timeGlyphs[b.timeGlyphs.length - 1].right + scorerCfg.shadow;
          if (v >= lo && v <= hi) cands.add(v);
        }
      }

      let bestX = orig;
      for (const v of cands) {
        if (Math.abs(v - orig) < 0.5) continue;
        L[i] = v;
        const rep = scorer.score(items, makeBoxes(L, order, W), W);
        // If snapping onto an existing edge (no extra left edges), accept any strict Scorer v2 win;
        // if creating a new left edge, require a clear readability gain (> subBandGainPerCard)!
        const sameEdges = rep.arrangement.distinctLefts <= bestRep.arrangement.distinctLefts;
        const accept = sameEdges
          ? scorer.compare(rep, bestRep) > EPS
          : rep.readability > bestRep.readability + subBandGainPerCard && rep.value > bestRep.value + EPS;
        if (accept) {
          bestRep = rep;
          bestX = v;
        }
      }
      L[i] = bestX;
    }

    return { ...cand, report: bestRep };
  }

  function solveCluster(items: readonly PrepCard[], W: number): V2Placement[] {
    const n = items.length;
    if (n === 1) return [{ startInset: 0, endInset: 0, order: 0 }];

    // Compute exact full-visibility readability upper bound for early-exit optimality certificate!
    let maxRead = 0;
    for (const it of items) {
      maxRead += scorer.scoreTitleRow(it.titleGlyphs.length, it.titleGlyphs.length, it.titleGlyphs.length);
      if (it.showTime) maxRead += scorer.scoreTimeRow(it.timeGlyphs.length, it.timeGlyphs.length);
    }
    maxRead /= n;

    // 0. Fast early-exit certificate on canonical single-track tight cascade (handles clean staggers & staircases instantly!)
    const asg1 = assignTracks(items, 1, 0);
    const canon1 = optimizeTrackCandidate(items, W, asg1.track, asg1.depth, 1);
    if (
      canon1 &&
      canon1.report.readability >= maxRead - 1e-4 &&
      canon1.report.arrangement.shapeError < 1e-4
    ) {
      return items.map((_, i) => ({ startInset: canon1.L[i] / W, endInset: 0, order: canon1.order[i] }));
    }

    const sh = scorerCfg.shadow;
    const chiTitle = maxOverlap(items.map(it => [it.titleTop - sh, it.titleBottom + sh] as [number, number]));
    const chiBody = maxOverlap(items.map(it => [it.top, it.bottom] as [number, number]));
    const maxK = Math.min(n, Math.max(1, Math.floor(W / Math.max(10, Math.min(minCard, W / Math.max(1, chiTitle))))));
    const minK = Math.min(chiTitle, maxK);

    const candK = new Set<number>();
    for (const k of [minK, minK + 1, chiBody, 2, 3]) {
      if (k >= minK && k <= maxK) candK.add(k);
    }
    if (candK.size === 0) candK.add(Math.max(1, minK));

    let best: CandidateLayout | null = canon1 && minK === 1 ? canon1 : null;
    const seen = new Set<string>();
    if (canon1) seen.add(`1:${asg1.track.join(',')}|${asg1.depth.join(',')}`);

    for (const K of candK) {
      const modes: (0 | 1 | 2)[] = K === 1 ? [0] : [0, 1, 2];
      for (const mode of modes) {
        const asg = assignTracks(items, K, mode);
        if (asg.K < minK) continue;
        const sig = `${asg.K}:${asg.track.join(',')}|${asg.depth.join(',')}`;
        if (seen.has(sig)) continue;
        seen.add(sig);

        const sol = optimizeTrackCandidate(items, W, asg.track, asg.depth, asg.K);
        if (!sol) continue;

        // Early-exit optimality certificate!
        if (sol.report.readability >= maxRead - 1e-4 && sol.report.arrangement.shapeError < 1e-4) {
          return items.map((_, i) => ({ startInset: sol.L[i] / W, endInset: 0, order: sol.order[i] }));
        }

        if (!best || scorer.compare(sol.report, best.report) > 0) {
          best = sol;
        }
      }
    }

    // Extreme pathology fallback (e.g. 12 simultaneous cards in 90px): compress DAG cleanly inside W
    if (!best) {
      const depth = asg1.depth;
      let maxD = 0;
      for (let i = 0; i < n; i++) if (depth[i] > maxD) maxD = depth[i];
      const frontW = Math.min(minCard, W / (maxD + 1));
      const g = maxD > 0 ? Math.min(scorerCfg.indent, (W - frontW) / maxD) : scorerCfg.indent;
      return items.map((_, i) => ({ startInset: (depth[i] * g) / W, endInset: 0, order: i }));
    }

    best = polishBoundariesExact(items, W, best);
    best = refineSubBandsExact(items, W, best);

    return items.map((_, i) => ({
      startInset: best!.L[i] / W,
      endInset: 0,
      order: best!.order[i],
    }));
  }

  return function placeBlocks<T extends V2OverlapCard>(
    cards: readonly T[],
    dayWidth: number,
    labels: (card: T) => V2LabelGeometry,
  ): Map<string, V2Placement> {
    const out = new Map<string, V2Placement>();
    if (!cards.length || dayWidth <= 0) return out;

    const prepared: PrepCard[] = cards
      .map(card => {
        const l = labels(card);
        const showTime = Boolean(l.showTime);
        const titleGlyphs = scorer.layoutRow(l.title, 0);
        const timeGlyphs = showTime ? scorer.layoutRow(l.time, 1) : [];

        let titleTop = l.top;
        let titleBottom = Math.min(l.bottom, l.top + 20);
        if (titleGlyphs.length) {
          titleTop = l.top + Math.min(...titleGlyphs.map(g => g.top));
          titleBottom = Math.min(l.bottom, l.top + Math.max(...titleGlyphs.map(g => g.bottom)));
        }
        let timeTop = titleBottom;
        let timeBottom = Math.min(l.bottom, l.top + 36);
        if (timeGlyphs.length) {
          timeTop = l.top + Math.min(...timeGlyphs.map(g => g.top));
          timeBottom = Math.min(l.bottom, l.top + Math.max(...timeGlyphs.map(g => g.bottom)));
        }

        const tEnds = new Float64Array(titleGlyphs.length);
        for (let i = 0; i < titleGlyphs.length; i++) tEnds[i] = titleGlyphs[i].right;
        const mEnds = new Float64Array(timeGlyphs.length);
        for (let i = 0; i < timeGlyphs.length; i++) mEnds[i] = timeGlyphs[i].right;

        return {
          ...l,
          id: card.id,
          showTime: showTime && timeGlyphs.length > 0 && timeBottom <= l.bottom + EPS,
          titleGlyphs,
          timeGlyphs,
          titleTop,
          titleBottom,
          timeTop,
          timeBottom,
          tEnds,
          mEnds,
        };
      })
      .sort((a, b) => a.top - b.top || b.bottom - a.bottom || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));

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
      orderBase += group.length * (group.length + 1);
    }
    return out;
  };
}
