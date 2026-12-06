//! CVR — Constructive Visual Representation.
//!
//! Cooperating hybrid representation:
//! - Hierarchical articulated frame tree (`VisualNode` + `Transform2D`)
//! - Arc-length parameterised medial skeletons + width profiles
//! - Shared-boundary `PlanarMap` topology
//! - Continuous 2.5D depth/normal fields + `Material` + `LightSource`s
//!
//! This module defines the data contracts and layout/geometry primitives for CVR.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::curve::Pt;

pub type NodeId = String;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform2D {
    pub tx: f32,
    pub ty: f32,
    pub rot: f32,
    pub scale: f32,
}

impl Default for Transform2D {
    fn default() -> Self {
        Transform2D {
            tx: 0.0,
            ty: 0.0,
            rot: 0.0,
            scale: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArcLengthCurve {
    pub points: Vec<Pt>,
    pub arc_lengths: Vec<f32>,
    pub total_length: f32,
}

impl ArcLengthCurve {
    pub fn from_points(points: Vec<Pt>) -> Self {
        let mut arc_lengths = Vec::with_capacity(points.len());
        let mut acc = 0.0f32;
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                acc += p.dist(points[i - 1]);
            }
            arc_lengths.push(acc);
        }
        ArcLengthCurve {
            points,
            arc_lengths,
            total_length: acc,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WidthProfile {
    /// `(arc_fraction in [0, 1], half_width)` knots.
    pub knots: Vec<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GeometryRep {
    ProfiledSpine {
        spine: ArcLengthCurve,
        profile: WidthProfile,
    },
    ClosedContour {
        boundary: ArcLengthCurve,
    },
    FieldMask {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub albedo: [f32; 3],
    pub roughness: f32,
    pub translucency: f32,
    pub ink_weight: f32,
    pub woven: bool,
    pub striped: bool,
}

impl Default for Material {
    fn default() -> Self {
        Material {
            albedo: [0.5, 0.5, 0.5],
            roughness: 0.6,
            translucency: 0.0,
            ink_weight: 0.5,
            woven: false,
            striped: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LightSource {
    pub id: String,
    pub dir: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera2D {
    pub w: usize,
    pub h: usize,
    pub horizon_y: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanarEdge {
    pub id: usize,
    pub left_face: Option<NodeId>,
    pub right_face: Option<NodeId>,
    pub curve: Vec<Pt>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanarMap {
    pub edges: Vec<PlanarEdge>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisualNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub local_frame: Transform2D,
    pub geometry: GeometryRep,
    pub material: Material,
    pub depth: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneGraph {
    pub nodes: BTreeMap<NodeId, VisualNode>,
    pub topology: PlanarMap,
    pub lights: Vec<LightSource>,
    pub camera: Camera2D,
}

impl SceneGraph {
    pub fn new(w: usize, h: usize) -> Self {
        SceneGraph {
            nodes: BTreeMap::new(),
            topology: PlanarMap::default(),
            lights: vec![LightSource {
                id: "key".into(),
                dir: [-0.4, -0.7, 0.6],
                color: [1.0, 0.96, 0.90],
                intensity: 1.0,
            }],
            camera: Camera2D {
                w,
                h,
                horizon_y: h as f32 * 0.55,
            },
        }
    }
}
