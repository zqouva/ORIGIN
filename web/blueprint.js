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

  // convert visual node graph into sandboxed profile/post css
  toProfileCss() {
    const lines = [`/* generated from CleanBlueprint: ${this.name} */`, `.profile-card, .forum-post {`];
    for (const [, nodes] of this.lanes.entries()) {
      for (const n of nodes) {
        if (n.prop && n.value) lines.push(`  ${n.prop}: ${n.value};`);
      }
    }
    lines.push(`}`);
    return lines.join("\n");
  }
}
