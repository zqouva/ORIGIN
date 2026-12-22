import { useState } from 'react';
import type { RobotData } from '@/types';
import CodeWorkspace from './CodeWorkspace';

/** Dedicated in-app code workspace; source and runtimes are local unless explicitly stated otherwise. */
export default function CodeStudio({ robot, onClose }: { robot: RobotData; onClose: () => void }) {
  const [unsaved, setUnsaved] = useState(false);
  const close = () => {
    if (!unsaved || window.confirm('Some code projects are not attached or saved. Leave and discard those changes?')) onClose();
  };
  return <div className="origin-lab-overlay origin-code-studio-overlay">
    <section className="origin-lab origin-lab--tools origin-code-studio" role="dialog" aria-modal="true" aria-labelledby="origin-code-studio-title">
      <header className="origin-lab-head"><div><small>ORIGIN / ASSET BUILDER</small><h2 id="origin-code-studio-title">Code workspace</h2></div><button type="button" onClick={close} aria-label="Close code workspace">×</button></header>
      <div className="origin-lab-content"><CodeWorkspace robot={robot} onDirtyChange={setUnsaved} /></div>
    </section>
  </div>;
}
