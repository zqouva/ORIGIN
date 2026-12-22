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
import {extrudeSelectedFaces, moveSelectedFaces, pokeSelectedFaces, resizeFaceSelection, reverseSelectedFaces, smoothSelectedFaces, splitSelectedFaces, subdivideMesh} from './faceModeling';
import {FaceSelectionPreview} from './FaceSelectionPreview';
import {MeshEditHistory} from './meshEditHistory';
import {paintSelectedTexture, paintTextureStroke, type TextureBrushPoint} from './texturePaint';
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
  const [modelOpen,setModelOpen] = useState(false), [radius,setRadius] = useState('0.03'), [subtract,setSubtract] = useState(false), [connectedBrush,setConnectedBrush] = useState(false);
  const [selection,setSelection] = useState<Set<number>>(() => new Set()), [canUndo,setCanUndo] = useState(false), [canRedo,setCanRedo] = useState(false), [historyLimited,setHistoryLimited] = useState(false);
  const [move,setMove] = useState({x:'0',y:'0',z:'0'});
  const [smoothStrength,setSmoothStrength] = useState('0.25'), [extrudeDistance,setExtrudeDistance] = useState('0.01');
  const [paintColor,setPaintColor] = useState('#ff6c0a'), [paintOpacity,setPaintOpacity] = useState('1');
  const [textureBrush,setTextureBrush] = useState(false), [paintRadius,setPaintRadius] = useState('12');
  const historyRef = useRef<MeshEditHistory | null>(null);
  const clearUndo = () => { historyRef.current?.clear(); historyRef.current = null; setCanUndo(false); setCanRedo(false); setHistoryLimited(false); };
  const installEdit = (scene: THREE.Object3D, parent: THREE.Object3D, original: THREE.Mesh, pieces: THREE.Mesh[]) => {
    const history = historyRef.current ?? new MeshEditHistory(scene); historyRef.current = history;
    history.apply({parent, original, pieces}); setCanUndo(history.canUndo); setCanRedo(history.canRedo); setHistoryLimited(!history.canUndo);
  };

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
  const loadedScene = loaded?.scene;
  useEffect(() => () => { const history = historyRef.current; if (history && history.scene === loadedScene) { history.clear(); historyRef.current = null; } if (loadedScene) disposeObject3D(loadedScene, true); }, [loadedScene]);
  useEffect(() => { setSelection(new Set()); }, [part, loaded?.scene]);
  useEffect(() => { if (link && !component?.robot.links[link]) setLink(''); }, [component,link]);

  const inspect = async () => {
    const url = assets[path];
    if (!url || (!url.startsWith('blob:') && !url.startsWith('data:'))) { setMessage('Choose a local GLB from the asset library.'); return; }
    clearUndo(); const id = ++generation.current; setBusy(true); setMessage('Reading GLB…'); setPart(''); setLoaded(null);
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
      installEdit(loaded.scene, parent, selected.mesh, pieces);
      const parts=findRigidMeshParts(loaded.scene);
      setLoaded({...loaded,parts}); setPart(pieces[0].uuid);
      setMessage('Split into two uncapped surfaces. Choose either piece to split again or attach to a link.');
    } catch(error) { setMessage(error instanceof Error ? error.message : 'Could not split mesh.'); }
  };
  const splitSelection = (remove = false) => {
    const target = loaded?.parts.find(item => item.id === part)?.mesh;
    if (!loaded || !target?.parent) return;
    try {
      const pieces = splitSelectedFaces(target, selection);
      const parent = target.parent;
      const kept = remove ? [pieces[1]] : pieces;
      if (remove) pieces[0].geometry.dispose();
      installEdit(loaded.scene, parent, target, kept);
      setLoaded({ ...loaded, parts: findRigidMeshParts(loaded.scene) }); setPart(kept[0].uuid); setSelection(new Set());
      setMessage(remove ? 'Selected faces removed in the inspector. Undo or apply the edit to a visual.' : 'Selection and remainder are now separate parts. This edit is only in the inspector until applied to a visual.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not split selection.'); }
  };
  const moveFaces = () => {
    const target = loaded?.parts.find(item => item.id === part)?.mesh;
    if (!loaded || !target?.parent) return;
    try {
      if (Object.values(move).some(value => !value.trim())) throw new Error('Enter all three move values.');
      const edited = moveSelectedFaces(target, selection, new THREE.Vector3(Number(move.x), Number(move.y), Number(move.z)));
      installEdit(loaded.scene, target.parent, target, [edited]);
      setLoaded({ ...loaded, parts: findRigidMeshParts(loaded.scene) }); setPart(edited.uuid); setSelection(new Set());
      setMessage('Moved selected vertices; adjacent faces sharing vertices moved too. Apply to a visual to keep this edit.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not move faces.'); }
  };
  const resizeSelection = (shrink: boolean) => {
    const target = loaded?.parts.find(item => item.id === part)?.mesh;
    if (!target) return;
    try { setSelection(resizeFaceSelection(target, selection, shrink)); setMessage(shrink ? 'Selection shrunk across shared vertices.' : 'Selection grown across shared vertices.'); }
    catch (error) { setMessage(error instanceof Error ? error.message : 'Could not resize selection.'); }
  };
  const smoothFaces = () => {
    const target = loaded?.parts.find(item => item.id === part)?.mesh;
    if (!loaded || !target?.parent) return;
    try {
      if (!smoothStrength.trim()) throw new Error('Enter a smoothing strength.');
      const edited = smoothSelectedFaces(target, selection, Number(smoothStrength));
      installEdit(loaded.scene, target.parent, target, [edited]);
      setLoaded({ ...loaded, parts: findRigidMeshParts(loaded.scene) }); setPart(edited.uuid); setSelection(new Set());
      setMessage('Smoothed selected vertices; shared neighbors may move. Apply to a visual to keep this edit.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not smooth faces.'); }
  };
  const extrudeFaces = () => {
    const target = loaded?.parts.find(item => item.id === part)?.mesh;
    if (!loaded || !target?.parent) return;
    try {
      if (!extrudeDistance.trim()) throw new Error('Enter an extrusion distance.');
      const edited = extrudeSelectedFaces(target, selection, Number(extrudeDistance));
      installEdit(loaded.scene, target.parent, target, [edited]);
      setLoaded({ ...loaded, parts: findRigidMeshParts(loaded.scene) }); setPart(edited.uuid); setSelection(new Set());
      setMessage('Extruded selected faces in the inspector. Apply to a visual to keep this edit.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not extrude faces.'); }
  };
  const editSelectedTopology = (mode: 'poke' | 'reverse') => {
    const target = loaded?.parts.find(item => item.id === part)?.mesh;
    if (!loaded || !target?.parent) return;
    try {
      const edited = mode === 'poke' ? pokeSelectedFaces(target, selection) : reverseSelectedFaces(target, selection);
      installEdit(loaded.scene, target.parent, target, [edited]);
      setLoaded({ ...loaded, parts: findRigidMeshParts(loaded.scene) }); setPart(edited.uuid); setSelection(new Set());
      setMessage(mode === 'poke' ? 'Poked selected faces in the inspector. Apply to a visual to keep this edit.' : 'Reversed selected faces in the inspector. Apply to a visual to keep this edit.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not edit selected faces.'); }
  };
  const paintTexture = () => {
    const target = loaded?.parts.find(item => item.id === part)?.mesh;
    if (!loaded || !target?.parent) return;
    try {
      if (!paintOpacity.trim()) throw new Error('Enter a paint opacity.');
      const edited = paintSelectedTexture(target, selection, paintColor, Number(paintOpacity));
      installEdit(loaded.scene, target.parent, target, [edited]);
      setLoaded({ ...loaded, parts: findRigidMeshParts(loaded.scene) }); setPart(edited.uuid); setSelection(new Set());
      setMessage('Painted selected UV faces in the inspector. Apply to a visual to keep this edit.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not paint the texture.'); }
  };
  const paintStroke = (points: TextureBrushPoint[]) => {
    const target = loaded?.parts.find(item => item.id === part)?.mesh;
    if (!loaded || !target?.parent || busy) return;
    try {
      if (!paintOpacity.trim() || !paintRadius.trim()) throw new Error('Enter brush opacity and radius.');
      const edited = paintTextureStroke(target, points, paintColor, Number(paintOpacity), Number(paintRadius));
      installEdit(loaded.scene, target.parent, target, [edited]);
      setLoaded({ ...loaded, parts: findRigidMeshParts(loaded.scene) }); setPart(edited.uuid); setSelection(new Set());
      setMessage('Painted a UV texture brush stroke in the inspector. Apply to a visual to keep this edit.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not paint the texture stroke.'); }
  };
  const subdividePart = (smooth: boolean) => {
    const target = loaded?.parts.find(item => item.id === part)?.mesh;
    if (!loaded || !target?.parent) return;
    try {
      const edited = subdivideMesh(target, smooth);
      installEdit(loaded.scene, target.parent, target, [edited]);
      setLoaded({ ...loaded, parts: findRigidMeshParts(loaded.scene) }); setPart(edited.uuid); setSelection(new Set());
      setMessage(`${smooth ? 'Smoothly' : 'Linearly'} subdivided the whole part in the inspector. Apply to a visual to keep this edit.`);
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not subdivide mesh.'); }
  };
  const stepHistory = (redo = false) => {
    const history = historyRef.current;
    if (!loaded || !history) return;
    try {
      const mesh = redo ? history.redo() : history.undo();
      if (!mesh) return;
      setCanUndo(history.canUndo); setCanRedo(history.canRedo); setHistoryLimited(false);
      setLoaded({ ...loaded, parts: findRigidMeshParts(loaded.scene) }); setPart(mesh.uuid); setSelection(new Set());
      setMessage(redo ? 'Last face edit redone.' : 'Last face edit undone.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Could not change edit history.'); }
  };
  const applyParts = async () => {
    if (!loaded || !component || component.id !== activeId || !link) { setMessage('Choose a target link.'); return; }
    const componentId = component.id, linkId = link, revision = useWorkspaceStore.getState().revision, operationGeneration = generation.current;
    const target = component.robot.links[linkId];
    const sources = target ? [{ visual: target.visual, index: -1 }, ...(target.visualBodies ?? []).map((visual, index) => ({ visual, index }))].filter(item => item.visual.type === GeometryType.MESH && item.visual.meshPath === path) : [];
    if (sources.length !== 1) { setMessage('Choose a link with exactly one visual using the inspected GLB. This operation replaces that visual only.'); return; }
    if (sources[0].visual.meshMaterialGroups?.length || sources[0].visual.submeshName) { setMessage('Visuals with custom face-material groups or submesh filters cannot be replaced safely.'); return; }
    if (loaded.parts.length > 64) { setMessage('At most 64 parts can be applied at once.'); return; }
    setBusy(true);
    const registered: string[] = [];
    try {
      const { GLTFExporter } = await import('three/examples/jsm/exporters/GLTFExporter.js');
      const bytes: ArrayBuffer[] = [];
      for (const item of loaded.parts) {
        const result = await new GLTFExporter().parseAsync(isolateRigidPart(loaded.scene, item.mesh), { binary: true, onlyVisible: false });
        if (!(result instanceof ArrayBuffer)) throw new Error('Could not export a mesh part.');
        bytes.push(result);
      }
      const workspace = useWorkspaceStore.getState();
      if (generation.current !== operationGeneration || workspace.revision !== revision || workspace.activeComponentId !== componentId || useAssetsStore.getState().assets[path] !== assets[path]) throw new Error('The project changed during export. Try again.');
      const latest = workspace.workspace.components[componentId]?.robot.links[linkId];
      if (!latest) throw new Error('Target link no longer exists.');
      const visuals: UrdfVisual[] = bytes.map((buffer, index) => {
        const filePath = `meshes/modeled/${crypto.randomUUID()}.glb`;
        const url = URL.createObjectURL(new Blob([buffer], { type: 'model/gltf-binary' }));
        useAssetsStore.getState().addAsset(filePath, url); registered.push(filePath);
        return { ...structuredClone(sources[0].visual), name: loaded.parts[index].label, meshPath: filePath };
      });
      let patch: { visual?: UrdfVisual; visualBodies: UrdfVisual[] };
      if (sources[0].index < 0) patch = { visual: visuals[0], visualBodies: [...visuals.slice(1), ...(latest.visualBodies ?? [])] };
      else { const bodies = [...(latest.visualBodies ?? [])]; bodies.splice(sources[0].index, 1, ...visuals); patch = { visualBodies: bodies }; }
      if (!workspace.updateLink({ type: 'link', componentId, entityId: linkId }, patch, { label: 'Apply modeled mesh parts' })) throw new Error('The target link is locked or could not be updated.');
      setMessage(`Applied ${visuals.length} visual parts. The original asset is retained. Save the project to keep your changes.`);
    } catch (error) { registered.forEach(file => useAssetsStore.getState().removeAsset(file)); setMessage(error instanceof Error ? error.message : 'Could not apply modeled parts.'); }
    finally { setBusy(false); }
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
    <label>GLB asset <select aria-label="GLB asset" disabled={busy} value={path} onChange={e => {generation.current++;clearUndo();setPath(e.target.value);setLoaded(null);setPart('');setMessage('');setBusy(false);}}><option value="">Choose a GLB…</option>{paths.map(p=><option key={p} value={p}>{p}</option>)}</select></label>
    <button type="button" disabled={!path || busy} onClick={()=>void inspect()}>Inspect parts</button>
    {loaded && <>
      <label>Rigid part <select aria-label="Rigid mesh part" disabled={busy} value={part} onChange={e=>{setPart(e.target.value);setSelection(new Set());}}>{loaded.parts.map((p,i)=><option key={p.id} value={p.id}>{p.label} · {i+1}</option>)}</select></label>
      <details open={modelOpen} onToggle={e => setModelOpen(e.currentTarget.open)}><summary>Face modeling</summary>
        {modelOpen && loaded.parts.find(item => item.id === part) && <>
          <p>{textureBrush ? 'Drag on the preview to paint. Disable texture brush mode to orbit or select.' : 'Click to brush-select faces. Drag to orbit, scroll to zoom; Shift-click subtracts. The brush selects through the mesh. Connected mode limits it to the hit surface by shared edges, but does not test visibility.'}</p>
          <FaceSelectionPreview scene={loaded.scene} mesh={loaded.parts.find(item => item.id === part)!.mesh} selected={selection} radius={Number(radius)} subtract={subtract} connected={connectedBrush} textureBrush={textureBrush}
            onStroke={paintStroke} onSelect={(faces, remove) => setSelection(previous => { const next = new Set(previous); faces.forEach(face => remove ? next.delete(face) : next.add(face)); return next; })} onError={setMessage} />
          <label>Brush radius (scene units) <input aria-label="Face brush radius" type="number" min="0.00001" max="10" step="0.01" value={radius} onChange={e => setRadius(e.target.value)} /></label>
          <label><input type="checkbox" checked={connectedBrush} onChange={e => setConnectedBrush(e.target.checked)} /> Connected brush (shared edges)</label>
          <label><input type="checkbox" checked={subtract} onChange={e => setSubtract(e.target.checked)} /> Subtract from selection</label>
          <p>{selection.size} faces selected</p>
          <div className="origin-model-actions"><button type="button" onClick={() => resizeSelection(false)} disabled={!selection.size || busy}>Grow selection</button><button type="button" onClick={() => resizeSelection(true)} disabled={!selection.size || busy}>Shrink selection</button></div>
          <label><input type="checkbox" checked={textureBrush} disabled={busy} onChange={e => setTextureBrush(e.target.checked)} /> Texture brush mode (drag on preview)</label>
          <label>Texture brush radius (pixels) <input aria-label="Texture brush radius" type="number" min="1" max="128" step="1" value={paintRadius} onChange={e => setPaintRadius(e.target.value)} /></label>
          <p>Brush mode paints UV pixels on the visible hit surface; turn it off to orbit or select faces. UV overlaps also receive paint.</p>
          <label>Texture paint color <input aria-label="Texture paint color" type="color" value={paintColor} onChange={e => setPaintColor(e.target.value)} /></label>
          <label>Texture paint opacity <input aria-label="Texture paint opacity" type="number" min="0.01" max="1" step="0.05" value={paintOpacity} onChange={e => setPaintOpacity(e.target.value)} /></label>
          <button type="button" onClick={paintTexture} disabled={!selection.size || busy}>Paint selected faces onto texture</button>
          <p>Paints a copy of the base-color texture using UVs. Overlapping UV islands also change. Single material and untransformed UV0 textures only.</p>
          <div className="origin-model-actions"><button type="button" onClick={() => editSelectedTopology('poke')} disabled={!selection.size || busy}>Poke selected faces</button><button type="button" onClick={() => editSelectedTopology('reverse')} disabled={!selection.size || busy}>Reverse selected faces</button></div>
          <p>Poke splits each selected triangle at its center. Reverse flips its winding; faces may disappear when viewed from the original side.</p>
          <div className="origin-model-actions"><button type="button" onClick={() => subdividePart(false)} disabled={busy}>Subdivide whole part</button><button type="button" onClick={() => subdividePart(true)} disabled={busy}>Smooth subdivide whole part</button></div>
          <p>Subdivision replaces every triangle with six. Smooth subdivision changes the shape; UV seams and disconnected vertices remain separate.</p>
          <label>Extrusion distance (mesh-local units) <input aria-label="Extrusion distance" type="number" step="0.01" value={extrudeDistance} onChange={e => setExtrudeDistance(e.target.value)} /></label><button type="button" onClick={extrudeFaces} disabled={!selection.size || busy}>Extrude selected faces</button>
          <p>Extrusion creates new geometry along the selected vertex normals. Side walls have collapsed UVs; seams remain disconnected.</p>
          <label>Smoothing strength <input aria-label="Smoothing strength" type="number" min="0.01" max="1" step="0.05" value={smoothStrength} onChange={e => setSmoothStrength(e.target.value)} /></label><button type="button" onClick={smoothFaces} disabled={!selection.size || busy}>Smooth selected faces</button>
          <p>Grow and shrink use shared vertex indices. Smoothing changes the shape, including shared vertices; UV seams and non-indexed triangles remain disconnected.</p>
          <div className="origin-model-move">{(['x','y','z'] as const).map(axis => <label key={axis}>{axis.toUpperCase()} <input aria-label={`Move faces ${axis.toUpperCase()}`} type="number" step="0.01" value={move[axis]} onChange={e => setMove({...move, [axis]:e.target.value})} /></label>)}<button type="button" onClick={moveFaces} disabled={!selection.size || busy}>Move faces</button></div>
          <p>Moves are in mesh-local units. Shared vertices also move neighboring faces; normals are recomputed.</p>
          <div className="origin-model-actions"><button type="button" onClick={() => setSelection(new Set())} disabled={!selection.size}>Clear selection</button><button type="button" onClick={() => splitSelection()} disabled={!selection.size || busy}>Separate selected faces</button><button type="button" onClick={() => splitSelection(true)} disabled={!selection.size || busy}>Delete selected faces</button><button type="button" onClick={() => stepHistory()} disabled={!canUndo || busy}>Undo last edit</button><button type="button" onClick={() => stepHistory(true)} disabled={!canRedo || busy}>Redo last edit</button></div>
          <p>Inspector history holds up to eight edits within a 256 MB mesh and paint-texture budget. Undo does not revert an already-applied robot visual.</p>{historyLimited && <p role="alert">This edit exceeded the history budget and cannot be undone in the inspector.</p>}
        </>}
      </details>
      <label>Cut axis (GLB scene) <select aria-label="Cut axis" value={cutAxis} onChange={e=>setCutAxis(e.target.value as 'x'|'y'|'z')}><option value="x">X</option><option value="y">Y</option><option value="z">Z</option></select></label>
      {bounds && <p>Approximate {cutAxis.toUpperCase()} range: {bounds.min[cutAxis].toFixed(4)} to {bounds.max[cutAxis].toFixed(4)} (GLB scene units).</p>}
      <label>Cut coordinate <input aria-label="Cut coordinate" type="number" step="any" value={cutOffset} onChange={e=>setCutOffset(e.target.value)}/></label>
      <button type="button" disabled={!part || busy || cutOffset.trim()===''} onClick={split}>Split selected part</button>
      <p>Plane cuts use GLB scene coordinates, before the up-axis conversion. Cut surfaces are open; textures and UVs are retained. Split repeatedly to isolate limbs.</p>
      <label>Target link <select aria-label="Pair target link" disabled={busy} value={link} onChange={e=>setLink(e.target.value)}><option value="">Choose a link…</option>{Object.values(component?.robot.links ?? {}).map(l=><option key={l.id} value={l.id}>{l.name || l.id}</option>)}</select></label>
      <label>GLB up axis <select aria-label="GLB up axis" value={upAxis} onChange={e=>setUpAxis(e.target.value as 'y'|'z')}><option value="y">Y up (standard glTF)</option><option value="z">Z up</option></select></label>
      <button type="button" disabled={!link || !part || busy} onClick={()=>void pair()}>Add part to link</button>
      <button type="button" disabled={!link || !loaded.parts.length || busy} onClick={()=>void applyParts()}>Replace matching visual with edited parts</button>
      <p>Replacement preserves the visual transform and keeps the original asset. New parts are visual only; assign them to layer groups after applying.</p>
      {loaded.animationCount > 0 && <p>Embedded GLB animations are not converted to robot joint keyframes.</p>}

    </>}
    <p>Pairs visual geometry only. Set joint axes, pivots, limits, collision shapes and masses separately. Skinned, instanced and morph-target models are not supported. Existing visuals are retained. MuJoCo preview converts GLB to untextured convex mesh approximations; these are not validated collision shapes.</p>
    <p role="status">{message || 'Mesh alignment uses the current robot pose and component coordinates.'}</p>
  </section></div>;
}
