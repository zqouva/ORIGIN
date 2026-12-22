import { entityRefKey } from '@/types';
import type { AssemblySceneProjection } from '@/core/robot/assemblySceneProjection';
import type { CodeTarget } from './codeTargets';

/** Resolve local references through the exact assembly projection, never by an ambiguous name. */
export function projectCodeTargets(projection: AssemblySceneProjection, componentId: string | null, targets: Record<string, CodeTarget>): Record<string, number> {
  const pose: Record<string, number> = Object.create(null);
  if (!componentId) return pose;
  for (const target of Object.values(targets)) {
    const id = projection.entityRefKeyToGlobal.get(entityRefKey({type:'joint', componentId, entityId:target.id}));
    if (id && projection.robotData.joints[id]?.name === target.name && Number.isFinite(target.position)) pose[id] = target.position;
  }
  return pose;
}
