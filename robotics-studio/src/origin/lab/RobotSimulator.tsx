// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: virtual 3D articulated robot simulator interface
// @purpose: visualize and control supported model joints without hardware access
// @timestamp: 2026-12-06
import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GeometryType, type RobotData } from '@/types';
import { createRapierSimulationWithAssets, robotsTouching, type RapierSimulation } from './rapierPhysics';
import { useAssetsStore } from '@/store/assetsStore';
import { ANIMATION_PATH, readAnimation, type Animation } from '../animation/animation';
import { driveAnimationMotors } from './animationMotors';
import MujocoSimulator from './mujoco/MujocoSimulator';

function SimulationView({ simulation, robot, animation, followMotion, running, onStats, onError }: { simulation: RapierSimulation; robot: RobotData; animation: Animation; followMotion: boolean; running: boolean; onStats: (text: string) => void; onError: (text: string) => void }) {
  const motionRef = useRef({ robot, animation, followMotion }); motionRef.current = { robot, animation, followMotion };
  const host = useRef<HTMLDivElement>(null);
  const runningRef = useRef(running); runningRef.current = running;
  const statsRef = useRef(onStats); statsRef.current = onStats;
  const errorRef = useRef(onError); errorRef.current = onError;
  useEffect(() => {
    if (!host.current) return;
    const container = host.current;
    let renderer: THREE.WebGLRenderer;
    try { renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false }); }
    catch { errorRef.current('3D preview could not start. WebGL is unavailable on this device.'); return; }
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.5));
    renderer.setClearColor('#dce7f4');
    container.appendChild(renderer.domElement);
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(45, 1, 0.01, 100); camera.up.set(0, 0, 1); camera.position.set(3, -4, 2.6);
    const controls = new OrbitControls(camera, renderer.domElement); controls.target.set(0, 0, 0.8); controls.update();
    scene.add(new THREE.HemisphereLight(0xffffff, 0x53657e, 2));
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(20, 20), new THREE.MeshStandardMaterial({ color: '#b8c8d8', side: THREE.DoubleSide })); scene.add(floor);
    const grid = new THREE.GridHelper(20, 20, '#8b9eb4', '#9aaec0'); grid.rotation.x = Math.PI / 2; grid.position.z = 0.001; scene.add(grid);
    const groups = new Map<number, THREE.Group>();
    for (const item of simulation.shapes) {
      let group = groups.get(item.body.handle);
      if (!group) { group = new THREE.Group(); groups.set(item.body.handle, group); scene.add(group); }
      const d = item.shape.dimensions;
      const geometry = item.meshHull ? new THREE.BufferGeometry() : item.shape.type === GeometryType.BOX ? new THREE.BoxGeometry(d.x, d.y, d.z) : item.shape.type === GeometryType.SPHERE ? new THREE.SphereGeometry(d.x, 20, 12) : new THREE.CylinderGeometry(d.x, d.x, d.y, 16);
      if (item.meshHull) { geometry.setAttribute('position', new THREE.Float32BufferAttribute(item.meshHull.vertices, 3)); geometry.setIndex(item.meshHull.indices); geometry.computeVertexNormals(); }
      const mesh = new THREE.Mesh(geometry, new THREE.MeshStandardMaterial({ color: item.side === 'opponent' ? '#da756a' : '#6b86bb', roughness: 0.55 }));
      mesh.position.set(item.offset.x, item.offset.y, item.offset.z); mesh.quaternion.set(item.rotation.x, item.rotation.y, item.rotation.z, item.rotation.w); group.add(mesh);
    }
    const draw = () => {
      for (const body of [...simulation.bodies.values(), ...(simulation.opponent?.bodies.values() ?? [])]) {
        const group = groups.get(body.handle); if (!group) continue;
        const position = body.translation(), rotation = body.rotation();
        group.position.set(position.x, position.y, position.z); group.quaternion.set(rotation.x, rotation.y, rotation.z, rotation.w);
      }
      renderer.render(scene, camera);
    };
    const resize = () => { const width = Math.max(1, container.clientWidth), height = Math.max(1, container.clientHeight); renderer.setSize(width, height, false); camera.aspect = width / height; camera.updateProjectionMatrix(); draw(); };
    const observer = new ResizeObserver(resize); observer.observe(container);
    controls.addEventListener('change', draw); resize();
    let frame = 0, previous: number | undefined, accumulator = 0, lastStats = 0;
    const tick = (now: number) => {
      if (runningRef.current) {
        if (previous !== undefined) {
          accumulator += Math.min((now - previous) / 1000, 0.05);
          let steps = 0;
          while (accumulator >= 1 / 120 && steps < 6) { if (motionRef.current.followMotion) { driveAnimationMotors(simulation, motionRef.current.robot, motionRef.current.animation, simulation.time); if (simulation.opponent) driveAnimationMotors(simulation.opponent, motionRef.current.robot, motionRef.current.animation, simulation.time); } simulation.world.step(); simulation.time += 1 / 120; accumulator -= 1 / 120; steps++; }
          if (steps) draw();
          if (now - lastStats > 250) { statsRef.current(`Time ${simulation.time.toFixed(2)} s${simulation.opponent ? (robotsTouching(simulation) ? ' · contact' : ' · no contact') : ''}`); lastStats = now; }
        }
        previous = now;
      } else { previous = undefined; accumulator = 0; }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(frame); observer.disconnect(); controls.removeEventListener('change', draw); controls.dispose();
      scene.traverse((object) => { if (object instanceof THREE.Mesh) { object.geometry.dispose(); const materials = Array.isArray(object.material) ? object.material : [object.material]; materials.forEach((m) => m.dispose()); } });
      renderer.dispose(); renderer.domElement.remove();
    };
  }, [simulation]);
  return <div className="origin-robot-sim-view" ref={host} aria-label="3D virtual robot collision preview" />;
}

function RapierSimulator({ robot }: { robot: RobotData }) {
  const [simulation, setSimulation] = useState<RapierSimulation | null>(null);
  const [simulationRobot, setSimulationRobot] = useState<RobotData | null>(null);
  const [running, setRunning] = useState(false), [motorEnabled, setMotorEnabled] = useState(false), [loading, setLoading] = useState(false);
  const [followMotion, setFollowMotion] = useState(false), [sampling, setSampling] = useState(false), [controllerStatus, setControllerStatus] = useState(''), [surface, setSurface] = useState<'ground' | 'slippery' | 'combat'>('ground');
  const [samplingKind, setSamplingKind] = useState<'basic' | 'dial'>('basic');
  const animationText = useAssetsStore(s => s.allFileContents[ANIMATION_PATH]);
  const animation = readAnimation(animationText);
  const generation = useRef(0);
  useEffect(() => () => { generation.current++; }, []);
  const [joint, setJoint] = useState(''), [speed, setSpeed] = useState(0), [error, setError] = useState(''), [stats, setStats] = useState('');
  const prepare = async (start = false) => {
    const request = ++generation.current;
    setRunning(false); setMotorEnabled(false); setError(''); setStats(''); setLoading(true);
    try {
      const { assets, selectedFile } = useAssetsStore.getState();
      const snapshot = structuredClone(robot);
      const sim = await createRapierSimulationWithAssets(snapshot, assets, selectedFile?.name ?? null, surface === 'combat');
      if (request !== generation.current) { sim.world.free(); return; }
      sim.floor.setFriction(surface === 'slippery' ? 0.03 : 0.5);
      setSimulationRobot(snapshot); setSimulation(sim); setJoint(sim.joints.keys().next().value ?? ''); setRunning(start);
    } catch (reason) {
      if (request !== generation.current) return;
      setSimulation(null); setSimulationRobot(null); setError(reason instanceof Error ? reason.message : 'Cannot prepare model.');
    } finally { if (request === generation.current) setLoading(false); }
  };
  useEffect(() => () => { simulation?.world.free(); }, [simulation]);
  useEffect(() => {
    if (!simulation) return;
    for (const [id, constraint] of simulation.joints) {
      if (!followMotion && !sampling) constraint.configureMotorVelocity(motorEnabled && id === joint ? speed : 0, motorEnabled && id === joint ? 1 : 0);
      constraint.body1().wakeUp(); constraint.body2().wakeUp();
    }
  }, [simulation, motorEnabled, joint, speed, followMotion, sampling]);
  useEffect(() => { if (simulation) simulation.floor.setFriction(surface === 'slippery' ? 0.03 : 0.5); }, [simulation, surface]);
  useEffect(() => {
    if (!simulation || !simulationRobot || !sampling || !running) return;
    const root = simulation.bodies.get(simulationRobot.rootLinkId);
    const entries = [...simulation.joints.entries()].filter(([, constraint]) => !constraint.limitsEnabled() || constraint.limitsMax() > constraint.limitsMin()).slice(0, 12);
    const joints = entries.map(([, constraint]) => constraint);
    const bounds = entries.map(([id, constraint]) => {
      const lower = constraint.limitsEnabled() ? constraint.limitsMin() : -1;
      const upper = constraint.limitsEnabled() ? constraint.limitsMax() : 1;
      const neutral = simulationRobot.joints[id]?.type === 'prismatic' ? simulationRobot.joints[id].angle ?? 0 : 0;
      return {handle:constraint.handle,lower,upper,neutral:Math.max(lower,Math.min(upper,neutral))};
    });
    if (!root || !joints.length) { setControllerStatus('No supported joints.'); setSampling(false); return; }
    let active = true, pending = false, seed = 1;
    let worker: Worker;
    try { worker = samplingKind === 'dial'
      ? new Worker(new URL('./controllers/dial/dial.worker.ts', import.meta.url), { type: 'module' })
      : new Worker(new URL('./controllers/sampling.worker.ts', import.meta.url), { type: 'module' }); }
    catch { setControllerStatus('Controller worker unavailable.'); setSampling(false); return; }
    joints.forEach(constraint => constraint.configureMotorVelocity(0,0));
    setControllerStatus('Starting controller…');
    worker.onmessage = event => {
      if (!active) return;
      pending = false;
      if (event.data.error) { setControllerStatus(event.data.error); setSampling(false); return; }
      const result = event.data.result as { velocities?: number[]; positions?: number[]; cost: number };
      const commands = samplingKind === 'dial' ? result?.positions : result?.velocities;
      if (!commands || commands.length !== joints.length || !commands.every(Number.isFinite) || !Number.isFinite(result.cost)) { setControllerStatus('Invalid controller result.'); setSampling(false); return; }
      joints.forEach((constraint, index) => { if (samplingKind === 'dial') constraint.configureMotorPosition(commands[index], 8, 2); else constraint.configureMotorVelocity(commands[index], 1); constraint.body1().wakeUp(); constraint.body2().wakeUp(); });
      setControllerStatus(`Rollout cost ${result.cost.toFixed(2)} · ${joints.length} joints`);
    };
    worker.onerror = () => { if (active) { setControllerStatus('Controller worker failed.'); setSampling(false); } };
    const tick = () => {
      if (pending) return;
      pending = true;
      try { worker.postMessage({ snapshot: simulation.world.takeSnapshot(), rootHandle: root.handle, jointHandles: joints.map(joint => joint.handle), joints: bounds, targetSpeed: 0.2, seed: seed++ }); }
      catch { pending = false; setControllerStatus('Could not snapshot simulation.'); setSampling(false); }
    };
    tick(); const timer = window.setInterval(tick, 700);
    return () => { active = false; window.clearInterval(timer); worker.terminate(); };
  }, [simulation, simulationRobot, sampling, running, samplingKind]);

  return <>
    <div className="origin-sim-toolbar"><h3>Simulation</h3><span>Experimental · virtual only</span></div>
    <div className="origin-sim-controls"><label>Scenario <select aria-label="Simulation scenario" value={surface} disabled={loading} onChange={e => { setRunning(false); setSimulation(null); setSimulationRobot(null); setError(''); setStats(''); setSurface(e.target.value as 'ground' | 'slippery' | 'combat'); }}><option value="ground">Ground</option><option value="slippery">Low friction</option><option value="combat">Combat · mirror robot</option></select></label>
      {!simulation ? <button type="button" disabled={loading} onClick={() => void prepare(true)}>{loading ? 'Preparing…' : 'Start simulation'}</button> : <><button type="button" onClick={() => setRunning(!running)}>{running ? 'Pause' : 'Run simulation'}</button><button type="button" disabled={loading} onClick={() => void prepare(false)}>Reset</button></>}
      <label><input type="checkbox" disabled={animation.frames.length < 2} checked={followMotion} onChange={e => { setFollowMotion(e.target.checked); if (e.target.checked) { setMotorEnabled(false); setSampling(false); } }} /> Follow animation</label>
      <label><input type="checkbox" disabled={!simulation || !simulation.joints.size} checked={sampling} onChange={e => { setSampling(e.target.checked); if (e.target.checked) { setFollowMotion(false); setMotorEnabled(false); } else setControllerStatus(''); }} /> Sampling controller</label>
      <label>Method <select aria-label="Controller method" value={samplingKind} onChange={e => setSamplingKind(e.target.value as 'basic' | 'dial')}><option value="basic">Basic rollout</option><option value="dial">DIAL reverse · experimental</option></select></label></div>
    {(sampling || controllerStatus) && <small className="origin-controller-status" aria-live="polite">{controllerStatus || 'Paused'}</small>}
    {surface === 'combat' && <p className="origin-combat-hint">Blue: your robot · Red: mirrored opponent. Drive a joint or enable animation for both; contact is shown below.</p>}
    <details className="origin-runtime-details"><summary>Physics limits</summary><p>Approximate collisions and inertia. Authored inertia, joint damping and motor effort limits are not simulated. DIAL reverse uses reduced Rapier position-motor rollouts rather than the upstream Brax torque model. Whole-body control is not implemented. Not a safety check.</p></details>
    {error && <p role="alert">{error}</p>}
    {simulation && <>
      <SimulationView simulation={simulation} robot={simulationRobot ?? robot} animation={animation} followMotion={followMotion} running={running} onStats={setStats} onError={setError} />
      <p aria-live="off">{stats || 'Paused · drag the view to orbit.'}</p>
      <details className="origin-runtime-details"><summary>Model approximations · {simulation.warnings.length}</summary><ul>{simulation.warnings.map((warning, index) => <li key={index}>{warning}</li>)}</ul></details>
      {simulation.joints.size > 0 && !followMotion && !sampling && <><label>Virtual joint <select value={joint} onChange={e => setJoint(e.target.value)}>{[...simulation.joints.keys()].map((id) => <option key={id} value={id}>{robot.joints[id]?.name || id}</option>)}</select></label>
        <label>Virtual motor velocity: {speed.toFixed(2)} {robot.joints[joint]?.type === 'prismatic' ? 'm/s' : 'rad/s'}<input type="range" min="-0.5" max="0.5" step="0.05" value={speed} onChange={e => setSpeed(Number(e.target.value))} /></label>
        <label><input type="checkbox" checked={motorEnabled} onChange={e => setMotorEnabled(e.target.checked)} /> Enable virtual motor (no force model)</label></>}
    </>}
  </>;
}

export default function RobotSimulator({robot}:{robot:RobotData}) {
  const [engine,setEngine]=useState<'rapier'|'mujoco'>('rapier');
  return <><label>Physics <select aria-label="Physics engine" value={engine} onChange={e=>setEngine(e.target.value as 'rapier'|'mujoco')}><option value="rapier">Rapier · experimental</option><option value="mujoco">MuJoCo · experimental</option></select></label>{engine==='mujoco'?<MujocoSimulator robot={robot}/>:<RapierSimulator robot={robot}/>}</>;
}
