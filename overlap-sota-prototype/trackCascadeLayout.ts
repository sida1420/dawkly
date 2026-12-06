export type OverlapCard = {
  id: string;
};

export type CardLabelGeometry = {
  top: number;
  bottom: number;
  title: string;
  time: string;
  showTime: boolean;
};

export type OverlapPlacement = {
  startInset: number;
  endInset: number;
  order: number;
};

export type LineWidthFn = (text: string, bold: boolean) => number;

export type TrackCascadeConfig = {
  inset: number;
  titleBand: number;
  timeBand: number;
  indent: number;
  minCard: number;
  equalTolerance: number;
  subBandGain: number;
};

export const TRACK_CASCADE_DEFAULTS: TrackCascadeConfig = {
  inset: 15,
  titleBand: 19,
  timeBand: 32,
  indent: 14,
  minCard: 20,
  equalTolerance: 0.03,
  subBandGain: 0.08,
};

type PreparedItem = CardLabelGeometry & {
  id: string;
  titleEnd: number;
  timeEnd: number;
  tPre: Float64Array;
  mPre: Float64Array;
};

type TrackSolution = {
  B: Float64Array;
  g: number;
  score: number;
  track: Int32Array;
  depth: Int32Array;
  K: number;
  minCardEff: number;
};

const overlapsY = (a: { top: number; bottom: number }, b: { top: number; bottom: number }) =>
  a.top < b.bottom && b.top < a.bottom;

/**
 * Track-Cascade Layout (TCL):
 * Partitions each vertical overlap cluster into K horizontal tracks (K >= title-band chromatic number)
 * where cards within each track cascade rightward by indent g and expand rightward behind higher tracks.
 *
 * Because paint order is `track * n + index`, every overlapping pair `(i, j)` with `order[j] > order[i]`
 * automatically satisfies `L[j] >= L[i] + g`, guaranteeing the rightward-indent invariant and reachable
 * move/resize handles while eliminating single-stack staircase collapse and unbounded chain drift.
 *
 * Track boundaries `0 = B_0 < B_1 < ... < B_K = W` are solved globally via factored 1D dynamic
 * programming (avoiding coordinate-descent local optima), refined to 1px precision, snapped to equal
 * lanes when adaptive widths do not meaningfully improve readability, and polished with guarded
 * per-card sub-band alignment.
 */
export function createTrackCascadePlacer(
  lineWidth: LineWidthFn,
  cfg: Partial<TrackCascadeConfig> = {},
) {
  const c: TrackCascadeConfig = { ...TRACK_CASCADE_DEFAULTS, ...cfg };
  const prefixCache = new Map<string, Float64Array>();

  function prefix(text: string, bold: boolean): Float64Array {
    const key = (bold ? 'b:' : 'n:') + text;
    let arr = prefixCache.get(key);
    if (!arr) {
      arr = new Float64Array(text.length + 1);
      for (let i = 1; i <= text.length; i++) arr[i] = lineWidth(text.slice(0, i), bold);
      if (prefixCache.size > 2048) prefixCache.clear();
      prefixCache.set(key, arr);
    }
    return arr;
  }

  function countFit(p: Float64Array, avail: number): number {
    const len = p.length - 1;
    if (len === 0 || avail <= 0) return 0;
    if (p[len] <= avail) return len;
    let lo = 0;
    let hi = len;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (p[mid] <= avail) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }

  function cardScore(it: PreparedItem, tSpan: number, mSpan: number): number {
    const tLen = it.tPre.length - 1;
    let s = 0;
    if (tLen > 0) {
      const tv = countFit(it.tPre, tSpan - c.inset);
      if (tv === 0) s -= 1.0;
      else s += Math.sqrt(tv / tLen) + 0.18 * Math.log1p(tv);
    } else {
      s += 1;
    }
    if (it.showTime) {
      const mLen = it.mPre.length - 1;
      if (mLen > 0) {
        const mv = countFit(it.mPre, mSpan - c.inset);
        s += 0.28 * (mv / mLen) + (mv === mLen ? 0.04 : 0);
      }
    }
    return s;
  }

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

  function assignTracks(items: readonly PreparedItem[], K: number, mode: 0 | 1 | 2) {
    const n = items.length;
    const track = new Int32Array(n);
    const depth = new Int32Array(n);
    const trackItems: number[][] = Array.from({ length: K }, () => []);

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
            if (it.top < prev.titleEnd) titleConflict = true;
            if (prev.showTime && it.top < prev.timeEnd) timeConflict = true;
          }
        }
        const d = maxD + 1;
        let rank: number;
        if (mode === 0) {
          // Body-first: prefer disjoint body (d=0), then clean header, then time conflict
          const tier = !bodyOv ? 0 : !titleConflict ? (timeConflict ? 2 : 1) : 3;
          rank = tier * 10000 + d * 100 + t;
        } else if (mode === 1) {
          // Cascade-first: reuse shallow non-conflicting track before opening a new track
          const isEmpty = members.length === 0;
          if (!titleConflict && !isEmpty && d <= 2) rank = (timeConflict ? 500 : 0) + d * 100 + t;
          else if (isEmpty) rank = 1000 + t;
          else if (!titleConflict) rank = 2000 + d * 100 + t;
          else rank = 10000 + d * 100 + t;
        } else {
          // Min-depth: spread cards evenly across tracks while avoiding title conflicts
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

  function optimizeBoundaries(
    items: readonly PreparedItem[],
    W: number,
    track: Int32Array,
    depth: Int32Array,
    K: number,
  ): TrackSolution | null {
    const n = items.length;
    const maxDepth = new Int32Array(K);
    const byTrack: number[][] = Array.from({ length: K }, () => []);
    for (let i = 0; i < n; i++) {
      const t = track[i];
      byTrack[t].push(i);
      if (depth[i] > maxDepth[t]) maxDepth[t] = depth[i];
    }

    let totalDepth = 0;
    for (let t = 0; t < K; t++) totalDepth += maxDepth[t];
    const minCardEff = Math.min(c.minCard, Math.max(8, W / K));
    const availForIndents = Math.max(0, W - K * minCardEff);
    const g = totalDepth > 0 ? Math.min(c.indent, availForIndents / totalDepth) : c.indent;

    const minTrackW = new Float64Array(K);
    let minTotalW = 0;
    for (let t = 0; t < K; t++) {
      minTrackW[t] = maxDepth[t] * g + minCardEff;
      minTotalW += minTrackW[t];
    }
    if (minTotalW > W + 1e-6) return null;

    const sameTitleSpan = new Float64Array(n).fill(Infinity);
    const sameTimeSpan = new Float64Array(n).fill(Infinity);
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
        const hitsTitle = b.top < a.titleEnd && b.bottom > a.top;
        const hitsTime = a.showTime && b.top < a.timeEnd && b.bottom > a.titleEnd;
        if (tj === ti) {
          const diff = (depth[j] - depth[i]) * g;
          if (hitsTitle && diff < sameTitleSpan[i]) sameTitleSpan[i] = diff;
          if (hitsTime && diff < sameTimeSpan[i]) sameTimeSpan[i] = diff;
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

    function evalExact(B: Float64Array): number {
      let total = 0;
      for (let i = 0; i < n; i++) {
        const ti = track[i];
        const Li = B[ti] + depth[i] * g;
        const tbt = titleBlockTrack[i];
        const tRight = tbt < K ? B[tbt] + titleBlockDepth[i] * g : W;
        const tSpan = Math.min(sameTitleSpan[i], tRight - Li);
        let mSpan = tSpan;
        if (items[i].showTime) {
          const mbt = timeBlockTrack[i];
          const mRight = mbt < K ? B[mbt] + timeBlockDepth[i] * g : W;
          mSpan = Math.min(sameTimeSpan[i], mRight - Li);
        }
        total += cardScore(items[i], tSpan, mSpan);
      }
      return total;
    }

    const Beq = new Float64Array(K + 1);
    let eqFeasible = true;
    for (let t = 0; t <= K; t++) Beq[t] = (t / K) * W;
    for (let t = 0; t < K; t++) if (Beq[t + 1] - Beq[t] < minTrackW[t] - 1e-6) eqFeasible = false;

    if (K === 1) {
      const B = new Float64Array([0, W]);
      return { B, g, score: evalExact(B), track, depth, K, minCardEff };
    }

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
            const span = W - (x + depth[i] * g);
            s += cardScore(items[i], Math.min(sameTitleSpan[i], span), Math.min(sameTimeSpan[i], span));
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
            const tSpan = Math.min(sameTitleSpan[i], w + (titleBlockDepth[i] - depth[i]) * g);
            const mSpan = items[i].showTime
              ? Math.min(sameTimeSpan[i], w + (timeBlockDepth[i] - depth[i]) * g)
              : tSpan;
            s += cardScore(items[i], tSpan, mSpan);
          }
          localTable[d] = s;
        }
        if (yHi === S && lastDiffers) {
          for (let xi = xLo; xi <= xHi; xi++) {
            const w = W - pos[xi];
            let s = 0;
            for (let m = 0; m < localCards.length; m++) {
              const i = localCards[m];
              const tSpan = Math.min(sameTitleSpan[i], w + (titleBlockDepth[i] - depth[i]) * g);
              const mSpan = items[i].showTime
                ? Math.min(sameTimeSpan[i], w + (timeBlockDepth[i] - depth[i]) * g)
                : tSpan;
              s += cardScore(items[i], tSpan, mSpan);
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
          yReg[yi] = -0.015 * dev * dev;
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
              const tbt = titleBlockTrack[i];
              const tRight = tbt === K ? W
                : tbt === t + 1 ? y + titleBlockDepth[i] * g
                : y + ((tbt - (t + 1)) / (K - (t + 1))) * (W - y) + titleBlockDepth[i] * g;
              const tSpan = Math.min(sameTitleSpan[i], tRight - Li);
              let mSpan = tSpan;
              if (items[i].showTime) {
                const mbt = timeBlockTrack[i];
                const mRight = mbt === K ? W
                  : mbt === t + 1 ? y + timeBlockDepth[i] * g
                  : y + ((mbt - (t + 1)) / (K - (t + 1))) * (W - y) + timeBlockDepth[i] * g;
                mSpan = Math.min(sameTimeSpan[i], mRight - Li);
              }
              val += cardScore(items[i], tSpan, mSpan);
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

    const B = new Float64Array(K + 1);
    B[K] = W;
    let cur = S;
    if (dp[S] === -Infinity) {
      if (eqFeasible) {
        B.set(Beq);
      } else {
        let acc = 0;
        const slack = Math.max(0, W - minTotalW);
        for (let t = 0; t < K; t++) {
          B[t] = acc;
          acc += minTrackW[t] + slack / K;
        }
        B[K] = W;
      }
    } else {
      for (let t = K - 1; t >= 1; t--) {
        cur = parent[t][cur];
        B[t] = pos[cur];
      }
    }

    // 1px local polish around DP solution
    let bestScore = evalExact(B);
    for (let pass = 0; pass < 2; pass++) {
      let moved = false;
      for (let t = 1; t < K; t++) {
        const lo = Math.ceil(B[t - 1] + minTrackW[t - 1]);
        const hi = Math.floor(B[t + 1] - minTrackW[t]);
        if (lo > hi) continue;
        const orig = B[t];
        let bestX = orig;
        const eqX = (t / K) * W;
        let bestReg = bestScore - 0.015 * Math.pow((orig - eqX) / W, 2);

        const radius = step + 2;
        const loR = Math.max(lo, Math.round(orig) - radius);
        const hiR = Math.min(hi, Math.round(orig) + radius);
        for (let v = loR; v <= hiR; v++) {
          B[t] = v;
          const sc = evalExact(B);
          const reg = sc - 0.015 * Math.pow((v - eqX) / W, 2);
          if (reg > bestReg + 1e-9) {
            bestReg = reg;
            bestScore = sc;
            bestX = v;
            moved = true;
          }
        }
        if (eqX >= lo && eqX <= hi) {
          B[t] = eqX;
          const sc = evalExact(B);
          if (sc > bestReg + 1e-9) {
            bestReg = sc;
            bestScore = sc;
            bestX = eqX;
            moved = true;
          }
        }
        B[t] = bestX;
      }
      if (!moved) break;
    }

    if (eqFeasible) {
      const eqScore = evalExact(Beq);
      if (bestScore - eqScore <= c.equalTolerance) {
        B.set(Beq);
        bestScore = eqScore;
      }
    }

    return { B, g, score: bestScore, track, depth, K, minCardEff };
  }

  function refineSubBands(items: readonly PreparedItem[], W: number, sol: TrackSolution) {
    const n = items.length;
    const { B, g, track, depth, K, minCardEff } = sol;
    const L = new Float64Array(n);
    const order = new Int32Array(n);
    for (let i = 0; i < n; i++) {
      L[i] = B[track[i]] + depth[i] * g;
      order[i] = track[i] * n + i;
    }
    if (K < 2) return { L, order };

    function scoreAll(curL: Float64Array): number {
      let s = 0;
      for (let i = 0; i < n; i++) {
        const a = items[i];
        let tCut = W;
        let mCut = W;
        for (let j = 0; j < n; j++) {
          if (order[j] <= order[i]) continue;
          const b = items[j];
          if (!overlapsY(a, b)) continue;
          if (b.top < a.titleEnd && b.bottom > a.top && curL[j] < tCut) tCut = curL[j];
          if (a.showTime && b.top < a.timeEnd && b.bottom > a.titleEnd && curL[j] < mCut) mCut = curL[j];
        }
        s += cardScore(a, Math.max(0, tCut - curL[i]), Math.max(0, mCut - curL[i]));
      }
      return s;
    }

    let baseScore = scoreAll(L);
    for (let i = 0; i < n; i++) {
      if (track[i] === 0 && depth[i] === 0) continue;
      let lo = 0;
      let hi = W - minCardEff;
      const a = items[i];
      for (let j = 0; j < n; j++) {
        if (i === j || !overlapsY(a, items[j])) continue;
        if (order[j] < order[i]) lo = Math.max(lo, L[j] + g);
        else hi = Math.min(hi, L[j] - g);
      }
      if (lo >= hi - 1) continue;

      const orig = L[i];
      const cands = new Set<number>([Math.ceil(lo), Math.floor(hi)]);
      const ownT = a.tPre[a.tPre.length - 1];
      const ownM = a.showTime ? a.mPre[a.mPre.length - 1] : 0;
      for (const need of [ownT, ownM]) {
        if (need > 0) {
          const v = Math.floor(W - c.inset - need);
          if (v >= lo && v <= hi) cands.add(v);
        }
      }
      for (let j = 0; j < n; j++) {
        if (L[j] >= lo && L[j] <= hi) cands.add(L[j]);
      }

      let bestX = orig;
      let bestSc = baseScore;
      for (const v of cands) {
        if (Math.abs(v - orig) < 1) continue;
        L[i] = v;
        const sc = scoreAll(L);
        if (sc > bestSc + c.subBandGain) {
          bestSc = sc;
          bestX = v;
        }
      }
      L[i] = bestX;
      baseScore = bestSc;
    }

    return { L, order };
  }

  function solveCluster(items: readonly PreparedItem[], W: number) {
    const n = items.length;
    if (n === 1) return [{ id: items[0].id, startInset: 0, endInset: 0, order: 0 }];

    const chiTitle = maxOverlap(items.map(it => [it.top, it.titleEnd] as [number, number]));
    const chiBody = maxOverlap(items.map(it => [it.top, it.bottom] as [number, number]));
    const maxK = Math.min(n, Math.max(1, Math.floor(W / Math.max(10, Math.min(c.minCard, W / Math.max(1, chiTitle))))));
    const minK = Math.min(chiTitle, maxK);

    const candK = new Set<number>();
    for (const k of [minK, minK + 1, chiBody, 2, 3]) {
      if (k >= minK && k <= maxK) candK.add(k);
    }
    if (candK.size === 0) candK.add(Math.max(1, minK));

    let best: TrackSolution | null = null;
    let bestObjective = -Infinity;

    for (const K of candK) {
      const modes: (0 | 1 | 2)[] = K === 1 ? [0] : [0, 1, 2];
      const seenKeys = new Set<string>();
      for (const mode of modes) {
        const asg = assignTracks(items, K, mode);
        if (asg.K < minK) continue;
        const sig = `${asg.K}:${asg.track.join(',')}|${asg.depth.join(',')}`;
        if (seenKeys.has(sig)) continue;
        seenKeys.add(sig);

        const sol = optimizeBoundaries(items, W, asg.track, asg.depth, asg.K);
        if (!sol) continue;

        const lefts = new Set<number>();
        for (let i = 0; i < n; i++) lefts.add(Math.round(sol.B[sol.track[i]] + sol.depth[i] * sol.g));
        const obj = sol.score - 0.025 * lefts.size;
        if (obj > bestObjective + 1e-9) {
          bestObjective = obj;
          best = sol;
        }
      }
    }

    if (!best) {
      const asg = assignTracks(items, 1, 0);
      let maxD = 0;
      for (let i = 0; i < n; i++) if (asg.depth[i] > maxD) maxD = asg.depth[i];
      const g = maxD > 0 ? Math.min(c.indent, (W - Math.min(c.minCard, W / (maxD + 1))) / maxD) : c.indent;
      return items.map((it, i) => ({
        id: it.id,
        startInset: (asg.depth[i] * g) / W,
        endInset: 0,
        order: i,
      }));
    }

    const { L, order } = refineSubBands(items, W, best);
    return items.map((it, i) => ({
      id: it.id,
      startInset: L[i] / W,
      endInset: 0,
      order: order[i],
    }));
  }

  return function placeBlocks<T extends OverlapCard>(
    cards: readonly T[],
    dayWidth: number,
    labels: (card: T) => CardLabelGeometry,
  ): Map<string, OverlapPlacement> {
    const out = new Map<string, OverlapPlacement>();
    if (!cards.length || dayWidth <= 0) return out;

    const items: PreparedItem[] = cards
      .map(card => {
        const l = labels(card);
        const showTime = Boolean(l.showTime);
        return {
          ...l,
          id: card.id,
          showTime,
          titleEnd: Math.min(l.bottom, l.top + c.titleBand),
          timeEnd: Math.min(l.bottom, l.top + (showTime ? c.timeBand : c.titleBand)),
          tPre: prefix(l.title, true),
          mPre: showTime ? prefix(l.time, false) : prefix('', false),
        };
      })
      .sort((a, b) => a.top - b.top || b.bottom - a.bottom || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));

    let orderBase = 0;
    for (let i = 0, after = 0; i < items.length; i = after) {
      let end = items[i].bottom;
      for (after = i + 1; after < items.length && items[after].top < end; after++) {
        if (items[after].bottom > end) end = items[after].bottom;
      }
      const group = items.slice(i, after);
      const placed = solveCluster(group, dayWidth);
      for (const p of placed) {
        out.set(p.id, { startInset: p.startInset, endInset: p.endInset, order: orderBase + p.order });
      }
      orderBase += group.length * (group.length + 1);
    }
    return out;
  };
}
