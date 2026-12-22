import { useMemo, useState } from 'react';
import { getVisualGeometryEntries, updateVisualGeometryByObjectIndex } from '@/core/robot/visualBodies';
import { isEntityEditorLocked } from '@/core/robot/editorLock';
import { useAssetsStore } from '@/store/assetsStore';
import { useWorkspaceStore } from '@/store/workspaceStore';
import { assignLayer, LAYERS_PATH, readLayers, refKey, resolveLayerRef, visualSignature, type LayerDocument, type LayerGroup, type LayerRef } from './layers';
import './layers.css';

export function LayersPanel({ readOnly = false }: { readOnly?: boolean }) {
  const workspace = useWorkspaceStore((state) => state.workspace);
  const activeId = useWorkspaceStore((state) => state.activeComponentId);
  const stored = useAssetsStore((state) => state.allFileContents[LAYERS_PATH]);
  const document = useMemo(() => readLayers(stored), [stored]);
  const [name, setName] = useState('');
  const [message, setMessage] = useState('');
  const component = workspace.components[activeId];
  const entries = Object.entries(component?.robot.links ?? {}).flatMap(([linkId, link]) =>
    getVisualGeometryEntries(link).map(({ geometry, objectIndex }) => ({
      label: `${link.name || linkId} · ${geometry.name || geometry.meshPath?.split('/').pop() || `visual ${objectIndex + 1}`}`,
      ref: { componentId: activeId, linkId, index: objectIndex, signature: visualSignature(geometry) } satisfies LayerRef,
    })),
  );
  const save = (next: LayerDocument) => useAssetsStore.getState().addFileContent(LAYERS_PATH, JSON.stringify(next));
  const add = (names: string[]) => {
    if (document.groups.length + names.length > 100) { setMessage('Maximum 100 groups.'); return; }
    save({ version: 1, groups: [...document.groups, ...names.map((groupName) => ({ id: crypto.randomUUID(), name: groupName, members: [] }))] });
    setName(''); setMessage('Groups created. Assign existing visual pieces below.');
  };
  const setVisible = (group: LayerGroup, visible: boolean) => {
    const state = useWorkspaceStore.getState();
    const resolved = group.members.map((ref) => ({ ref, resolved: resolveLayerRef(state.workspace, ref) }));
    if (resolved.some(({ resolved: item }) => !item)) { setMessage('Some pieces changed or were removed. Reassign them before changing visibility.'); return; }
    if (resolved.some(({ ref }) => isEntityEditorLocked(state.workspace, { type: 'link', componentId: ref.componentId, entityId: ref.linkId }))) { setMessage('Unlock all affected links before changing group visibility.'); return; }
    let changed = 0;
    for (const { ref } of resolved) {
      const current = useWorkspaceStore.getState();
      const item = resolveLayerRef(current.workspace, ref);
      if (!item || (item.entry.geometry.visible !== false) === visible) continue;
      const next = updateVisualGeometryByObjectIndex(item.link, ref.index, { visible });
      if (current.updateLink({ type: 'link', componentId: ref.componentId, entityId: ref.linkId }, { visual: next.visual, visualBodies: next.visualBodies }, { label: `${visible ? 'Show' : 'Hide'} layer group` })) changed++;
    }
    setMessage(`${visible ? 'Shown' : 'Hidden'} ${changed} visual piece${changed === 1 ? '' : 's'}. Save the project to keep the change.`);
  };
  return <section className="origin-layer-panel" aria-label="Visual layers">
    <header><div><strong>Visual layers</strong><small>Groups of existing mesh pieces</small></div></header>
    <p>Group and hide visual pieces here. These are not paint layers and do not create missing geometry.</p>
    {readOnly && <p role="status">Exit source preview to edit layers.</p>}
    <div className="origin-layer-create"><input disabled={readOnly} aria-label="New group name" maxLength={80} placeholder="Group name" value={name} onChange={(event) => setName(event.target.value)} /><button type="button" disabled={readOnly || !name.trim()} onClick={() => add([name.trim()])}>Create group</button></div>
    <button type="button" disabled={readOnly} onClick={() => add(['Outer shell', 'Inner shell'])}>Add shell template</button>
    <div className="origin-layer-tree" role="list" aria-label="Visual layer groups">
    {!document.groups.length && <p>No groups yet. Create one or add the shell template.</p>}
    {document.groups.map((group, groupIndex) => <details className="origin-layer-group" key={group.id} open>
      <summary><span className="origin-layer-folder" aria-hidden="true">▸</span><strong>{group.name}</strong><span>{group.members.length}</span></summary>
      <div className="origin-layer-group-tools">
        <button type="button" disabled={readOnly || groupIndex === 0} aria-label={`Move group ${group.name} up`} onClick={() => { const groups = [...document.groups]; [groups[groupIndex - 1], groups[groupIndex]] = [groups[groupIndex], groups[groupIndex - 1]]; save({ version: 1, groups }); }}>↑</button>
        <button type="button" disabled={readOnly || groupIndex === document.groups.length - 1} aria-label={`Move group ${group.name} down`} onClick={() => { const groups = [...document.groups]; [groups[groupIndex + 1], groups[groupIndex]] = [groups[groupIndex], groups[groupIndex + 1]]; save({ version: 1, groups }); }}>↓</button>
        <button type="button" disabled={readOnly} aria-label={`Rename group ${group.name}`} onClick={() => {
          const nextName = window.prompt('Group name', group.name)?.trim();
          if (nextName) save({ version: 1, groups: document.groups.map((item) => item.id === group.id ? { ...item, name: nextName.slice(0, 80) } : item) });
        }}>Rename</button>
        <button type="button" disabled={readOnly || !group.members.length} onClick={() => setVisible(group, true)}>Show</button>
        <button type="button" disabled={readOnly || !group.members.length} onClick={() => setVisible(group, false)}>Hide</button>
        <button type="button" disabled={readOnly} aria-label={`Remove group ${group.name}`} onClick={() => { if (window.confirm(`Remove group ${group.name}? Its geometry will not be deleted.`)) save({ version: 1, groups: document.groups.filter((item) => item.id !== group.id) }); }}>×</button>
      </div>
      <ul>{group.members.map(member => {
        const item = resolveLayerRef(workspace, member), key = refKey(member);
        const label = entries.find(entry => refKey(entry.ref) === key)?.label ?? (item ? `${item.link.name || member.linkId} · ${item.entry.geometry.name || 'visual'}` : 'Missing or changed visual');
        return <li key={key}><span title={label}>{label}</span><button type="button" disabled={readOnly || !item} aria-label={`${item?.entry.geometry.visible === false ? 'Show' : 'Hide'} ${label}`} onClick={() => setVisible({ ...group, members: [member] }, item?.entry.geometry.visible === false)}>{item?.entry.geometry.visible === false ? 'Show' : 'Hide'}</button></li>;
      })}</ul>
    </details>)}
    </div>
    <h3>Assign visual pieces</h3>
    {!entries.length && <p>The active component has no visual pieces.</p>}
    {entries.map(({ ref, label }) => {
      const key = refKey(ref);
      const assigned = document.groups.find((group) => group.members.some((member) => refKey(member) === key));
      return <label key={key}><span>{label}</span><select disabled={readOnly} aria-label={`Group for ${label}`} value={assigned?.id ?? ''} onChange={(event) => save(assignLayer(document, ref, event.target.value))}><option value="">Ungrouped</option>{document.groups.map((group) => <option key={group.id} value={group.id}>{group.name}</option>)}</select></label>;
    })}
    <p role="status">{message || 'Save the project to keep groups and visibility.'}</p>
  </section>;
}
