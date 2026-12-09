// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: recursive visual acquisition
// @purpose: store versioned, parameterised visual procedures
// @timestamp: 2026-12-08

// [`procedure registry`]
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::knowledge::Provenance;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamSpec {
    pub name: String,
    pub kind: String,
    pub default_value: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum OpNode {
    Skeleton { segments: Vec<(String, f32)> },
    ProfileSweep { width_knots: Vec<(f32, f32)> },
    AttachPort { port: String, offset: (f32, f32) },
    FoldDrape { count: u32, amplitude: f32 },
    SurfacePattern { kind: String, frequency: f32 },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OperatorGraph {
    pub ops: Vec<OpNode>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisualProcedure {
    pub id: String,
    pub version: u32,
    pub inputs: Vec<ParamSpec>,
    pub body: OperatorGraph,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, Default)]
pub struct RvaRegistry {
    pub procedures: BTreeMap<String, VisualProcedure>,
}

impl RvaRegistry {
    pub fn register(&mut self, proc: VisualProcedure) {
        self.procedures.insert(proc.id.clone(), proc);
    }

    pub fn get(&self, id: &str) -> Option<&VisualProcedure> {
        self.procedures.get(id)
    }
}
