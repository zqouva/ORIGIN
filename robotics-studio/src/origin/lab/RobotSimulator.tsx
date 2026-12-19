// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: virtual 3D articulated robot simulator interface
// @purpose: visualize and control supported model joints without hardware access
// @timestamp: 2026-12-06
import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GeometryType, type RobotData } from '@/types';
import { createRapierSimulationWithAssets, type RapierSimulation } from './rapierPhysics';
import { useAssetsStore } from '@/store/assetsStore';

function SimulationView({ simulation, running, onStats, onError }: { simulation: RapierSimulation; running: boolean; onStats: (text: string) => void; onError: (text: string) => void }) {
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
      const mesh = new THREE.Mesh(geometry, new THREE.MeshStandardMaterial({ color: '#6b86bb', roughness: 0.55 }));
      mesh.position.set(item.offset.x, item.offset.y, item.offset.z); mesh.quaternion.set(item.rotation.x, item.rotation.y, item.rotation.z, item.rotation.w); group.add(mesh);
    }
    const draw = () => {
      for (const body of simulation.bodies.values()) {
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
          while (accumulator >= 1 / 120 && steps < 6) { simulation.world.step(); simulation.time += 1 / 120; accumulator -= 1 / 120; steps++; }
          if (steps) draw();
          if (now - lastStats > 250) { statsRef.current(`Time ${simulation.time.toFixed(2)} s`); lastStats = now; }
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

export default function RobotSimulator({ robot }: { robot: RobotData }) {
  const [simulation, setSimulation] = useState<RapierSimulation | null>(null);
  const [running, setRunning] = useState(false), [motorEnabled, setMotorEnabled] = useState(false), [loading, setLoading] = useState(false);
  const generation = useRef(0);
  useEffect(() => () => { generation.current++; }, []);
  const [joint, setJoint] = useState(''), [speed, setSpeed] = useState(0), [error, setError] = useState(''), [stats, setStats] = useState('');
  const prepare = async () => {
    const request = ++generation.current;
    setRunning(false); setMotorEnabled(false); setError(''); setStats(''); setLoading(true);
    try {
      const { assets, selectedFile } = useAssetsStore.getState();
      const sim = await createRapierSimulationWithAssets(robot, assets, selectedFile?.name ?? null);
      if (request !== generation.current) { sim.world.free(); return; }
      setSimulation(sim); setJoint(sim.joints.keys().next().value ?? '');
    } catch (reason) {
      if (request !== generation.current) return;
      setSimulation(null); setError(reason instanceof Error ? reason.message : 'Cannot prepare model.');
    } finally { if (request === generation.current) setLoading(false); }
  };
  useEffect(() => () => { simulation?.world.free(); }, [simulation]);
  useEffect(() => {
    if (!simulation) return;
    for (const [id, constraint] of simulation.joints) {
      constraint.configureMotorVelocity(motorEnabled && id === joint ? speed : 0, motorEnabled && id === joint ? 1 : 0);
      constraint.body1().wakeUp(); constraint.body2().wakeUp();
    }
  }, [simulation, motorEnabled, joint, speed]);
  return <>
    <h3>3D robot contact simulator</h3>
    <p className="origin-lab-lede">Test the current model in a virtual 3D environment.</p>
    <p className="origin-code-notice"><b>Experimental.</b> Not a safety check or a real-world simulation. No hardware control.</p>
    <details className="origin-runtime-details"><summary>Simulation limits</summary>
      <p>Uses a snapshot of the model, starting 1 m above the floor. Rebuild after edits. Supports box, sphere, cylinder and approximate convex mesh collisions, with fixed, revolute, continuous, prismatic or ball joints. Ball-joint position limits, USD-specific joint frames, other joint types and closed loops are rejected.</p>
      <p>Inertia and mesh hulls are approximated. Authored inertia, damping, joint friction, effort and velocity limits are not modeled; numerical limits and virtual motors are not safety guarantees.</p>
    </details>
    <div className="origin-lab-actions"><button type="button" disabled={loading} onClick={() => void prepare()}>{loading ? 'Preparing…' : simulation ? 'Rebuild / reset model' : 'Prepare current robot'}</button>{simulation && <button type="button" onClick={() => setRunning(!running)}>{running ? 'Pause' : 'Run simulation'}</button>}</div>
    {error && <p role="alert">{error}</p>}
    {simulation && <>
      <SimulationView simulation={simulation} running={running} onStats={setStats} onError={setError} />
      <p aria-live="off">{stats || 'Paused · drag the view to orbit.'}</p>
      {simulation.joints.size > 0 && <><label>Virtual joint <select value={joint} onChange={e => setJoint(e.target.value)}>{[...simulation.joints.keys()].map((id) => <option key={id} value={id}>{robot.joints[id]?.name || id}</option>)}</select></label>
        <label>Virtual motor velocity: {speed.toFixed(2)} {robot.joints[joint]?.type === 'prismatic' ? 'm/s' : 'rad/s'}<input type="range" min="-0.5" max="0.5" step="0.05" value={speed} onChange={e => setSpeed(Number(e.target.value))} /></label>
        <label><input type="checkbox" checked={motorEnabled} onChange={e => setMotorEnabled(e.target.checked)} /> Enable virtual motor (no force model)</label></>}
    </>}
  </>;
}
