import {useEffect, useMemo, useRef, useState} from 'react';
import * as THREE from 'three';
import {computeLinkWorldMatrices} from '@/core/robot';
import {GeometryType, type UrdfVisual} from '@/types';
import {useAssetsStore} from '@/store/assetsStore';
import {useWorkspaceStore} from '@/store/workspaceStore';
import {disposeObject3D} from '@/shared/utils/three/dispose';
import {useWorkbenchStore} from '../workbench/workbenchStore';
import {findRigidMeshParts, isolateRigidPart, type RigidMeshPart} from './meshParts';
import {splitMeshByPlane} from './splitMesh';
import './rigging.css';

type Loaded = {scene: THREE.Object3D; parts: RigidMeshPart[]; animationCount: number};
const MAX_GLB_SIZE = 100_000_000;

export function RiggingPanel() {
  const open = useWorkbenchStore(s => s.tool === 'rigging');
  const close = useWorkbenchStore(s => s.close);
  const assets = useAssetsStore(s => s.assets);
  const activeId = useWorkspaceStore(s => s.activeComponentId);
  const component = useWorkspaceStore(s => s.workspace.components[s.activeComponentId]);
  const paths = useMemo(() => Object.keys(assets).filter(k => /\.glb$/i.test(k)).sort(), [assets]);
  const [path,setPath] = useState(''), [loaded,setLoaded] = useState<Loaded|null>(null), [part,setPart] = useState(''), [link,setLink] = useState('');
  const [upAxis,setUpAxis] = useState<'y'|'z'>('y');
  const [cutAxis,setCutAxis] = useState<'x'|'y'|'z'>('x');
  const [cutOffset,setCutOffset] = useState('0');
  const [busy,setBusy] = useState(false), [message,setMessage] = useState('');
  const generation = useRef(0);
  const bounds = useMemo(() => {
    const mesh=loaded?.parts.find(p=>p.id===part)?.mesh;
    if (!loaded || !mesh) return null;
    loaded.scene.updateWorldMatrix(true,true);
    if (Math.abs(loaded.scene.matrixWorld.determinant())<1e-12) return null;
    if (!mesh.geometry.boundingBox) mesh.geometry.computeBoundingBox();
    const matrix=new THREE.Matrix4().copy(loaded.scene.matrixWorld).invert().multiply(mesh.matrixWorld);
    return mesh.geometry.boundingBox?.clone().applyMatrix4(matrix) ?? null;
  },[loaded,part]);
  useEffect(() => () => { generation.current++; }, []);
  useEffect(() => () => { if (loaded) disposeObject3D(loaded.scene, true); }, [loaded?.scene]);
  useEffect(() => { if (link && !component?.robot.links[link]) setLink(''); }, [component,link]);

  const inspect = async () => {
    const url = assets[path];
    if (!url || (!url.startsWith('blob:') && !url.startsWith('data:'))) { setMessage('Choose a local GLB from the asset library.'); return; }
    const id = ++generation.current; setBusy(true); setMessage('Reading GLB…'); setPart(''); setLoaded(null);
    try {
      const response = await fetch(url);
      if (!response.ok) throw new Error('Could not read the local GLB.');
      const blob = await response.blob();
      if (blob.size > MAX_GLB_SIZE) throw new Error('GLB exceeds the 100 MB inspection limit.');
      const bytes = await blob.arrayBuffer();
      const {GLTFLoader} = await import('three/examples/jsm/loaders/GLTFLoader.js');
      const manager = new THREE.LoadingManager();
      manager.setURLModifier(value => {
        if (value.startsWith('blob:') || value.startsWith('data:')) return value;
        throw new Error('External files and URLs are not supported. Use a self-contained GLB.');
      });
      const result = await new GLTFLoader(manager).parseAsync(bytes, '');
      if (id !== generation.current) { disposeObject3D(result.scene, true); return; }
      let parts: RigidMeshPart[];
      try { parts = findRigidMeshParts(result.scene); }
      catch (error) { disposeObject3D(result.scene, true); throw error; }
      setLoaded({scene: result.scene, parts, animationCount: result.animations.length}); setPart(parts[0].id);
      setMessage(`Found ${parts.length} rigid mesh ${parts.length === 1 ? 'part' : 'parts'}.`);
    } catch (error) { if (id === generation.current) setMessage(error instanceof Error ? error.message : 'Could not inspect GLB.'); }
    finally { if (id === generation.current) setBusy(false); }
  };
  const split = () => {
    const selected = loaded?.parts.find(p => p.id === part);
    if (!loaded || !selected || !selected.mesh.parent) return;
    try {
      const pieces = splitMeshByPlane(loaded.scene, selected.mesh, cutAxis, Number(cutOffset));
      const parent = selected.mesh.parent;
      parent.remove(selected.mesh); pieces.forEach(piece=>parent.add(piece));
      selected.mesh.geometry.dispose();
      const parts=findRigidMeshParts(loaded.scene);
      setLoaded({...loaded,parts}); setPart(pieces[0].uuid);
      setMessage('Split into two uncapped surfaces. Choose either piece to split again or attach to a link.');
    } catch(error) { setMessage(error instanceof Error ? error.message : 'Could not split mesh.'); }
  };
  const pair = async () => {
    const selected = loaded?.parts.find(p => p.id === part);
    const target = component?.robot.links[link];
    if (!loaded || !selected || !component || !target || component.id !== activeId) { setMessage('Choose an inspected part and a link.'); return; }
    const componentId = component.id, linkId = link, revision = useWorkspaceStore.getState().revision;
    setBusy(true);
    try {
      const linkMatrix = computeLinkWorldMatrices(component.robot)[linkId];
      if (!linkMatrix || !linkMatrix.elements.every(Number.isFinite) || !Number.isFinite(linkMatrix.determinant()) || Math.abs(linkMatrix.determinant()) < 1e-12) throw new Error('Could not determine the target link pose.');
      const isolated = isolateRigidPart(loaded.scene, selected.mesh);
      if (upAxis === 'y') isolated.applyMatrix4(new THREE.Matrix4().makeRotationX(Math.PI/2));
      isolated.applyMatrix4(linkMatrix.clone().invert());
      const {GLTFExporter} = await import('three/examples/jsm/exporters/GLTFExporter.js');
      const bytes = await new GLTFExporter().parseAsync(isolated, {binary: true, onlyVisible: false});
      if (!(bytes instanceof ArrayBuffer)) throw new Error('Could not create a binary GLB part.');
      const workspace = useWorkspaceStore.getState();
      if (workspace.revision !== revision || workspace.activeComponentId !== componentId || !workspace.workspace.components[componentId]?.robot.links[linkId]) throw new Error('The robot changed during export. Try pairing again.');
      const safeName = selected.label.replace(/[^a-zA-Z0-9_-]+/g, '_').slice(0,40) || 'part';
      const filePath = `meshes/rigged/${safeName}_${crypto.randomUUID()}.glb`;
      const url = URL.createObjectURL(new Blob([bytes], {type: 'model/gltf-binary'}));
      useAssetsStore.getState().addAsset(filePath,url);
      const visual: UrdfVisual = {type:GeometryType.MESH, dimensions:{x:1,y:1,z:1}, color:'#ffffff', meshPath:filePath, origin:{xyz:{x:0,y:0,z:0},rpy:{r:0,p:0,y:0}}};
      const latest = workspace.workspace.components[componentId].robot.links[linkId];
      const patch = latest.visual.type === GeometryType.NONE ? {visual} : {visualBodies:[...(latest.visualBodies ?? []),visual]};
      try {
        if (!workspace.updateLink({type:'link',componentId,entityId:linkId},patch,{label:'Pair GLB part to link'})) throw new Error('The link is locked or could not be updated.');
      } catch (error) { useAssetsStore.getState().removeAsset(filePath); throw error; }
      setMessage(`Paired ${selected.label} to ${target.name}. Save the project to keep it.`);
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not pair this part.'); }
    finally { setBusy(false); }
  };
  if (!open) return null;
  return <div className="origin-rig-wrap"><section className="origin-rig-panel" aria-label="Mesh pairing">
    <header><strong>Mesh pairing</strong><button type="button" aria-label="Close mesh pairing" onClick={close}>×</button></header>
    <p>Import a self-contained GLB through File first. Attach its rigid mesh parts to existing robot links; joints are edited in the structure tree.</p>
    <label>GLB asset <select aria-label="GLB asset" value={path} onChange={e => {generation.current++;setPath(e.target.value);setLoaded(null);setPart('');setMessage('');setBusy(false);}}><option value="">Choose a GLB…</option>{paths.map(p=><option key={p} value={p}>{p}</option>)}</select></label>
    <button type="button" disabled={!path || busy} onClick={()=>void inspect()}>Inspect parts</button>
    {loaded && <>
      <label>Rigid part <select aria-label="Rigid mesh part" value={part} onChange={e=>setPart(e.target.value)}>{loaded.parts.map((p,i)=><option key={p.id} value={p.id}>{p.label} · {i+1}</option>)}</select></label>
      <label>Cut axis (GLB scene) <select aria-label="Cut axis" value={cutAxis} onChange={e=>setCutAxis(e.target.value as 'x'|'y'|'z')}><option value="x">X</option><option value="y">Y</option><option value="z">Z</option></select></label>
      {bounds && <p>Approximate {cutAxis.toUpperCase()} range: {bounds.min[cutAxis].toFixed(4)} to {bounds.max[cutAxis].toFixed(4)} (GLB scene units).</p>}
      <label>Cut coordinate <input aria-label="Cut coordinate" type="number" step="any" value={cutOffset} onChange={e=>setCutOffset(e.target.value)}/></label>
      <button type="button" disabled={!part || busy || cutOffset.trim()===''} onClick={split}>Split selected part</button>
      <p>Plane cuts use GLB scene coordinates, before the up-axis conversion. Cut surfaces are open; textures and UVs are retained. Split repeatedly to isolate limbs.</p>
      <label>Target link <select aria-label="Pair target link" value={link} onChange={e=>setLink(e.target.value)}><option value="">Choose a link…</option>{Object.values(component?.robot.links ?? {}).map(l=><option key={l.id} value={l.id}>{l.name || l.id}</option>)}</select></label>
      <label>GLB up axis <select aria-label="GLB up axis" value={upAxis} onChange={e=>setUpAxis(e.target.value as 'y'|'z')}><option value="y">Y up (standard glTF)</option><option value="z">Z up</option></select></label>
      <button type="button" disabled={!link || !part || busy} onClick={()=>void pair()}>Add part to link</button>
      {loaded.animationCount > 0 && <p>Embedded GLB animations are not converted to robot joint keyframes.</p>}

    </>}
    <p>Pairs visual geometry only. Set joint axes, pivots, limits, collision shapes and masses separately. Skinned, instanced and morph-target models are not supported. Existing visuals are retained. MuJoCo preview converts GLB to untextured convex mesh approximations; these are not validated collision shapes.</p>
    <p role="status">{message || 'Mesh alignment uses the current robot pose and component coordinates.'}</p>
  </section></div>;
}
