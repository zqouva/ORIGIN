import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { RobotData, RobotFile } from '@/types';
import type { ViewerJointMotionStateValue } from '@/shared/components/3d/robot/types';
import { useAssetsStore } from '@/store/assetsStore';
import { ANIMATION_PATH, capturePose, interpolate, readAnimation, retimeFrame, setKeyValue, type Animation, type Frame } from './animation';
import { useAnimationPreview } from './animationPreview';
import './animation.css';
import type { Curve } from './blenderEasing';
import blenderLicense from '../../../third_party/blender-easing/LICENSE?raw';
import { useWorkbenchStore } from '../workbench/workbenchStore';
import { buildMotion, defaultProfile, ROLES, type MotionProfile, type Role } from './procedural';
import { analyzeTopology } from '../sutura/robotBoundary';

export function AnimationPanel({ robot, motion, document }: { robot: RobotData; motion: Record<string, ViewerJointMotionStateValue>; document: RobotFile | null }) {
  const boundary = useMemo(() => { try { return analyzeTopology(robot.links, robot.joints); } catch { return null; } }, [robot.links, robot.joints]);
  const stored = useAssetsStore(s => s.allFileContents[ANIMATION_PATH]);
  const [animation, setAnimation] = useState(() => readAnimation(stored));
  const open = useWorkbenchStore(s => s.tool === 'animation');
  const close = useWorkbenchStore(s => s.close);
  const [playing, setPlaying] = useState(false), [loop, setLoop] = useState(true);
  const [profile, setProfile] = useState<MotionProfile>(() => animation.profile ?? defaultProfile(robot));
  const [time, setTime] = useState(0), [captureTime, setCaptureTime] = useState('0');
  const [message, setMessage] = useState('');
  const [selected, setSelected] = useState<number | null>(null);
  const robotRef = useRef(robot); robotRef.current = robot;
  const storedRef = useRef(stored); storedRef.current = stored;
  const [selectedJoint, setSelectedJoint] = useState<string | null>(null);
  const [jointValue, setJointValue] = useState('');
  const ownWrite = useRef(stored), timeRef = useRef(0), playingRef = useRef(false), previousMotion = useRef(motion);
  const framesRef = useRef(animation.frames); framesRef.current = animation.frames;
  const baseline = capturePose(robot, motion);
  const baselineRef = useRef(baseline); baselineRef.current = baseline;
  const loopRef = useRef(loop); loopRef.current = loop;
  const setPreview = useAnimationPreview(s => s.setPose);
  const stop = useCallback(() => { playingRef.current = false; setPlaying(false); setPreview(null); }, [setPreview]);
  useEffect(() => {
    if (stored === ownWrite.current) return;
    ownWrite.current = stored; const incoming = readAnimation(stored); setAnimation(incoming); setProfile(incoming.profile ?? defaultProfile(robotRef.current)); stop(); timeRef.current = 0; setTime(0); setCaptureTime('0'); setSelected(null); setSelectedJoint(null); setMessage('');
  }, [stored, stop]);
  useEffect(() => { stop(); if (!storedRef.current) setProfile(defaultProfile(robotRef.current)); }, [document, stop]);
  useEffect(() => { if (!open) stop(); }, [open, stop]);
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
  const save = (frames: Frame[], nextProfile = profile) => {
    const next: Animation = { version: 1, frames, profile: nextProfile }; const text = JSON.stringify(next);
    ownWrite.current = text; useAssetsStore.getState().addFileContent(ANIMATION_PATH, text); setAnimation(next);
  };
  const capture = () => {
    const t = Number(captureTime), pose = capturePose(robot, motion);
    if (!Number.isFinite(t) || t < 0 || t > 3600 || !captureTime.trim()) { setMessage('Enter a time from 0 to 3600 seconds.'); return; }
    if (!Object.keys(pose).length) { setMessage('This model has no supported single-axis joints.'); return; }
    const previous = animation.frames.find(f => f.time === t);
    const frames = [...animation.frames.filter(f => f.time !== t), { time: t, pose, ...(previous?.interpolation ? { interpolation: previous.interpolation } : {}) }].sort((a,b) => a.time - b.time);
    if (frames.length > 100) { setMessage('Maximum 100 keyframes.'); return; }
    stop(); save(frames); setSelected(t); setSelectedJoint(null); timeRef.current = t; setTime(t); setMessage(`Captured pose at ${t.toFixed(2)} s.`);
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
  const moveKey = () => {
    try {
      if (selected === null || !captureTime.trim()) throw new Error('Select a keyframe and enter its new time.');
      const next = Number(captureTime);
      const frames = retimeFrame(animation.frames, selected, next);
      stop(); save(frames); setSelected(next); setSelectedJoint(null); timeRef.current = next; setTime(next);
      setPreview(interpolate(frames, next, baselineRef.current)); setMessage(`Keyframe moved to ${next.toFixed(2)} s.`);
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not move keyframe.'); }
  };
  const generate = () => {
    try {
      const frames = buildMotion(robot, capturePose(robot, motion), profile);
      if (animation.frames.length && !window.confirm('Replace the current keyframes with this pattern?')) return;
      stop(); save(frames); setSelected(null); setSelectedJoint(null); timeRef.current = 0; setTime(0); setMessage('Motion generated. Press Play.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not generate motion.'); }
  };
  const selectChannel = (frame: Frame, joint: string) => {
    stop(); seek(frame.time); setSelected(frame.time); setCaptureTime(String(frame.time));
    setSelectedJoint(joint); setJointValue(String(frame.pose[joint]));
  };
  const updateChannel = () => {
    try {
      if (selected === null || selectedJoint === null || !jointValue.trim()) throw new Error('Select a keyed joint and enter a value.');
      const frames = setKeyValue(animation.frames, selected, selectedJoint, Number(jointValue));
      stop(); save(frames); setPreview(interpolate(frames, selected, baselineRef.current));
      setMessage('Joint key updated. Save the project to keep it.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not update key.'); }
  };
  const seek = (next: number) => { timeRef.current = next; setTime(next); setPreview(interpolate(animation.frames, next, baselineRef.current)); };
  const end = animation.frames.at(-1)?.time ?? 0;
  const channels = [...new Set(animation.frames.flatMap(frame => Object.keys(frame.pose)))];
  const selectedFrame = animation.frames.find(frame => frame.time === selected);
  const hasSelectedChannel = !!(selectedFrame && selectedJoint && Object.hasOwn(selectedFrame.pose, selectedJoint));
  return <div className="origin-animation-container">
    {open && <section className="origin-animation-panel" aria-label="Animation editor">
      <header><strong>Animation</strong><button type="button" aria-label="Close animation" onClick={() => { stop(); close(); }}>×</button></header>
      <details className="origin-motion-rig"><summary>Motion generator</summary>
        <div className="origin-animation-row"><label>Pattern <select aria-label="Motion pattern" value={profile.pattern} onChange={e => setProfile({ ...profile, pattern: e.target.value as MotionProfile['pattern'] })}><option value="stride">Stride</option><option value="wave">Wave</option><option value="breathe">Idle</option></select></label><label>Intensity <input aria-label="Motion intensity" type="number" min="0" max="2" step="0.05" value={profile.amplitude} onChange={e => setProfile({...profile, amplitude: Number(e.target.value)})}/></label><label>Seconds <input aria-label="Motion duration" type="number" min="0.2" max="60" step="0.1" value={profile.duration} onChange={e => setProfile({...profile, duration: Number(e.target.value)})}/></label></div>
        <details><summary>Map motion channels</summary><div className="origin-motion-grid">{ROLES.map((role: Role) => <label key={role}>{({leftLeg:'Left leg',rightLeg:'Right leg',leftArm:'Left arm',rightArm:'Right arm'})[role]} <select aria-label={`Map ${role}`} value={profile.rig[role]} onChange={e => setProfile({...profile, rig:{...profile.rig,[role]:e.target.value}})}><option value="">None</option>{Object.keys(baseline).map(id => <option key={id} value={id}>{robot.joints[id]?.name || id}</option>)}</select><small>SUTURA class {boundary?.classByLink[robot.joints[profile.rig[role]]?.childLinkId] ?? '—'}</small></label>)}</div><button type="button" onClick={() => { save(animation.frames); setMessage('Motion rig saved.'); }}>Save rig</button></details>
        <button type="button" onClick={generate}>Generate motion</button> <small>Visual only · no balance or hardware control</small>
      </details>
      <div className="origin-animation-row origin-animation-key-controls"><button type="button" onClick={demo}>Example</button><label>Time (s) <input aria-label="Keyframe time" type="number" min="0" max="3600" step="0.1" value={captureTime} onChange={e => setCaptureTime(e.target.value)} /></label><button type="button" onClick={capture}>Capture pose</button><button type="button" disabled={selected === null} onClick={moveKey}>Move key</button></div>
      <div className="origin-animation-row"><button type="button" disabled={animation.frames.length < 2 || end <= 0} onClick={() => { if (playing) { stop(); } else { if (timeRef.current >= end) { timeRef.current = 0; setTime(0); } playingRef.current = true; setPlaying(true); } }}>{playing ? 'Stop' : 'Play'}</button><button type="button" onClick={() => { stop(); timeRef.current = 0; setTime(0); }}>Reset preview</button><label><input type="checkbox" checked={loop} onChange={e => setLoop(e.target.checked)} /> Loop</label><span>{time.toFixed(2)} / {end.toFixed(2)} s</span></div>
      <div className="origin-timeline" aria-label="Keyframe timeline">
        <div className="origin-timeline-ruler"><span>0s</span><span>{end.toFixed(2)}s</span></div>
        <input aria-label="Animation timeline" type="range" min="0" max={end || 1} step="0.01" disabled={!animation.frames.length} value={Math.min(time,end || 1)} onChange={e => { if (playing) stop(); seek(Number(e.target.value)); }} />
        <div className="origin-animation-frames">{animation.frames.map(frame => <span key={frame.time} style={{ left: `${end ? frame.time / end * 100 : 0}%` }}><button type="button" className={selected === frame.time ? 'selected' : ''} aria-label={`Select keyframe ${frame.time} seconds`} title={`${frame.time.toFixed(2)}s`} onClick={() => { stop(); seek(frame.time); setSelected(frame.time); setSelectedJoint(null); setCaptureTime(String(frame.time)); }}>{frame.time.toFixed(2)}s</button></span>)}</div>
      </div>
      <div className="origin-channel-tracks" aria-label="Joint keyframe tracks">
        <div className="origin-channel-heading">Joint tracks <small>Values in radians or meters</small></div>
        {!channels.length && <p>Capture a pose to create joint tracks.</p>}
        {channels.map(id => <div className="origin-channel-row" key={id}>
          <span title={robot.joints[id]?.name || id}>{robot.joints[id]?.name || id}</span>
          <div className="origin-channel-rail">{animation.frames.filter(frame => Object.hasOwn(frame.pose, id)).map(frame => <button type="button" key={frame.time} className={selected === frame.time && selectedJoint === id ? 'selected' : ''} style={{ left: `${end ? frame.time / end * 100 : 0}%` }} aria-label={`Select ${robot.joints[id]?.name || id} key at ${frame.time} seconds`} title={`${frame.time.toFixed(2)}s · ${frame.pose[id]}`} onClick={() => selectChannel(frame, id)}>◆</button>)}</div>
        </div>)}
      </div>
      {hasSelectedChannel && <div className="origin-animation-row origin-channel-editor"><label>Joint value <input aria-label="Joint key value" type="number" step="any" value={jointValue} onChange={e => setJointValue(e.target.value)} /></label><button type="button" onClick={updateChannel}>Update joint key</button><small>Updates this channel at the selected pose key.</small></div>}
      {selectedFrame && <div className="origin-animation-row"><label>Interpolation to next key <select aria-label="Keyframe interpolation" value={selectedFrame.interpolation ?? 'linear'} onChange={event => { const interpolation = event.target.value as Curve; stop(); save(animation.frames.map(frame => frame.time === selected ? {...frame, interpolation} : frame)); setMessage('Interpolation updated. Save the project to keep it.'); }}><option value="linear">Linear</option><option value="constant">Constant</option><option value="cubic-in">Cubic ease in</option><option value="cubic-out">Cubic ease out</option><option value="cubic-in-out">Cubic ease in/out</option><option value="bounce-in">Bounce ease in</option><option value="bounce-out">Bounce ease out</option><option value="bounce-in-out">Bounce ease in/out</option></select></label><small>Applies to all joints on this pose key.</small></div>}
      <div className="origin-animation-row origin-selected-key"><span>{selected === null ? 'Select a keyframe to edit' : `Keyframe ${selected.toFixed(2)}s`}</span><button type="button" disabled={selected === null} onClick={() => { stop(); save(animation.frames.filter(f => f.time !== selected)); setSelected(null); }}>Delete key</button></div>
      <p role="status">{message || 'Save the project to keep your keyframes.'}</p><details><summary>Blender easing license</summary><pre style={{whiteSpace:'pre-wrap'}}>{blenderLicense}</pre></details>
    </section>}
  </div>;
}
