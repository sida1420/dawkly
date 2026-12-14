import { activityChoiceLimit, activityPopularity } from './activityLearning.ts';
import type { Block, Schedule } from './calendar.ts';
import { replaceOccurrences } from './recurrence.ts';

export const icons = [
  ['', 'None'], ['💼', 'Work'], ['📚', 'Study'], ['🏃', 'Exercise'], ['🏠', 'Home'],
  ['🛒', 'Errands'], ['🍴', 'Food'], ['🎮', 'Leisure'],
] as const;

const reactions = [
  ['👍', 'Went well'], ['😊', 'Good mood'], ['😐', 'Neutral'], ['😣', 'Stressed'], ['😴', 'Tired'], ['❌', 'Went badly'],
] as const;

export function rankedReactions(schedule: Schedule) {
  const { scores } = activityPopularity(schedule.reactionChoices ?? []);
  const options: [string, string][] = reactions.map(([emoji, label]) => [emoji, label]);
  for (const emoji of scores.keys()) {
    if (!options.some(([icon]) => emoji === icon)) options.push([emoji, emoji]);
  }
  return options.sort(([a], [b]) => (scores.get(b) ?? 0) - (scores.get(a) ?? 0)).slice(0, 6);
}

export function react(schedule: Schedule, block: Block, emoji: string) {
  const reaction = block.reaction === emoji ? undefined : emoji;
  const result = replaceOccurrences(schedule, [block], [{ ...block, reaction }]);
  if (!reaction) return result;
  return { ...result, reactionChoices: [...(schedule.reactionChoices ?? []), { name: reaction, at: Date.now() }].slice(-activityChoiceLimit) };
}

export function descriptionParts(text: string) {
  const parts: { text: string; url?: string }[] = [];
  let offset = 0;
  for (const match of text.matchAll(/\bhttps?:\/\/[^\s<>"'\\]+/gi)) {
    let link = match[0].replace(/[.,;!?:]+$/, '');
    while (link.endsWith(')') && link.split(')').length > link.split('(').length) link = link.slice(0, -1);
    if (!URL.canParse(link)) continue;
    const url = new URL(link);
    if (!url.hostname || url.username || url.password) continue;
    if (offset < match.index) parts.push({ text: text.slice(offset, match.index) });
    parts.push({ text: link, url: link });
    offset = match.index + link.length;
  }
  if (offset < text.length) parts.push({ text: text.slice(offset) });
  return parts;
}

export function firstLink(text = '') {
  return descriptionParts(text).find(part => part.url)?.url;
}
