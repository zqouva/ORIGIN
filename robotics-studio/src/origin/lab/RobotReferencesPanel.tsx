import { useState } from 'react';
import type { RobotData } from '@/types';
import { useAssetsStore } from '@/store/assetsStore';
import { REFERENCES_PATH, readReferences, snapshotRobot } from './robotReferences';
import { downloadFile } from './sourceFiles';

export function RobotReferencesPanel({ robot, componentId, readOnly }: { robot: RobotData; componentId: string; readOnly: boolean }) {
  const text = useAssetsStore(s => s.allFileContents[REFERENCES_PATH]);
  const [kind, setKind] = useState<'joints' | 'links'>('joints');
  const [selected, setSelected] = useState('');
  const document = readReferences(text), items = kind === 'joints' ? robot.joints : robot.links;
  const id = Object.hasOwn(items, selected) ? selected : Object.keys(items)[0] ?? '';
  const reference = document.components[componentId]?.[kind]?.[id] ?? { hardwareId: '', notes: '' };
  const update = (field: 'hardwareId' | 'notes', value: string) => {
    if (readOnly || !id) return;
    const component = document.components[componentId] ?? { joints: Object.create(null), links: Object.create(null) };
    component[kind][id] = { ...reference, [field]: value };
    document.components[componentId] = component;
    useAssetsStore.getState().addFileContent(REFERENCES_PATH, JSON.stringify(document));
  };
  return <details className="origin-runtime-details"><summary>Robot part references</summary>
    <p>Link model parts to real part identifiers and notes. These references are data for your code, not a hardware connection. Save the robot project to keep them.</p>
    <button type="button" onClick={() => downloadFile(JSON.stringify(snapshotRobot(robot, document, componentId), null, 2), 'robot-reference.json', 'application/json')}>Download robot reference</button>
    <label>Part type <select aria-label="Reference part type" value={kind} onChange={e => { setKind(e.target.value as 'joints'|'links'); setSelected(''); }}><option value="joints">Joints</option><option value="links">Links</option></select></label>
    <label>Part <select aria-label="Reference part" value={id} onChange={e => setSelected(e.target.value)}>{Object.entries(items).map(([key, item]) => <option key={key} value={key}>{item.name || key} · {key}</option>)}</select></label>
    {id && <><label>Real part identifier <input aria-label="Real part identifier" value={reference.hardwareId} maxLength={200} disabled={readOnly} onChange={e => update('hardwareId', e.target.value)} /></label>
      <label>Notes <textarea aria-label="Part reference notes" value={reference.notes} maxLength={2000} disabled={readOnly} onChange={e => update('notes', e.target.value)} /></label><small>Model ID: {id}</small></>}
  </details>;
}
