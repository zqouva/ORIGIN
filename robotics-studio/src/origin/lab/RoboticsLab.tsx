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
import { analyzeTopology } from '../sutura/robotBoundary';
import { useAssetsStore } from '@/store/assetsStore';
import { ANIMATION_PATH, readAnimation } from '../animation/animation';
import { EMBEDDED_CODE_PATH, readEmbeddedCode } from './embeddedCode';
import { useWorkbenchStore } from '../workbench/workbenchStore';

export default function RoboticsLab({ robot, onClose, initialTab = 'contact' }: { robot: RobotData; onClose: () => void; initialTab?: LabTab }) {
  const animationText = useAssetsStore(s => s.allFileContents[ANIMATION_PATH]);
  const codeText = useAssetsStore(s => s.allFileContents[EMBEDDED_CODE_PATH]);
  const [tab, setTab] = useState<LabTab>(initialTab);
  const [unsavedCode, setUnsavedCode] = useState(false);
  const confirmLeave = () => !unsavedCode || window.confirm('Some code projects are not attached or saved. Leave and discard those changes?');
  const closeLab = () => { if (confirmLeave()) onClose(); };
  const boundary = useMemo(() => { try { return tab === 'boundary' ? analyzeTopology(robot.links, robot.joints) : null; } catch { return null; } }, [tab, robot]);
  const checks = useMemo(() => tab === 'design' ? checkRobotInputs(robot) : [], [tab, robot]);
  useEffect(() => {
    const handle = (event: KeyboardEvent) => { if (event.key === 'Escape') { if (!unsavedCode || window.confirm('Some code projects are not attached or saved. Leave and discard those changes?')) onClose(); } };
    window.addEventListener('keydown', handle);
    return () => window.removeEventListener('keydown', handle);
  }, [onClose, unsavedCode]);
  return <div className="origin-lab-overlay">
    <section className={`origin-lab${tab === 'tools' ? ' origin-lab--tools' : ''}`} role="dialog" aria-modal="true" aria-labelledby="origin-lab-title">
      <header className="origin-lab-head"><div><small>ORIGIN / RESEARCH</small><h2 id="origin-lab-title">Robotics lab</h2></div><button type="button" onClick={closeLab} aria-label="Close robotics lab">×</button></header>
      <LabTabs tab={tab} onChange={next => { if (next === tab) return; if (tab !== 'tools' || confirmLeave()) { setUnsavedCode(false); setTab(next); } }} />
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
        {tab === 'overview' && <><h3>{robot.name || 'Project'}</h3><div className="origin-overview-grid"><div><b>{Object.keys(robot.links).length}</b><span>Links</span></div><div><b>{Object.keys(robot.joints).length}</b><span>Joints</span></div><div><b>{readAnimation(animationText).frames.length}</b><span>Keyframes</span></div><div><b>{readEmbeddedCode(codeText)?.files.length ?? 0}</b><span>Code files</span></div></div><div className="origin-lab-actions"><button type="button" onClick={() => useWorkbenchStore.getState().open('animation')}>Animation</button><button type="button" onClick={() => useWorkbenchStore.getState().open('code')}>Code</button><button type="button" onClick={() => useWorkbenchStore.getState().open('simulation')}>Simulation</button></div></>}
        {tab === 'boundary' && <><h3>SUTURA boundary</h3><p>{boundary ? `${boundary.links} links · ${boundary.classes} classes · ${boundary.rounds} rounds` : 'No supported model'}</p><small>Topology only · not a physics or safety check.</small></>}
        {tab === 'tools' && <>
          <CodeWorkspace robot={robot} onDirtyChange={setUnsavedCode} />
        </>}
      </div>
    </section>
  </div>;
}
