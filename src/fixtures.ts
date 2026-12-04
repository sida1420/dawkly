import { DAY, blockForActivity, type Activity, type Schedule } from './calendar';

export const palette = ['#347660', '#385ea1', '#8a54a2', '#b4632e', '#32808a', '#a2496e', '#68733a', '#727b88'];

export function exampleSchedule(monday: number): Schedule {
  const activities: Activity[] = [
    { id: 'study', name: 'Deep study', color: palette[0], description: 'Review notes, then work through the practice problems.' },
    { id: 'coding', name: 'Side project', color: palette[1], description: 'Pick one task and leave a note for the next session.' },
    { id: 'exercise', name: 'Strength training', color: palette[2] },
    { id: 'class', name: 'University', color: palette[3] },
    { id: 'lunch', name: 'Lunch break', color: palette[4] },
    { id: 'reading', name: 'Reading', color: palette[5] },
    { id: 'planning', name: 'Weekly review', color: palette[6] },
    { id: 'errand', name: 'Errands', color: palette[7] },
  ];
  const ordinary: [day: number, start: number, end: number, activity: number][] = [
    [0, 510, 630, 0], [0, 720, 765, 4], [0, 825, 930, 1], [0, 1005, 1065, 2],
    [1, 540, 660, 3], [1, 690, 750, 5], [1, 795, 900, 1],
    [2, 510, 615, 0], [2, 570, 645, 3], [2, 720, 765, 4], [2, 945, 1020, 2],
    [3, 555, 660, 3], [3, 720, 765, 4], [3, 825, 930, 0], [3, 975, 1020, 5],
    [4, 525, 615, 1], [4, 630, 690, 0], [4, 795, 900, 3], [4, 960, 1020, 2],
    [5, 570, 630, 2], [5, 675, 720, 7], [5, 840, 930, 5],
    [6, 600, 690, 5], [6, 960, 1020, 6],
  ];
  const busy: typeof ordinary = [
    ...ordinary, [0, 555, 660, 1], [0, 570, 600, 5], [1, 560, 580, 0], [1, 565, 605, 2],
    [2, 585, 605, 1], [2, 645, 660, 7], [3, 570, 585, 5], [3, 575, 625, 1],
    [4, 545, 610, 3], [4, 555, 570, 5], [5, 585, 610, 7],
    [4, 1410, 1470, 5],
  ];
  const rows = [
    ...ordinary.slice(0, 15).map(([day, start, end, activity]) => [day - 7, start, end, activity] as const),
    ...ordinary,
    ...busy.map(([day, start, end, activity]) => [day + 7, start, end, activity] as const),
  ];
  return {
    activities,
    blocks: rows.map(([day, start, end, index], id) => blockForActivity(`example-${id}`, activities[index], {
      start: (monday + day) * DAY + start, end: (monday + day) * DAY + end,
    })),
  };
}
