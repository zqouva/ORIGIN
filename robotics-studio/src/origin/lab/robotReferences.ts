import { JointType, type RobotData } from '@/types';

export const REFERENCES_PATH = 'origin/robot-references.json';
export type PartReference = { hardwareId: string; notes: string };
type PartMap = Record<string, PartReference>;
export type ReferenceDocument = { version: 1; components: Record<string, { joints: PartMap; links: PartMap }> };
export type RobotSnapshot = { name: string; joints: { id: string; name: string; type: string; parent: string; child: string; position: number; lower: number | null; upper: number | null; controllable: boolean; reference: PartReference | null }[]; links: { id: string; name: string; reference: PartReference | null }[] };

export function readReferences(text: string | undefined): ReferenceDocument {
  const empty: ReferenceDocument = { version: 1, components: {} };
  if (!text || text.length > 1000000) return empty;
  try {
    const input = JSON.parse(text) as ReferenceDocument;
    if (input.version !== 1 || !input.components || typeof input.components !== 'object' || Array.isArray(input.components)) return empty;
    const components: ReferenceDocument['components'] = Object.create(null);
    for (const [componentId, entry] of Object.entries(input.components).slice(0, 200)) {
      if (!entry || typeof entry !== 'object') continue;
      const parse = (map: PartMap): PartMap => {
        const result: PartMap = Object.create(null);
        if (map && typeof map === 'object' && !Array.isArray(map)) for (const [id, ref] of Object.entries(map).slice(0, 2000)) {
          if (ref && typeof ref.hardwareId === 'string' && typeof ref.notes === 'string' && id.length <= 500) result[id] = { hardwareId: ref.hardwareId.slice(0, 200), notes: ref.notes.slice(0, 2000) };
        }
        return result;
      };
      components[componentId] = { joints: parse(entry.joints), links: parse(entry.links) };
    }
    return { version: 1, components };
  } catch { return empty; }
}

export function snapshotRobot(robot: RobotData, references: ReferenceDocument, componentId: string): RobotSnapshot {
  const parts = references.components[componentId];
  return {
    name: robot.name,
    joints: Object.entries(robot.joints).map(([id, joint]) => ({ id, name: joint.name, type: joint.type, parent: joint.parentLinkId, child: joint.childLinkId,
      position: Number.isFinite(joint.angle) ? joint.angle! : 0,
      lower: Number.isFinite(joint.limit?.lower) ? joint.limit!.lower! : null, upper: Number.isFinite(joint.limit?.upper) ? joint.limit!.upper! : null,
      controllable: [JointType.REVOLUTE, JointType.CONTINUOUS, JointType.PRISMATIC].includes(joint.type) && !joint.mimic,
      reference: parts?.joints[id] ?? null })),
    links: Object.entries(robot.links).map(([id, link]) => ({ id, name: link.name, reference: parts?.links[id] ?? null })),
  };
}

/** Validate again at the UI boundary; never trust a worker message. */
export function validateJointTarget(robot: RobotData, id: unknown, position: unknown): { id: string; name: string; position: number } {
  if (typeof id !== 'string' || !Object.hasOwn(robot.joints, id)) throw new Error('Unknown joint.');
  const joint = robot.joints[id];
  if (![JointType.REVOLUTE, JointType.CONTINUOUS, JointType.PRISMATIC].includes(joint.type) || joint.mimic) throw new Error(`Joint ${joint.name || id} cannot be driven directly.`);
  if (typeof position !== 'number' || !Number.isFinite(position)) throw new Error('Position must be finite.');
  if ((Number.isFinite(joint.limit?.lower) && position < joint.limit!.lower!) || (Number.isFinite(joint.limit?.upper) && position > joint.limit!.upper!)) throw new Error(`Position for ${joint.name || id} is outside model limits.`);
  return { id, name: joint.name, position };
}
