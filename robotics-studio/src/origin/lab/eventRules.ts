// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: limited Beijing youth competition registration screening
// @purpose: check specific published event thresholds without claiming eligibility or scoring
// @timestamp: 2026-12-06
export type BeijingEvent = 'taolu' | 'sanda';
export type EventCounts = { registered: number; representedUnits: number; arrived: number };
export type EventScreen = { status: 'review' | 'blocked'; findings: string[]; notes: string[]; competitionFormat: string | null };
export function screenBeijing2026Event(event: BeijingEvent, counts: EventCounts): EventScreen {
  const { registered, representedUnits, arrived } = counts;
  if (![registered, representedUnits, arrived].every((value) => Number.isInteger(value) && value >= 0 && value <= 10000) || representedUnits > registered || arrived > registered || (registered > 0 && representedUnits === 0)) throw new RangeError('Enter consistent whole-number counts.');
  const findings: string[] = [], notes: string[] = [];
  if (registered < 3) findings.push('Fewer than three registrations: the event regulations do not schedule this category.');
  if (registered >= 3 && representedUnits < 2) findings.push('All registrations represent one unit: the event regulations do not schedule or rank this category.');
  if (event === 'taolu' && registered === 3 && arrived < 3) findings.push('With three registered and fewer than three arriving, this Taolu category is not held or ranked.');
  if (event === 'taolu' && registered > 3 && arrived < 3) notes.push('The cited provision does not explicitly cover this registration/attendance combination; ask the organizer.');
  if (event === 'sanda' && arrived < 2) findings.push('Fewer than two arrive: this Sanda category is not held or ranked.');
  const competitionFormat = findings.length === 0 && event === 'sanda'
    ? registered === 3 ? 'Three registered: round-robin format specified.' : 'More than three registered: single-elimination format specified.'
    : null;
  return { status: findings.length ? 'blocked' : 'review', findings, notes, competitionFormat };
}
