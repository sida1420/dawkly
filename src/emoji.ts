import data from '@emoji-mart/data/sets/15/native.json' with { type: 'json' };
import type { EmojiMartData } from '@emoji-mart/data';

export const categories = [
  ['Recent', '🕓'], ['Smileys & people', '🙂'], ['Animals & nature', '🐻'], ['Food & drink', '🍎'],
  ['Activities', '⚽'], ['Travel & places', '🚗'], ['Objects', '💡'], ['Symbols', '❤️'], ['Flags', '🏁'],
] as const;

const catalog: EmojiMartData = data;
const sections = catalog.categories.map(category => category.emojis.map(id => {
  const { skins, name, keywords } = catalog.emojis[id];
  const icon = skins[0].native;
  return { icon, name, words: [name, id, ...keywords].join(' ').replaceAll('_', ' ').toLowerCase() };
}));
const all = sections.flat();
const byIcon = new Map(all.map(item => [item.icon, item]));

export function emojiGroups(history: { name: string }[], category: number, query: string) {
  const q = query.trim().toLowerCase();
  if (q) {
    const terms = q.split(/\s+/);
    const matches = all.filter(item => item.icon === q || terms.every(term => item.words.includes(term)));
    const rank = (item: typeof all[number]) => {
      const name = item.name.toLowerCase();
      return item.icon === q || name === q ? 0 : name.startsWith(q) ? 1 : 2;
    };
    return [{ label: matches.length ? 'Results' : 'No matches', items: matches.sort((a, b) => rank(a) - rank(b)) }];
  }
  if (category) return [{ label: categories[category][0], items: sections[category - 1] }];
  const recent = [...new Set(history.map(entry => entry.name).reverse())].slice(0, 8);
  const items = recent.map(icon => byIcon.get(icon) ?? { icon, name: icon, words: '' });
  return [
    ...(items.length ? [{ label: 'Recent', items }] : []),
    { label: categories[1][0], items: sections[0].filter(item => !recent.includes(item.icon)) },
  ];
}
