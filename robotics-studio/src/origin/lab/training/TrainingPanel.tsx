import { useEffect, useState, useRef } from 'react';
import type { RobotData } from '@/types';
import type { RapierSimulation } from '../rapierPhysics';
import { downloadFile } from '../sourceFiles';
import { importPolicy, mergePolicies, type Policy, type TrainingJoint } from './neuralPolicy';
import type { TrainingRequest } from './trainingEngine';

export function TrainingPanel({simulation, robot, policy, active, onStart, onPolicy, onRun, onStop}: {
  simulation: RapierSimulation; robot: RobotData; policy: Policy | null; active: boolean;
  onStart: () => void; onPolicy: (policy: Policy | null) => void; onRun: () => void; onStop: () => void;
}) {
  const available = [...simulation.joints.entries()].filter(([,j]) => !j.limitsEnabled() || j.limitsMax() > j.limitsMin());
  const ranked = [...available].sort(([a],[b]) => Number(!/hip|knee|ankle|leg/i.test(robot.joints[a]?.name ?? a)) - Number(!/hip|knee|ankle|leg/i.test(robot.joints[b]?.name ?? b)));
  const [selected,setSelected] = useState<string[]>(() => ranked.slice(0,12).map(([id]) => id));
  const [goal,setGoal] = useState<'recover'|'balance'>('recover');
  const [episodes,setEpisodes] = useState(20), [steps,setSteps] = useState(60), [height,setHeight] = useState(1);
  const [working,setWorking] = useState(false), [status,setStatus] = useState('');
  const [mergeFile,setMergeFile] = useState<File | null>(null), [mix,setMix] = useState(50);
  const worker = useRef<Worker | null>(null);
  useEffect(() => () => { worker.current?.terminate(); worker.current = null; }, []);
  const stop = () => { worker.current?.terminate(); worker.current = null; setWorking(false); };
  const jointFor = (id: string): TrainingJoint => {
    const joint = simulation.joints.get(id)!;
    const lower = joint.limitsEnabled() ? joint.limitsMin() : -1, upper = joint.limitsEnabled() ? joint.limitsMax() : 1;
    return {id,handle:joint.handle,lower,upper,neutral:Math.max(lower,Math.min(upper,0))};
  };
  const begin = () => {
    if (!Number.isInteger(episodes) || episodes < 2 || episodes > 500 || !Number.isInteger(steps) || steps < 20 || steps > 200 || !Number.isFinite(height) || height < .1 || height > 3 || !selected.length || selected.length > 12) { setStatus('Choose 1–12 joints and valid training settings.'); return; }
    const root = simulation.bodies.get(robot.rootLinkId);
    if (!root) { setStatus('Root body is unavailable.'); return; }
    const joints = selected.map(jointFor);
    try {
      onStart(); onPolicy(null);
      const request: TrainingRequest = {snapshot:simulation.world.takeSnapshot(),rootHandle:root.handle,bodyHandles:[...simulation.bodies.values()].map(body => body.handle),joints,goal,episodes,steps,targetHeight:height,seed:42};
      const next = new Worker(new URL('./training.worker.ts',import.meta.url),{type:'module'}); worker.current = next;
      setWorking(true); setStatus('Preparing independent simulation rollouts…');
      next.onmessage = event => {
        if (worker.current !== next) return;
        if (event.data.type === 'progress') setStatus(`Episode ${event.data.episode}/${event.data.episodes} · reward ${Number(event.data.reward).toFixed(3)} · mean ${Number(event.data.meanReward).toFixed(3)}`);
        else if (event.data.type === 'done') { onPolicy(event.data.policy as Policy); setStatus('Training finished. Download weights or test the policy in simulation.'); stop(); }
        else if (event.data.type === 'error') { setStatus(String(event.data.message)); stop(); }
      };
      next.onerror = () => { if (worker.current === next) { setStatus('Training worker failed.'); stop(); } };
      next.postMessage(request);
    } catch (error) { setStatus(error instanceof Error ? error.message : 'Could not start training.'); stop(); }
  };
  return <details className="origin-training-panel"><summary>Neural training · experimental</summary>
    <p>Train a small two-hidden-layer policy with REINFORCE in separate local Rapier rollouts. This is a research experiment, not a guarantee the robot will stand.</p>
    <div className="origin-training-grid">
      <label>Goal <select aria-label="Training goal" disabled={working} value={goal} onChange={e => setGoal(e.target.value as 'recover'|'balance')}><option value="recover">Recover from side</option><option value="balance">Stay upright</option></select></label>
      <label>Episodes <input aria-label="Training episodes" type="number" min="2" max="500" value={episodes} disabled={working} onChange={e => setEpisodes(Number(e.target.value))} /></label>
      <label>Steps per episode <input aria-label="Training steps" type="number" min="20" max="200" value={steps} disabled={working} onChange={e => setSteps(Number(e.target.value))} /></label>
      <label>Upright root height (m) <input aria-label="Training height" type="number" min="0.1" max="3" step="0.05" value={height} disabled={working} onChange={e => setHeight(Number(e.target.value))} /></label>
    </div>
    <details><summary>Map joints · {selected.length}/12</summary><div className="origin-training-joints">{available.map(([id]) => <label key={id}><input type="checkbox" disabled={working || (!selected.includes(id) && selected.length >= 12)} checked={selected.includes(id)} onChange={e => setSelected(current => e.target.checked ? [...current,id] : current.filter(item => item !== id))} /> {robot.joints[id]?.name || id}</label>)}</div></details>
    <div className="origin-lab-actions"><button type="button" disabled={working || !available.length} onClick={begin}>Train locally</button><button type="button" disabled={!working} onClick={() => { stop(); setStatus('Training stopped.'); }}>Stop training</button><button type="button" disabled={!policy || working || active} onClick={onRun}>Test policy</button><button type="button" disabled={!active} onClick={onStop}>Stop policy</button><button type="button" disabled={!policy || working} onClick={() => policy && downloadFile(JSON.stringify(policy,null,2),'origin-neural-policy.json','application/json')}>Download weights</button></div>
    <label className="origin-training-import">Import compatible weights <input type="file" aria-label="Import neural weights" accept="application/json,.json" disabled={working || active} onChange={async e => { const file=e.currentTarget.files?.[0]; e.currentTarget.value=''; if (!file) return; try { if (file.size>1024*1024) throw new Error('Policy file exceeds 1 MiB.'); const loaded=importPolicy(JSON.parse(await file.text()),available.map(([id]) => jointFor(id))); onPolicy(loaded); setStatus(loaded.training.merge ? 'Loaded merged policy; it has not been evaluated.' : `Loaded policy trained for ${loaded.training.episodes} episodes.`); } catch (error) { setStatus(error instanceof Error ? error.message : 'Could not load weights.'); } }} /></label>
    <details className="origin-training-merge"><summary>Merge compatible models</summary>
      <p>Average the current policy with a second ORIGIN policy. Joint order, limits and network architecture must match. This does not guarantee combined or retained skills; test the result in simulation. Save your original weights first.</p>
      <label>Second weights file <input type="file" aria-label="Second neural weights" accept="application/json,.json" disabled={working || active} onChange={e => setMergeFile(e.currentTarget.files?.[0] ?? null)} /></label>
      <label>Second model weight: {mix}% <input aria-label="Second model weight" type="range" min="0" max="100" value={mix} disabled={working || active} onChange={e => setMix(Number(e.target.value))} /></label>
      <button type="button" disabled={!policy || !mergeFile || working || active} onClick={async () => { try { if (!policy || !mergeFile) return; if (mergeFile.size>1024*1024) throw new Error('Policy file exceeds 1 MiB.'); const other=importPolicy(JSON.parse(await mergeFile.text()),available.map(([id]) => jointFor(id))); const combined=mergePolicies(policy,other,mix/100); onPolicy(combined); setStatus('Merged weights loaded. The merged policy has not been evaluated; test or download it.'); } catch (error) { setStatus(error instanceof Error ? error.message : 'Could not merge weights.'); } }}>Merge weights</button>
    </details>
    <p role="status" aria-live="polite">{status || 'Start a Rapier simulation, select joints and train locally.'}</p>
    <p>Reward favors root height and upright orientation, with approximate virtual motors. Recovery starts from a synthetic sideways pose. Training uses no video, language model, hardware or sensor data. Hugging Face, video ingestion and large-scale training need a separate backend.</p>
  </details>;
}
