import { getVisualGeometryEntries } from '@/core/robot/visualBodies';
import type { AssemblyState, UrdfVisual } from '@/types';

export const LAYERS_PATH = 'origin/layers.json';
export interface LayerRef { componentId: string; linkId: string; index: number; signature: string }
export interface LayerGroup { id: string; name: string; members: LayerRef[] }
export interface LayerDocument { version: 1; groups: LayerGroup[] }

/** A locator also records the asset identity so an index shift cannot hide a different visual. */
export function visualSignature(visual: UrdfVisual): string {
  return JSON.stringify([visual.type, visual.meshPath ?? '', visual.name ?? '']);
}
export function refKey(ref: LayerRef): string {
  return JSON.stringify([ref.componentId, ref.linkId, ref.index, ref.signature]);
}
export function resolveLayerRef(workspace: AssemblyState, ref: LayerRef) {
  const link = workspace.components[ref.componentId]?.robot.links[ref.linkId];
  const entry = link && getVisualGeometryEntries(link).find((item) => item.objectIndex === ref.index);
  return entry && visualSignature(entry.geometry) === ref.signature ? { link, entry } : null;
}
export function readLayers(text?: string): LayerDocument {
  try {
    const value: unknown = JSON.parse(text ?? 'null');
    if (!value || typeof value !== 'object' || !('version' in value) || value.version !== 1 || !('groups' in value) || !Array.isArray(value.groups)) return { version: 1, groups: [] };
    const ids = new Set<string>();
    const groups: LayerGroup[] = [];
    for (const group of value.groups.slice(0, 100)) {
      if (!group || typeof group.id !== 'string' || !group.id || ids.has(group.id) || typeof group.name !== 'string' || !group.name.trim() || !Array.isArray(group.members)) continue;
      ids.add(group.id);
      const members: LayerRef[] = group.members.slice(0, 10000).filter((ref: unknown): ref is LayerRef => {
        if (!ref || typeof ref !== 'object') return false;
        const r = ref as Record<string, unknown>;
        return typeof r.componentId === 'string' && typeof r.linkId === 'string' && Number.isSafeInteger(r.index) && (r.index as number) >= 0 && typeof r.signature === 'string';
      });
      groups.push({ id: group.id, name: group.name.slice(0, 80), members });
    }
    return { version: 1, groups };
  } catch { return { version: 1, groups: [] }; }
}
export function assignLayer(document: LayerDocument, ref: LayerRef, groupId: string): LayerDocument {
  const key = refKey(ref);
  return { version: 1, groups: document.groups.map((group) => ({ ...group, members: [
    ...group.members.filter((member) => refKey(member) !== key),
    ...(group.id === groupId ? [ref] : []),
  ] })) };
}
