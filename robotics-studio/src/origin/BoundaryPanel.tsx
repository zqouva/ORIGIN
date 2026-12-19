// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: sutura topology analysis in the robotics workspace
// @purpose: expose the declared observational boundary without implying physical validation
// @timestamp: 2026-12-06

import { useMemo, useState } from 'react';
import { GlassSurface } from './GlassSurface';
import { analyzeTopology } from './sutura/robotBoundary';
import type { RobotData } from '@/types';

export function BoundaryPanel({ robot }: { robot: RobotData }) {
  const [open, setOpen] = useState(false);
  const result = useMemo(() => {
    if (!open) return null;
    try { return analyzeTopology(robot.links ?? {}, robot.joints ?? {}); }
    catch { return null; }
  }, [open, robot.links, robot.joints]);
  return (
    <aside className="origin-boundary" aria-label="SUTURA topology analysis">
      {open && <div className="origin-boundary-pop" data-glass-host="">
        <GlassSurface blur={12} tint={0.7} />
        <p className="origin-boundary-kicker">SUTURA / TOPOLOGY</p>
        <strong>{result ? `${result.links} links · ${result.classes} classes` : 'No model or model too large'}</strong>
        <p>Observes branch count; actions follow parent or first child. Equivalent classes are relative to this declared boundary.</p>
        <p>Not a dynamics engine or a physical safety assessment.</p>
      </div>}
      <button type="button" className="origin-boundary-button" onClick={() => setOpen(!open)} aria-expanded={open}>
        <span aria-hidden="true">✳</span> SUTURA <small>BOUNDARY</small>
      </button>
    </aside>
  );
}
