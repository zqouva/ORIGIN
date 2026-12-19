// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: Beijing youth event threshold screen
// @purpose: show a narrowly scoped, sourced rules check
// @timestamp: 2026-12-06
import { useMemo, useState } from 'react';
import { screenBeijing2026Event, type BeijingEvent } from './eventRules';
export function EventScreen() {
  const [event, setEvent] = useState<BeijingEvent>('taolu');
  const [registered, setRegistered] = useState(3), [representedUnits, setUnits] = useState(2), [arrived, setArrived] = useState(3);
  const result = useMemo(() => { try { return screenBeijing2026Event(event, { registered, representedUnits, arrived }); } catch { return null; } }, [event, registered, representedUnits, arrived]);
  return <section className="origin-event-screen" aria-label="Event threshold screen">
    <h4>2026 Beijing youth city games · count screening</h4>
    <p>Historic human events only. Use final counts after any permitted category adjustments. These few checks are not scoring, full rules, or an eligibility decision; robot participation is unconfirmed.</p>
    <label>Event<select value={event} onChange={e => setEvent(e.target.value as BeijingEvent)}><option value="taolu">Taolu</option><option value="sanda">Sanda individual</option></select></label>
    <div className="origin-event-counts">
      <label>Final entries / pairs<input type="number" min="0" max="10000" value={registered} onChange={e => setRegistered(e.target.valueAsNumber)} /></label>
      <label>Units represented<input type="number" min="0" max="10000" value={representedUnits} onChange={e => setUnits(e.target.valueAsNumber)} /></label>
      <label>Arrived<input type="number" min="0" max="10000" value={arrived} onChange={e => setArrived(e.target.valueAsNumber)} /></label>
    </div>
    <div aria-live="polite">{!result ? <p>Enter consistent whole-number counts.</p> : result.status === 'blocked' ? <ul>{result.findings.map((finding) => <li key={finding}>{finding}</li>)}</ul> : <p>No issue found in these count checks. All other conditions still require official review. {result.notes.join(' ')}{result.competitionFormat && ` ${result.competitionFormat}`}</p>}</div>
    <p>Sources: Beijing Municipal Sports Bureau, 2026 city games youth Taolu and Sanda event regulations (3 June 2026); cited in the integration notes.</p>
  </section>;
}
