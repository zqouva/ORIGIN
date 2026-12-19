import { useCallback, useEffect, useRef, useState } from 'react';
import type { RobotData, RobotFile } from '@/types';
import type { ViewerJointMotionStateValue } from '@/shared/components/3d/robot/types';
import { useAssetsStore } from '@/store/assetsStore';
import { ANIMATION_PATH, capturePose, interpolate, readAnimation, type Animation, type Frame } from './animation';
import { useAnimationPreview } from './animationPreview';
import './animation.css';

export function AnimationPanel({ robot, motion, document }: { robot: RobotData; motion: Record<string, ViewerJointMotionStateValue>; document: RobotFile | null }) {
  const stored = useAssetsStore(s => s.allFileContents[ANIMATION_PATH]);
  const [animation, setAnimation] = useState(() => readAnimation(stored));
  const [open, setOpen] = useState(false), [playing, setPlaying] = useState(false), [loop, setLoop] = useState(true);
  const [time, setTime] = useState(0), [captureTime, setCaptureTime] = useState('0');
  const [message, setMessage] = useState('');
  const ownWrite = useRef(stored), timeRef = useRef(0), playingRef = useRef(false), previousMotion = useRef(motion);
  const framesRef = useRef(animation.frames); framesRef.current = animation.frames;
  const baseline = capturePose(robot, motion);
  const baselineRef = useRef(baseline); baselineRef.current = baseline;
  const loopRef = useRef(loop); loopRef.current = loop;
  const setPreview = useAnimationPreview(s => s.setPose);
  const stop = useCallback(() => { playingRef.current = false; setPlaying(false); setPreview(null); }, [setPreview]);
  useEffect(() => {
    if (stored === ownWrite.current) return;
    ownWrite.current = stored; setAnimation(readAnimation(stored)); stop(); timeRef.current = 0; setTime(0); setCaptureTime('0'); setMessage('');
  }, [stored, stop]);
  useEffect(() => { stop(); }, [document, stop]);
  // Moving a workspace joint exits preview so the sliders remain authoritative.
  useEffect(() => { if (previousMotion.current !== motion) { previousMotion.current = motion; if (useAnimationPreview.getState().pose) stop(); } }, [motion, stop]);
  useEffect(() => () => { playingRef.current = false; useAnimationPreview.getState().setPose(null); }, []);
  useEffect(() => {
    if (!playing) return;
    let frame = 0, previous: number | undefined;
    const tick = (now: number) => {
      if (!playingRef.current) return;
      const frames = framesRef.current, end = frames.at(-1)?.time ?? 0;
      if (!end || frames.length < 2) { stop(); return; }
      let next = timeRef.current + (previous === undefined ? 0 : Math.min((now - previous) / 1000, 0.1)); previous = now;
      if (next >= end) { if (loopRef.current) next %= end; else { next = end; playingRef.current = false; setPlaying(false); } }
      timeRef.current = next; setTime(next); setPreview(interpolate(frames, next, baselineRef.current));
      if (playingRef.current) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [playing, setPreview, stop]);
  const save = (frames: Frame[]) => {
    const next: Animation = { version: 1, frames }; const text = JSON.stringify(next);
    ownWrite.current = text; useAssetsStore.getState().addFileContent(ANIMATION_PATH, text); setAnimation(next);
  };
  const capture = () => {
    const t = Number(captureTime), pose = capturePose(robot, motion);
    if (!Number.isFinite(t) || t < 0 || t > 3600 || !captureTime.trim()) { setMessage('Enter a time from 0 to 3600 seconds.'); return; }
    if (!Object.keys(pose).length) { setMessage('This model has no supported single-axis joints.'); return; }
    const frames = [...animation.frames.filter(f => f.time !== t), { time: t, pose }].sort((a,b) => a.time - b.time);
    if (frames.length > 100) { setMessage('Maximum 100 keyframes.'); return; }
    stop(); save(frames); setMessage(`Captured pose at ${t.toFixed(2)} s.`);
  };
  const demo = () => {
    const start = capturePose(robot, motion), ids = Object.keys(start);
    if (!ids.length) { setMessage('This model has no supported single-axis joints.'); return; }
    if (animation.frames.length && !window.confirm('Replace the current animation with a simple example?')) return;
    const id = ids.find(k => robot.joints[k]?.name === 'left_elbow_joint') ?? ids[0];
    const joint = robot.joints[id]; const lower = joint.limit?.lower ?? -Math.PI, upper = joint.limit?.upper ?? Math.PI;
    const end = { ...start, [id]: Math.max(lower, Math.min(upper, start[id] + 0.5 <= upper ? start[id] + 0.5 : start[id] - 0.5)) };
    stop(); save([{time:0,pose:start},{time:1,pose:end},{time:2,pose:start}]); timeRef.current = 0; setTime(0); setMessage(`Example moves ${joint.name || id}.`);
  };
  const seek = (next: number) => { timeRef.current = next; setTime(next); setPreview(interpolate(animation.frames, next, baselineRef.current)); };
  const end = animation.frames.at(-1)?.time ?? 0;
  return <div className="origin-animation-container">
    <button className="origin-animation-launch" type="button" onClick={() => { if (open) stop(); setOpen(!open); }} aria-expanded={open}>ANIMATION</button>
    {open && <section className="origin-animation-panel" aria-label="Animation editor">
      <header><strong>Animation</strong><button type="button" aria-label="Close animation" onClick={() => { stop(); setOpen(false); }}>×</button></header>
      <p>Pose joints with the sliders, then capture keyframes. Playback is a visual preview, not physics or robot control.</p>
      <div className="origin-animation-row"><button type="button" onClick={demo}>Create example</button><label>Time (s) <input aria-label="Keyframe time" type="number" min="0" max="3600" step="0.1" value={captureTime} onChange={e => setCaptureTime(e.target.value)} /></label><button type="button" onClick={capture}>Capture pose</button></div>
      <div className="origin-animation-row"><button type="button" disabled={animation.frames.length < 2 || end <= 0} onClick={() => { if (playing) { stop(); } else { if (timeRef.current >= end) { timeRef.current = 0; setTime(0); } playingRef.current = true; setPlaying(true); } }}>{playing ? 'Stop' : 'Play'}</button><button type="button" onClick={() => { stop(); timeRef.current = 0; setTime(0); }}>Reset preview</button><label><input type="checkbox" checked={loop} onChange={e => setLoop(e.target.checked)} /> Loop</label><span>{time.toFixed(2)} / {end.toFixed(2)} s</span></div>
      <input aria-label="Animation timeline" type="range" min="0" max={end || 1} step="0.01" disabled={!animation.frames.length} value={Math.min(time,end || 1)} onChange={e => { if (playing) stop(); seek(Number(e.target.value)); }} />
      <div className="origin-animation-frames">{animation.frames.map(frame => <span key={frame.time}><button type="button" onClick={() => { stop(); seek(frame.time); setCaptureTime(String(frame.time)); }}>{frame.time.toFixed(2)}s</button><button type="button" aria-label={`Delete keyframe ${frame.time} seconds`} onClick={() => { stop(); save(animation.frames.filter(f => f.time !== frame.time)); }}>×</button></span>)}</div>
      <p role="status">{message || 'Save the project to keep your keyframes.'}</p>
    </section>}
  </div>;
}
