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
}
