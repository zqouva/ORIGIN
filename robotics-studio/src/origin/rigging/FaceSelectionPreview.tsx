import { useEffect, useRef } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { isolateRigidPart } from './meshParts';
import { facesInBrush } from './faceModeling';
import type { TextureBrushPoint } from './texturePaint';

type Preview = { mesh: THREE.Mesh; selection: THREE.Mesh; render: () => void };

/** Isolated preview never mutates the source geometry or its materials. */
export function FaceSelectionPreview({ scene, mesh, selected, radius, subtract, connected, textureBrush, onSelect, onStroke, onError }: {
  scene: THREE.Object3D; mesh: THREE.Mesh; selected: ReadonlySet<number>; radius: number; subtract: boolean; connected: boolean; textureBrush: boolean;
  onSelect: (faces: number[], subtract: boolean) => void; onStroke: (points: TextureBrushPoint[]) => void; onError: (message: string) => void;
}) {
  const container = useRef<HTMLDivElement>(null), preview = useRef<Preview | null>(null), orbit = useRef<OrbitControls | null>(null);
  const state = useRef({ radius, subtract, connected, textureBrush, onSelect, onStroke, onError });
  state.current = { radius, subtract, connected, textureBrush, onSelect, onStroke, onError };

  useEffect(() => { if (orbit.current) orbit.current.enabled = !textureBrush; }, [textureBrush]);

  useEffect(() => {
    const element = container.current;
    if (!element) return;
    let renderer: THREE.WebGLRenderer;
    try { renderer = new THREE.WebGLRenderer({ antialias: true }); }
    catch { state.current.onError('Could not create the modeling preview.'); return; }
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.25));
    renderer.setSize(element.clientWidth || 400, 280);
    renderer.setClearColor(0x161b24);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    element.appendChild(renderer.domElement);
    const world = new THREE.Scene();
    world.add(new THREE.HemisphereLight(0xffffff, 0x5b6372, 2));
    const light = new THREE.DirectionalLight(0xffffff, 2); light.position.set(3, 4, 5); world.add(light);
    const isolated = isolateRigidPart(scene, mesh); world.add(isolated);
    const previewMesh = isolated.children[0] as THREE.Mesh;
    const box = new THREE.Box3().setFromObject(previewMesh);
    const center = box.getCenter(new THREE.Vector3()), size = box.getSize(new THREE.Vector3());
    const extent = Math.max(size.x, size.y, size.z, 0.01);
    const camera = new THREE.PerspectiveCamera(40, (element.clientWidth || 400) / 280, extent / 10000, extent * 100);
    camera.position.copy(center).add(new THREE.Vector3(extent * 1.35, extent * 0.95, extent * 1.7));
    const controls = new OrbitControls(camera, renderer.domElement); controls.target.copy(center); controls.enabled = !state.current.textureBrush; orbit.current = controls; controls.update();
    const overlayMaterial = new THREE.MeshBasicMaterial({ color: 0xffbf23, transparent: true, opacity: 0.6, side: THREE.DoubleSide, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -1 });
    const overlay = new THREE.Mesh(new THREE.BufferGeometry(), overlayMaterial); overlay.renderOrder = 10; previewMesh.add(overlay);
    const render = () => renderer.render(world, camera);
    preview.current = { mesh: previewMesh, selection: overlay, render };
    controls.addEventListener('change', render);
    const pointer = new THREE.Vector2(), raycaster = new THREE.Raycaster();
    let start: { x: number; y: number } | null = null, stroke: TextureBrushPoint[] | null = null, lastSample = 0, strokeGap = false;
    const hitAt = (event: PointerEvent) => {
      const rect = renderer.domElement.getBoundingClientRect();
      pointer.set(((event.clientX - rect.left) / rect.width) * 2 - 1, -((event.clientY - rect.top) / rect.height) * 2 + 1);
      raycaster.setFromCamera(pointer, camera); return raycaster.intersectObject(previewMesh, false)[0];
    };
    const sample = (event: PointerEvent) => {
      if (!stroke || stroke.length >= 512) return;
      const hit = hitAt(event);
      if (hit?.uv) { stroke.push({u: hit.uv.x, v: hit.uv.y, breakBefore: strokeGap}); strokeGap = false; }
      else strokeGap = true;
      lastSample = performance.now();
    };
    const down = (event: PointerEvent) => {
      if (event.button !== 0) return;
      if (state.current.textureBrush) {
        event.preventDefault(); stroke = []; lastSample = 0; strokeGap = false;
        renderer.domElement.setPointerCapture(event.pointerId); sample(event);
      } else start = { x: event.clientX, y: event.clientY };
    };
    const move = (event: PointerEvent) => { if (stroke && performance.now() - lastSample >= 40) sample(event); };
    const cancel = () => { stroke = null; start = null; };
    const up = (event: PointerEvent) => {
      if (stroke) {
        sample(event); const completed = stroke; stroke = null;
        if (completed.length) state.current.onStroke(completed); else state.current.onError('Brush did not hit a surface with UVs.');
        return;
      }
      if (!start || event.button !== 0) return;
      const distance = Math.hypot(start.x - event.clientX, start.y - event.clientY); start = null;
      if (distance > 4) return;
      const hit = hitAt(event);
      if (!hit || hit.faceIndex == null) return;
      try { state.current.onSelect(facesInBrush(previewMesh, hit.point, state.current.radius, hit.faceIndex, state.current.connected), state.current.subtract || event.shiftKey); }
      catch (error) { state.current.onError(error instanceof Error ? error.message : 'Could not select faces.'); }
    };
    renderer.domElement.addEventListener('pointerdown', down); renderer.domElement.addEventListener('pointermove', move); renderer.domElement.addEventListener('pointerup', up); renderer.domElement.addEventListener('pointercancel', cancel);
    const resize = new ResizeObserver(() => { const width = element.clientWidth || 400; camera.aspect = width / 280; camera.updateProjectionMatrix(); renderer.setSize(width, 280); render(); });
    resize.observe(element); render();
    return () => {
      resize.disconnect(); renderer.domElement.removeEventListener('pointerdown', down); renderer.domElement.removeEventListener('pointermove', move); renderer.domElement.removeEventListener('pointerup', up); renderer.domElement.removeEventListener('pointercancel', cancel);
      orbit.current = null;
      controls.dispose(); overlay.geometry.dispose(); overlayMaterial.dispose(); renderer.dispose(); renderer.forceContextLoss(); renderer.domElement.remove(); preview.current = null;
    };
  }, [scene, mesh]);

  useEffect(() => {
    const current = preview.current;
    if (!current) return;
    const source = current.mesh.geometry, positions = source.getAttribute('position'), index = source.index;
    const values = new Float32Array(selected.size * 9);
    let offset = 0;
    const faceCount = (index?.count ?? positions.count) / 3;
    for (const face of selected) {
      if (face < 0 || face >= faceCount) continue;
      for (let corner = 0; corner < 3; corner++) {
        const vertex = index ? index.getX(face * 3 + corner) : face * 3 + corner;
        values[offset++] = positions.getX(vertex); values[offset++] = positions.getY(vertex); values[offset++] = positions.getZ(vertex);
      }
    }
    const next = new THREE.BufferGeometry(); next.setAttribute('position', new THREE.BufferAttribute(values, 3)); next.setDrawRange(0, offset / 3);
    current.selection.geometry.dispose(); current.selection.geometry = next; current.render();
  }, [mesh, selected]);
  return <div className="origin-face-preview" ref={container} aria-label="Mesh editing preview" />;
}
