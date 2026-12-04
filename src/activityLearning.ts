export type ActivityChoice = { name: string; at: number };

export const activityChoiceLimit = 384;
const defaultHalfLife = 28;
const alternativeHalfLives = [14, 56];
const minimumRepeatChoices = 12;
const minimumImprovement = 0.04;
const dayMilliseconds = 86_400_000;

function replay(choices: readonly ActivityChoice[], halfLife: number) {
  const scores = new Map<string, number>();
  let previous = choices[0]?.at ?? 0;
  const halfLifeMs = halfLife * dayMilliseconds;
  let reward = 0;
  let repeats = 0;
  for (const { name, at } of choices) {
    const decay = 2 ** ((previous - at) / halfLifeMs);
    const previousScore = scores.get(name);
    const ownScore = (previousScore ?? 0) * decay;
    let rank = 1;
    // Measure the choice's rank before adding this use.
    for (const [activity, score] of scores) {
      const decayed = score * decay;
      if (decayed > ownScore) rank++;
      scores.set(activity, decayed);
    }
    if (previousScore !== undefined) {
      reward += 1 / rank;
      repeats++;
    }
    scores.set(name, ownScore + 1);
    previous = at;
  }
  return { halfLife, scores, reward, repeats };
}

export function activityPopularity(choices: readonly ActivityChoice[]) {
  const ordered = [...choices].sort((a, b) => a.at - b.at);
  const baseline = replay(ordered, defaultHalfLife);
  let best = baseline;
  if (baseline.repeats >= minimumRepeatChoices) {
    const threshold = baseline.reward + baseline.repeats * minimumImprovement;
    for (const halfLife of alternativeHalfLives) {
      const candidate = replay(ordered, halfLife);
      if (candidate.reward > threshold && candidate.reward > best.reward) best = candidate;
    }
  }
  return { halfLife: best.halfLife, scores: best.scores };
}

export function decodeActivityChoices(value: string | null): ActivityChoice[] {
  if (!value) return [];
  try {
    const parsed: unknown = JSON.parse(value);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((item): item is ActivityChoice => item !== null && typeof item === 'object'
      && typeof item.name === 'string' && item.name.trim().length > 0 && item.name.length <= 256
      && typeof item.at === 'number' && Number.isFinite(item.at) && item.at >= 0)
      .sort((a, b) => a.at - b.at).slice(-activityChoiceLimit);
  } catch {
    return [];
  }
}
