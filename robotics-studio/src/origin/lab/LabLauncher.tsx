import { lazy, Suspense } from 'react';
import type { RobotData } from '@/types';
import { useWorkbenchStore } from '../workbench/workbenchStore';
const RoboticsLab = lazy(() => import('./RoboticsLab'));
export function LabLauncher({ robot }: { robot: RobotData }) {
  const tool = useWorkbenchStore(s => s.tool), close = useWorkbenchStore(s => s.close);
  if (tool !== 'simulation' && tool !== 'code' && tool !== 'boundary' && tool !== 'overview') return null;
  const initialTab = tool === 'code' ? 'tools' : tool === 'boundary' ? 'boundary' : tool === 'overview' ? 'overview' : 'contact';
  return <Suspense fallback={<div className="origin-lab-loading" role="status">Loading…</div>}><RoboticsLab key={tool} robot={robot} initialTab={initialTab} onClose={close} /></Suspense>;
}
