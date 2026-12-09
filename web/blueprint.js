// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: clean non-code visual node engine (anti-spaghetti magnetic lanes + buses)
// @purpose: replace messy scratch/blender node graphs with hierarchical typed buses
// @timestamp: 2026-12-08

// [`blueprint_engine`]
export class CleanBlueprint {
  constructor(name = "Untitled Graph") {
    this.name = name;
    this.lanes = new Map(); // laneId -> ordered nodes
    this.buses = [];        // typed multi-wire buses instead of spaghetti
  }

  addNode(laneId, node) {
    if (!this.lanes.has(laneId)) this.lanes.set(laneId, []);
    this.lanes.get(laneId).push({ ...node, collapsed: false });
  }

  connectBus(fromLane, toLane, type = "Signal") {
    this.buses.push({ fromLane, toLane, type });
  }

  // convert visual node graph into executable ctt x origin rust/cou code
  toCttOriginCode() {
    const lines = [
      `// generated from CleanBlueprint: ${this.name}`,
      `use crate::construct::rva::{OperatorGraph, OpNode};`,
      `pub fn build_graph() -> OperatorGraph {`,
      `    let mut g = OperatorGraph::default();`,
    ];
    for (const [lane, nodes] of this.lanes.entries()) {
      for (const n of nodes) {
        lines.push(`    g.push(OpNode::new("${lane}:${n.id || "op"}", "${n.kind || "cou"}"));`);
      }
    }
    lines.push(`    g`, `}`);
    return lines.join("\n");
  }
}
