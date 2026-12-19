// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: virtual contact and model readiness workspace
// @purpose: provide bounded simulation and transparent research status
// @timestamp: 2026-12-06
import { useEffect, useMemo, useState } from 'react';
import type { RobotData } from '@/types';
import RobotSimulator from './RobotSimulator';
import { EventScreen } from './EventScreen';
import CodeWorkspace from './CodeWorkspace';
import { checkRobotInputs } from './designChecks';
import { LabTabs, type LabTab } from './LabTabs';

export default function RoboticsLab({ robot, onClose }: { robot: RobotData; onClose: () => void }) {
  const [tab, setTab] = useState<LabTab>('contact');
  const checks = useMemo(() => tab === 'design' ? checkRobotInputs(robot) : [], [tab, robot]);
  useEffect(() => {
    const handle = (event: KeyboardEvent) => { if (event.key === 'Escape') onClose(); };
    window.addEventListener('keydown', handle);
    return () => window.removeEventListener('keydown', handle);
  }, [onClose]);
  return <div className="origin-lab-overlay">
    <section className={`origin-lab${tab === 'tools' ? ' origin-lab--tools' : ''}`} role="dialog" aria-modal="true" aria-labelledby="origin-lab-title">
      <header className="origin-lab-head"><div><small>ORIGIN / RESEARCH</small><h2 id="origin-lab-title">Robotics lab</h2></div><button type="button" onClick={onClose} aria-label="Close robotics lab" autoFocus>×</button></header>
      <LabTabs tab={tab} onChange={setTab} />
      <div className="origin-lab-content">
        {tab === 'contact' && <RobotSimulator robot={robot} />}
        {tab === 'design' && <>
          <h3>Model input checks</h3><p className="origin-lab-lede">Review missing physical properties, collisions and joint limits.</p><p className="origin-code-notice">These checks do not establish buildability, stability or safety.</p>
          <strong>{checks.length ? `${checks.length} items to review` : 'No issues found in these limited checks'}</strong>
          <ul>{checks.slice(0, 40).map((item, index) => <li key={index}><b>{item.subject}:</b> {item.message}</li>)}</ul>
          {checks.length > 40 && <p>Showing 40 of {checks.length} findings.</p>}
          <details className="origin-runtime-details"><summary>What else is needed?</summary><p>Complete mass properties and geometry, actuator sizing, balance and contact dynamics, independent engineering review, guarded testing and emergency-stop validation.</p></details>
        </>}
        {tab === 'rules' && <>
          <h3>Competition research</h3><p className="origin-lab-lede">A limited screen of historic Beijing youth event counts.</p><EventScreen />
          <p className="origin-code-notice"><b>No automated scoring or eligibility decision.</b> These are human event rules, not confirmed robot competition rules. Ask the organizer for current requirements.</p>
          <details className="origin-runtime-details"><summary>Sources and context</summary>
            <p>Beijing's 2026 youth Taolu and Sanda regulations reference the Chinese Wushu Association's 2024 rules. Categories, judging, athlete registration and protective equipment depend on the event. The simulator does not implement these rules. See the integration notes for sources.</p>
          </details>
        </>}
        {tab === 'tools' && <>
          <CodeWorkspace />
        </>}
      </div>
    </section>
  </div>;
}
