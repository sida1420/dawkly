export const bindings = {
  previousWeek: ['Ctrl+ArrowLeft','Previous week'], nextWeek: ['Ctrl+ArrowRight','Next week'], currentWeek: ['Ctrl+Home','Today'],
  previous: ['Alt+PageUp','Previous week'], next: ['Alt+PageDown','Next week'], today: ['Alt+Home','Today'],
  settings: ['Ctrl+,','Settings'], planned: ['Ctrl+Shift+P','Planned time'], analyze: ['Ctrl+Shift+A','Analyze'],
  shortcuts: ['Ctrl+/','Keyboard shortcuts'],
  undo: ['Ctrl+Z','Undo'], redo: ['Ctrl+Y','Redo'], redoAlt: ['Ctrl+Shift+Z','Redo'],
  copy: ['Ctrl+C','Copy block'], paste: ['Ctrl+V','Paste at selected time'], duplicate: ['Ctrl+D','Duplicate'],
  transfer: ['Ctrl+Shift+M','Move or copy…'], time: ['F2','Edit time'], remove: ['Delete','Delete selection'],
  quit: ['Ctrl+Shift+Q','Quit Dawkly on Windows'],
} as const;

type Key = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;
export function commandFor(event: Key) {
  const chord = (event.ctrlKey || event.metaKey ? 'Ctrl+' : '') + (event.altKey ? 'Alt+' : '')
    + (event.shiftKey ? 'Shift+' : '') + event.key;
  return (Object.keys(bindings) as (keyof typeof bindings)[]).find(id => bindings[id][0].toLowerCase() === chord.toLowerCase());
}

export const access = {
  details: ['E','Edit block'], time: ['T','Edit time'], color: ['C','Edit color'], notifications: ['N','Notifications'],
  link: ['L','Open first link'], repeat: ['R','Repeat or edit repeat'],
  duplicate: ['D','Duplicate'], transfer: ['M','Move or copy…'], reactions: ['G','Reactions'],
} as const;

const direct = new Map<string, string>();
for (const [keys, label] of Object.values(bindings)) {
  direct.set(label, [direct.get(label), keys].filter(Boolean).join(' / '));
}

export const reference = {
  'Timetable and selection': Array.from(direct, ([label, keys]) => [keys, label]),
  'Navigation': [
    ['Enter / Space','Create on an empty day'], ['Enter','Edit focused block'], ['Arrows','Select adjacent block'],
    ['Tab / Shift+Tab','Next or previous block'], ['Home / End','First or last block of week'],
    ['Ctrl+Up / Down','Move focus only'], ['Ctrl+Space','Toggle selection'], ['Menu / Shift+F10','Block actions'],
    ['Ctrl+plus / minus','Zoom in or out'], ['Ctrl+0','Fit full day'],
  ],
  'Block menu': [...Object.values(access), ['← / →','Choose reaction'], ['Enter / Space','Apply or remove reaction']],
  'Planning and editors': [
    ['Tab','Move to next control or suggestion'], ['Enter','Confirm choice or open Copy previous week'],
    ['Shift','Preview while Copy has focus'], ['Shift+Enter','Copy previous week immediately'],
    ['Space','Toggle filter'], ['Ctrl+Enter','Save editor'], ['Esc','Dismiss or cancel'],
  ],
};
