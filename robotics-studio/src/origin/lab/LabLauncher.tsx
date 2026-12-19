// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: on-demand robotics research workspace
// @purpose: load lab features only when requested
// @timestamp: 2026-12-06
import { lazy, Suspense, useState } from 'react';
import type { RobotData } from '@/types';
const RoboticsLab = lazy(() => import('./RoboticsLab'));
export function LabLauncher({ robot }: { robot: RobotData }) {
  const [open, setOpen] = useState(false);
  return <><button className="origin-lab-launch" type="button" onClick={() => setOpen(true)}>ROBOTICS LAB</button>
    {open && <Suspense fallback={<div className="origin-lab-loading" role="status">Loading lab…</div>}><RoboticsLab robot={robot} onClose={() => setOpen(false)} /></Suspense>}
  </>;
}
