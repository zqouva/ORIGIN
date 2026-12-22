import { lazy, Suspense } from 'react';
import type { RobotData } from '@/types';
import type { AssemblySceneProjection } from '@/core/robot/assemblySceneProjection';
import { useWorkbenchStore } from '../workbench/workbenchStore';
const RoboticsLab = lazy(() => import('./RoboticsLab'));
export function LabLauncher({ robot, projection }: { robot: RobotData; projection: AssemblySceneProjection }) {
  const tool = useWorkbenchStore(s => s.tool), close = useWorkbenchStore(s => s.close);
  if (tool !== 'simulation' && tool !== 'overview') return null;
  const initialTab = tool === 'overview' ? 'overview' : 'contact';
  return <Suspense fallback={<div className="origin-lab-loading" role="status">Loading…</div>}><RoboticsLab key={tool} robot={robot} projection={projection} initialTab={initialTab} onClose={close} /></Suspense>;
}
