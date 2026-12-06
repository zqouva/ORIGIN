//! The structural representation.
//!
//! A shape is a **generalised cylinder**: a spine (an arc-length parameterised
//! polyline) swept with a left and right half-width per spine vertex. Bending,
//! tapering, asymmetric bulging and flattening are all changes to those two
//! arrays or to the control points, so a ponytail, a tree limb and a coat sleeve
//! are the same operator with different numbers — not three special cases.
//!
//! Structure is a **tree of parts**, each positioned relative to its parent and
//! attached at a fraction of the parent's spine. Nothing here has an absolute
//! coordinate: moving a head moves every hair, bow and hat on it, because their
//! transforms compose through it.
//!
//! This module is deliberately free of colour, line and shading. Those are
//! appearance, and the same structure must be renderable as manga, watercolour or
//! flat vector without rebuilding any of it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::geom::{Rect, Vec2};
use crate::prompt::Category;
use crate::synthesis::geometry::boundaries::Contour;
use crate::synthesis::geometry::curves::Polyline;
use crate::synthesis::geometry::fields::{Grid, ScalarField};
use crate::synthesis::geometry::transforms::Transform;

/// How a part participates in the silhouette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// A closed mass: torso, head, bow lobe, foliage clump.
    Mass,
    /// A stroke with varying width: a hair strand, a stem, a fold.
    Filament,
    /// A mark inside another part: an iris, a seam.
    Detail,
    /// Fills the frame: sky, ground, wall.
    Frame,
}

/// The appearance slot a part fills. Appearance decides what colour that means;
/// structure only records what the part *is* in visual terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColourSlot {
    Skin,
    Hair,
    Cloth,
    Accent,
    Prop,
    Environment,
    Neutral,
    Ink,
}

/// A generalised cylinder in its own local space.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub spine: Polyline,
    /// Left and right half-width at each spine vertex.
    pub half_widths: Vec<[f32; 2]>,
    /// Roundness of the two ends, `0` flat, `1` fully rounded.
    pub cap_start: f32,
    pub cap_end: f32,
}

impl Shape {
    /// Build from spine control points and width keyframes.
    ///
    /// `widths` is sampled at `(fraction of spine, left, right)`. The spine is
    /// splined first, then each vertex takes the interpolated width at its own
    /// arc-length fraction, so widening a shape never stretches its curvature.
    pub fn swept(controls: &[Vec2], widths: &[(f32, f32, f32)], per_seg: usize) -> Shape {
        let spine = Polyline::spline(controls, per_seg.max(2));
        let n = spine.pts.len();
        let half_widths = (0..n)
            .map(|i| {
                let s = if n <= 1 { 0.0 } else { i as f32 / (n - 1) as f32 };
                let (l, r) = sample_width(widths, s);
                [l.max(1e-4), r.max(1e-4)]
            })
            .collect();
        Shape {
            spine,
            half_widths,
            cap_start: 1.0,
            cap_end: 1.0,
        }
    }

    /// A straight tapered limb from `a` to `b`.
    pub fn limb(a: Vec2, b: Vec2, w0: f32, w1: f32) -> Shape {
        let mut s = Shape::swept(
            &[a, Vec2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5), b],
            &[(0.0, w0, w0), (1.0, w1, w1)],
            6,
        );
        s.cap_start = 1.0;
        s.cap_end = 1.0;
        s
    }

    pub fn bbox(&self) -> Rect {
        let mut x0 = f32::MAX;
        let mut y0 = f32::MAX;
        let mut x1 = f32::MIN;
        let mut y1 = f32::MIN;
        for (i, p) in self.spine.pts.iter().enumerate() {
            let w = self.half_widths.get(i).copied().unwrap_or([0.0, 0.0]);
            let r = w[0].max(w[1]);
            x0 = x0.min(p.x - r);
            y0 = y0.min(p.y - r);
            x1 = x1.max(p.x + r);
            y1 = y1.max(p.y + r);
        }
        if x0 > x1 {
            return Rect::new(0.0, 0.0, 0.0, 0.0);
        }
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// Exact signed distance to the swept shape. Negative inside.
    ///
    /// This is a variable-radius capsule: for the nearest point on the spine the
    /// signed width at that arc length is subtracted. It is continuous along the
    /// whole spine, which is what gives a bent limb a single silhouette instead
    /// of a chain of discs.
    pub fn sdf(&self, p: Vec2) -> f32 {
        if self.spine.is_empty() {
            return f32::MAX;
        }
        let (_, s, side) = self.spine.closest(p);
        // Recover the perpendicular distance and width with the same parameter.
        let q = self.spine.at(s);
        let w = self.width_at(s);
        let radius = if side >= 0.0 { w[0] } else { w[1] };
        let d = q.distance(p) - radius;
        // Caps: clip distance along the spine at the ends when flat.
        let along_start = -s * self.spine.length();
        let along_end = (s - 1.0) * self.spine.length();
        let cap = if self.cap_start < 0.999 && along_start > 0.0 {
            along_start
        } else {
            f32::MIN
        };
        let cap2 = if self.cap_end < 0.999 && along_end > 0.0 {
            along_end
        } else {
            f32::MIN
        };
        let ends = cap.max(cap2);
        if ends > 0.0 {
            let perp = (radius * radius - ends * ends).max(0.0).sqrt();
            let d2 = q.distance(p);
            d2.max(perp) - radius
        } else {
            d
        }
    }

    pub fn width_at(&self, s: f32) -> [f32; 2] {
        let n = self.half_widths.len();
        if n == 0 {
            return [0.0, 0.0];
        }
        let f = s.clamp(0.0, 1.0) * (n - 1) as f32;
        let i = f.floor() as usize;
        let j = (i + 1).min(n - 1);
        let t = f - i as f32;
        [
            self.half_widths[i][0] * (1.0 - t) + self.half_widths[j][0] * t,
            self.half_widths[i][1] * (1.0 - t) + self.half_widths[j][1] * t,
        ]
    }

    /// The closed outline: left offset forward, right offset backward, with
    /// semicircular caps. This is what the line layer strokes.
    pub fn outline(&self, samples: usize) -> Contour {
        let n = samples.max(8);
        let mut pts: Vec<Vec2> = Vec::with_capacity(n * 2 + 8);
        // Caps extend past the spine ends, so the spine's own endpoints are
        // strictly inside the outline instead of lying on its boundary.
        let start = self.spine.at(0.0);
        let t0 = self.spine.tangent(0.0);
        let w0 = self.width_at(0.0);
        let cap0 = (w0[0] + w0[1]) * 0.5 * self.cap_start;
        pts.push(Vec2::new(start.x - t0.x * cap0, start.y - t0.y * cap0));
        for i in 0..n {
            let s = i as f32 / (n - 1) as f32;
            let p = self.spine.at(s);
            let nrm = self.spine.normal(s);
            let w = self.width_at(s);
            pts.push(Vec2::new(p.x + nrm.x * w[0], p.y + nrm.y * w[0]));
        }
        let end = self.spine.at(1.0);
        let t1 = self.spine.tangent(1.0);
        let w1 = self.width_at(1.0);
        let cap1 = (w1[0] + w1[1]) * 0.5 * self.cap_end;
        pts.push(Vec2::new(end.x + t1.x * cap1, end.y + t1.y * cap1));
        for i in (0..n).rev() {
            let s = i as f32 / (n - 1) as f32;
            let p = self.spine.at(s);
            let nrm = self.spine.normal(s);
            let w = self.width_at(s);
            pts.push(Vec2::new(p.x - nrm.x * w[1], p.y - nrm.y * w[1]));
        }
        Contour::new(pts)
    }

    /// Move every control point and width through a deformation. Widths are
    /// carried along so a bend never pinches the shape.
    pub fn deformed(&self, f: impl Fn(Vec2, f32) -> (Vec2, f32)) -> Shape {
        let n = self.spine.pts.len();
        let mut pts = Vec::with_capacity(n);
        let mut widths = Vec::with_capacity(n);
        for (i, p) in self.spine.pts.iter().enumerate() {
            let s = if n <= 1 { 0.0 } else { i as f32 / (n - 1) as f32 };
            let (q, wf) = f(*p, s);
            pts.push(q);
            let w = self.half_widths.get(i).copied().unwrap_or([0.01, 0.01]);
            widths.push([(w[0] * wf).max(1e-4), (w[1] * wf).max(1e-4)]);
        }
        Shape {
            spine: Polyline::new(pts),
            half_widths: widths,
            cap_start: self.cap_start,
            cap_end: self.cap_end,
        }
    }
}

pub fn sample_width(widths: &[(f32, f32, f32)], s: f32) -> (f32, f32) {
    if widths.is_empty() {
        return (0.01, 0.01);
    }
    if s <= widths[0].0 {
        return (widths[0].1, widths[0].2);
    }
    for w in widths.windows(2) {
        let (s0, l0, r0) = w[0];
        let (s1, l1, r1) = w[1];
        if s >= s0 && s <= s1 {
            let t = ((s - s0) / (s1 - s0).max(1e-6)).clamp(0.0, 1.0);
            return (l0 + (l1 - l0) * t, r0 + (r1 - r0) * t);
        }
    }
    let last = *widths.last().unwrap();
    (last.1, last.2)
}

/// Where on its parent a part sits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attach {
    /// Fraction of the parent's spine.
    pub at: f32,
    /// Offset in the parent's local units.
    pub offset: Vec2,
    /// Radians added to the parent's tangent at `at`. Zero means "along it".
    pub turn: f32,
    /// Radians added to the parent's own rotation.
    pub rotate: f32,
}

impl Attach {
    pub fn at(at: f32) -> Attach {
        Attach {
            at,
            offset: Vec2::new(0.0, 0.0),
            turn: 0.0,
            rotate: 0.0,
        }
    }

    pub fn with_offset(mut self, x: f32, y: f32) -> Attach {
        self.offset = Vec2::new(x, y);
        self
    }

    pub fn with_turn(mut self, radians: f32) -> Attach {
        self.turn = radians;
        self
    }
}

/// A node in the structure tree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub id: String,
    /// The semantic label this part came from, kept for evaluation and revision.
    pub label: String,
    pub category: Category,
    pub role: Role,
    pub slot: ColourSlot,
    /// Local transform into the parent's space. Ignored for the root.
    pub transform: Transform,
    /// The part's own mass. Composite parts (a hand with fingers) use children.
    pub shape: Option<Shape>,
    /// Negative space cut out of this part's mass.
    pub holes: Vec<Shape>,
    pub attach: Option<Attach>,
    pub children: Vec<Part>,
    /// Paint order among siblings and ancestors.
    pub z: i16,
    /// Free-form material attributes copied from the intent, consumed only by
    /// appearance.
    pub attrs: BTreeMap<String, String>,
    /// The colour word the prompt used for this part, if any.
    pub tint: Option<String>,
}

impl Part {
    pub fn new(id: &str, label: &str, category: Category, role: Role, slot: ColourSlot) -> Part {
        Part {
            id: id.to_string(),
            label: label.to_string(),
            category,
            role,
            slot,
            transform: Transform::identity(),
            shape: None,
            holes: Vec::new(),
            attach: None,
            children: Vec::new(),
            z: 0,
            attrs: BTreeMap::new(),
            tint: None,
        }
    }

    pub fn with_shape(mut self, shape: Shape) -> Part {
        self.shape = Some(shape);
        self
    }

    pub fn at(mut self, attach: Attach) -> Part {
        self.attach = Some(attach);
        self
    }

    pub fn with_z(mut self, z: i16) -> Part {
        self.z = z;
        self
    }

    pub fn child(mut self, child: Part) -> Part {
        self.children.push(child);
        self
    }

    pub fn attr(mut self, key: &str, value: &str) -> Part {
        self.attrs.insert(key.to_string(), value.to_string());
        self
    }

    pub fn find(&self, id: &str) -> Option<&Part> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(id))
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Part> {
        if self.id == id {
            return Some(self);
        }
        for c in self.children.iter_mut() {
            if let Some(p) = c.find_mut(id) {
                return Some(p);
            }
        }
        None
    }

    /// Depth-first walk.
    pub fn walk<'a>(&'a self, out: &mut Vec<&'a Part>) {
        out.push(self);
        for c in &self.children {
            c.walk(out);
        }
    }

    pub fn depth(&self) -> usize {
        1 + self.children.iter().map(|c| c.depth()).max().unwrap_or(0)
    }
}

/// A part flattened into world space, ready for rasterisation.
#[derive(Clone, Debug)]
pub struct Instance {
    pub id: String,
    pub label: String,
    pub category: Category,
    pub role: Role,
    pub slot: ColourSlot,
    pub world: Transform,
    pub shape: Option<Shape>,
    pub holes: Vec<Shape>,
    pub z: i16,
    pub depth: i16,
    pub attrs: BTreeMap<String, String>,
    pub tint: Option<String>,
}

impl Instance {
    /// Signed distance in world units. The local distance is scaled by the mean
    /// world scale so blend radii stay comparable across the hierarchy.
    pub fn sdf(&self, p: Vec2) -> f32 {
        let Some(shape) = &self.shape else {
            return f32::MAX;
        };
        let Some(inv) = self.world.inverse() else {
            return f32::MAX;
        };
        let local = inv.apply(p);
        let d = shape.sdf(local) * self.world.mean_scale();
        let mut d = d;
        for hole in &self.holes {
            d = d.max(-(hole.sdf(local) * self.world.mean_scale()));
        }
        d
    }

    pub fn world_bbox(&self) -> Option<Rect> {
        let shape = self.shape.as_ref()?;
        let local = shape.bbox();
        let corners = [
            Vec2::new(local.x, local.y),
            Vec2::new(local.x + local.w, local.y),
            Vec2::new(local.x, local.y + local.h),
            Vec2::new(local.x + local.w, local.y + local.h),
        ];
        let mut x0 = f32::MAX;
        let mut y0 = f32::MAX;
        let mut x1 = f32::MIN;
        let mut y1 = f32::MIN;
        for c in corners {
            let p = self.world.apply(c);
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

/// The whole construction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Structure {
    pub root: Part,
    pub width: usize,
    pub height: usize,
    pub notes: Vec<String>,
    /// Which morphology grammars produced this structure, and the parameters
    /// they were given. This is the record revision and learning act on.
    pub provenance: BTreeMap<String, String>,
    pub params: BTreeMap<String, f32>,
}

impl Structure {
    pub fn new(width: usize, height: usize) -> Structure {
        Structure {
            root: Part::new("frame", "frame", Category::Environment, Role::Frame, ColourSlot::Neutral),
            width,
            height,
            notes: Vec::new(),
            provenance: BTreeMap::new(),
            params: BTreeMap::new(),
        }
    }

    pub fn find(&self, id: &str) -> Option<&Part> {
        self.root.find(id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Part> {
        self.root.find_mut(id)
    }

    pub fn parts(&self) -> Vec<&Part> {
        let mut v = Vec::new();
        self.root.walk(&mut v);
        v
    }

    /// Flatten to world-space instances, resolving attachment transforms.
    pub fn instances(&self) -> Vec<Instance> {
        let mut out = Vec::new();
        let root_world = Transform::identity();
        for child in &self.root.children {
            flatten(child, root_world, None, 0, &mut out);
        }
        out.sort_by(|a, b| a.z.cmp(&b.z).then_with(|| a.depth.cmp(&b.depth)));
        out
    }

    /// Composite silhouette field at `res` samples per axis.
    ///
    /// Masses are joined with a smooth union of radius `blend`, so a neck does
    /// not pinch to a point where it meets a head; filaments are unioned hard
    /// because a hair strand meeting a skull should not bulge.
    pub fn field(&self, res: usize, blend: f32) -> ScalarField {
        let res = res.max(16);
        let grid = Grid::new(res, res * self.height / self.width.max(1));
        let mut out = ScalarField::new(grid);
        for inst in self.instances() {
            if inst.role == Role::Frame || inst.shape.is_none() {
                continue;
            }
            let part = inst_field(&inst, grid, self.width, self.height);
            if inst.role == Role::Mass {
                out.smooth_union(&part, blend);
            } else {
                out.union(&part);
            }
        }
        out
    }

    /// Field of one part only, at the structure's sampling grid.
    pub fn part_field(&self, id: &str, res: usize) -> Option<ScalarField> {
        let inst = self.instances().into_iter().find(|i| i.id == id)?;
        let grid = Grid::new(res.max(16), res.max(16) * self.height / self.width.max(1));
        Some(inst_field(&inst, grid, self.width, self.height))
    }

    pub fn bbox(&self) -> Option<Rect> {
        let mut acc: Option<Rect> = None;
        for i in self.instances() {
            if let Some(b) = i.world_bbox() {
                acc = Some(match acc {
                    None => b,
                    Some(a) => a.union(b),
                });
            }
        }
        acc
    }
}

fn inst_field(inst: &Instance, grid: Grid, w: usize, h: usize) -> ScalarField {
    let mut f = ScalarField::new(grid);
    let Some(bbox) = inst.world_bbox() else {
        return f;
    };
    let pad = 0.02;
    let bx0 = ((bbox.x - pad) * grid.w as f32).floor().max(0.0) as usize;
    let by0 = ((bbox.y - pad) * grid.h as f32).floor().max(0.0) as usize;
    let bx1 = (((bbox.x + bbox.w + pad) * grid.w as f32).ceil() as usize).min(grid.w - 1);
    let by1 = (((bbox.y + bbox.h + pad) * grid.h as f32).ceil() as usize).min(grid.h - 1);
    for j in by0..=by1 {
        for i in bx0..=bx1 {
            let p = Vec2::new(i as f32 / (grid.w - 1) as f32, j as f32 / (grid.h - 1) as f32);
            let d = inst.sdf(p);
            f.set(i, j, d);
        }
    }
    let _ = (w, h);
    f
}

fn flatten(
    part: &Part,
    parent_world: Transform,
    parent_shape: Option<&Shape>,
    depth: i16,
    out: &mut Vec<Instance>,
) {
    // An attachment is resolved against the parent's *current* spine, so a part
    // never stores an absolute position that can go stale when its parent is
    // resized, bent or re-solved.
    let world = match (&part.attach, parent_shape) {
        // The part's own transform (its size, its tilt) applies inside the
        // attachment frame; dropping it would make `hair.length` a no-op.
        (Some(a), Some(ps)) => part
            .transform
            .then(super::hierarchy::anchor_frame(ps, a))
            .then(parent_world),
        _ => part.transform.then(parent_world),
    };
    if part.shape.is_some() {
        out.push(Instance {
            id: part.id.clone(),
            label: part.label.clone(),
            category: part.category,
            role: part.role,
            slot: part.slot,
            world,
            shape: part.shape.clone(),
            holes: part.holes.clone(),
            z: part.z,
            depth,
            attrs: part.attrs.clone(),
            tint: part.tint.clone(),
        });
    }
    for c in &part.children {
        flatten(c, world, part.shape.as_ref(), depth + 1, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capsule_is_solid_at_its_middle_and_empty_outside() {
        let s = Shape::limb(Vec2::new(0.2, 0.5), Vec2::new(0.8, 0.5), 0.05, 0.05);
        assert!(s.sdf(Vec2::new(0.5, 0.5)) < 0.0);
        assert!(s.sdf(Vec2::new(0.5, 0.65)) > 0.0);
        assert!(s.sdf(Vec2::new(0.5, 0.52)) < 0.0);
    }

    #[test]
    fn a_taper_changes_width_along_the_spine() {
        let s = Shape::swept(
            &[Vec2::new(0.2, 0.5), Vec2::new(0.8, 0.5)],
            &[(0.0, 0.10, 0.10), (1.0, 0.02, 0.02)],
            8,
        );
        assert!(s.sdf(Vec2::new(0.25, 0.57)) < 0.0, "wide end should be solid");
        assert!(s.sdf(Vec2::new(0.75, 0.57)) > 0.0, "narrow end should be empty");
    }

    #[test]
    fn asymmetric_widths_shift_the_centreline() {
        let s = Shape::swept(
            &[Vec2::new(0.2, 0.5), Vec2::new(0.8, 0.5)],
            &[(0.0, 0.12, 0.02), (1.0, 0.12, 0.02)],
            8,
        );
        // Positive side is `+normal` = `(-t.y, t.x)`, which is *down* on screen
        // for a left-to-right spine. The wide side reaches further that way.
        assert!(s.sdf(Vec2::new(0.5, 0.5 + 0.09)) < 0.0);
        assert!(s.sdf(Vec2::new(0.5, 0.5 - 0.05)) > 0.0);
    }

    #[test]
    fn children_inherit_the_parent_transform() {
        let mut root = Structure::new(100, 100);
        let arm = Part::new("arm", "arm", Category::Body, Role::Mass, ColourSlot::Skin)
            .with_shape(Shape::limb(Vec2::new(0.0, 0.0), Vec2::new(0.2, 0.0), 0.03, 0.03))
            .with_z(2);
        let mut torso = Part::new("torso", "torso", Category::Body, Role::Mass, ColourSlot::Cloth)
            .with_shape(Shape::limb(Vec2::new(0.5, 0.4), Vec2::new(0.5, 0.8), 0.08, 0.06));
        torso.transform = Transform::translate(0.1, 0.0);
        torso.children.push(arm);
        root.root.children.push(torso);
        let inst = root.instances();
        let arm_inst = inst.iter().find(|i| i.id == "arm").unwrap();
        // The arm's local origin is at (0,0); its world origin follows the torso.
        let origin = arm_inst.world.apply(Vec2::new(0.0, 0.0));
        assert!((origin.x - 0.1).abs() < 1e-5, "origin {origin:?}");
    }

    #[test]
    fn a_hole_removes_mass_from_one_part_only() {
        let mut root = Structure::new(100, 100);
        let mut handle = Part::new("handle", "handle", Category::Accessory, Role::Mass, ColourSlot::Accent)
            .with_shape(Shape::limb(Vec2::new(0.35, 0.35), Vec2::new(0.65, 0.65), 0.08, 0.08));
        handle.holes.push(Shape::limb(
            Vec2::new(0.4, 0.4),
            Vec2::new(0.6, 0.6),
            0.03,
            0.03,
        ));
        root.root.children.push(handle);
        let inst = root.instances();
        let p = Vec2::new(0.5, 0.5);
        assert!(inst[0].sdf(p) > 0.0, "the hole must be empty");
        assert!(inst[0].sdf(Vec2::new(0.5, 0.57)) < 0.0);
    }

    #[test]
    fn the_composite_field_covers_every_mass() {
        let mut root = Structure::new(200, 200);
        for (i, x) in [0.3f32, 0.5, 0.7].iter().enumerate() {
            root.root.children.push(
                Part::new(&format!("p{i}"), "mass", Category::Body, Role::Mass, ColourSlot::Skin)
                    .with_shape(Shape::limb(
                        Vec2::new(*x, 0.4),
                        Vec2::new(*x, 0.7),
                        0.05,
                        0.04,
                    ))
                    .with_z(i as i16),
            );
        }
        let f = root.field(64, 0.02);
        assert!(f.coverage() > 0.02);
        let bbox = f.bbox().unwrap();
        assert!(bbox.w > 0.35 && bbox.w < 0.55, "bbox {:?}", bbox);
    }
}
