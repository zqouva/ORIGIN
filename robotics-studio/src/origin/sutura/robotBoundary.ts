// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: bounded sutura analysis of a robot topology
// @purpose: refine observable link states under declared traversal actions
// @timestamp: 2026-12-06

import { refine } from './closure';

type Joint = { parentLinkId: string; childLinkId: string };
export function analyzeTopology(links: Record<string, unknown>, joints: Record<string, Joint>) {
  const ids = Object.keys(links).sort();
  if (!ids.length) return null;
  if (ids.length > 500) throw new RangeError('SUTURA analysis is limited to 500 links');
  const indices = new Map(ids.map((id, i) => [id, i]));
  const parents = ids.map((_, i) => i), children: number[][] = ids.map(() => []);
  for (const joint of Object.values(joints)) {
    const a = indices.get(joint.parentLinkId), b = indices.get(joint.childLinkId);
    if (a === undefined || b === undefined) continue;
    parents[b] = a; children[a].push(b);
  }
  for (const list of children) list.sort((a, b) => ids[a].localeCompare(ids[b]));
  // Observations distinguish leaves from branching links. Actions move to the
  // parent or lexicographically first child; unavailable moves stay in place.
  const read = children.map((child) => child.length === 0 ? 0 : child.length === 1 ? 1 : 2);
  const firstChild = children.map((child, i) => child[0] ?? i);
  const result = refine({read, actions: [parents, firstChild]});
  return {links: ids.length, classes: new Set(result.core).size, rounds: result.rounds.length, classByLink: Object.fromEntries(ids.map((id, index) => [id, result.core[index]]))};
}
