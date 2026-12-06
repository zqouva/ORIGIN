//! Curves, paths and transforms in **pixel space**.
//!
//! Everything downstream of this module draws with cubics. A silhouette is a
//! closed path; a hair lock is a tapered ribbon along an open path; a window is a
//! rectangle. The rasteriser rasterises the path, so the accuracy of a contour is
//! the accuracy of the cubic that defines it — there is no primitive underneath.
//!
//! This is deliberately *not* a field. A signed-distance field can only express
//! the boundary of a union of solids, which is why a field-first renderer can
//! only ever produce blobs. A cubic path can express a jawline, a hem, a lock of
//! hair that narrows to a point, and the negative space between an arm and a rib
//! cage, without any of them being expressible as an offset of a primitive.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

impl Pt {
    pub const fn new(x: f32, y: f32) -> Pt {
        Pt { x, y }
    }

    pub fn polar(r: f32, angle: f32) -> Pt {
        Pt::new(r * angle.cos(), r * angle.sin())
    }

    pub fn add(self, o: Pt) -> Pt {
        Pt::new(self.x + o.x, self.y + o.y)
    }

    pub fn sub(self, o: Pt) -> Pt {
        Pt::new(self.x - o.x, self.y - o.y)
    }

    pub fn mul(self, s: f32) -> Pt {
        Pt::new(self.x * s, self.y * s)
    }

    pub fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn unit(self) -> Pt {
        let l = self.len();
        if l < 1e-6 {
            Pt::new(0.0, 0.0)
        } else {
            self.mul(1.0 / l)
        }
    }

    pub fn perp(self) -> Pt {
        Pt::new(-self.y, self.x)
    }

    pub fn dot(self, o: Pt) -> f32 {
        self.x * o.x + self.y * o.y
    }

    /// Rotate clockwise in screen coordinates (y down) by `radians`.
    pub fn rot(self, radians: f32) -> Pt {
        let (s, c) = radians.sin_cos();
        Pt::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }

    pub fn lerp(self, o: Pt, t: f32) -> Pt {
        Pt::new(self.x + (o.x - self.x) * t, self.y + (o.y - self.y) * t)
    }

    pub fn dist(self, o: Pt) -> f32 {
        self.sub(o).len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Bounds {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Bounds {
    pub fn empty() -> Bounds {
        Bounds {
            x0: f32::INFINITY,
            y0: f32::INFINITY,
            x1: f32::NEG_INFINITY,
            y1: f32::NEG_INFINITY,
        }
    }

    pub fn around(p: Pt) -> Bounds {
        Bounds {
            x0: p.x,
            y0: p.y,
            x1: p.x,
            y1: p.y,
        }
    }

    pub fn is_empty(self) -> bool {
        self.x1 < self.x0 || self.y1 < self.y0
    }

    pub fn w(self) -> f32 {
        (self.x1 - self.x0).max(0.0)
    }

    pub fn h(self) -> f32 {
        (self.y1 - self.y0).max(0.0)
    }

    pub fn area(self) -> f32 {
        self.w() * self.h()
    }

    pub fn center(self) -> Pt {
        Pt::new((self.x0 + self.x1) * 0.5, (self.y0 + self.y1) * 0.5)
    }

    pub fn union(self, o: Bounds) -> Bounds {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        Bounds {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    pub fn with(self, p: Pt) -> Bounds {
        self.union(Bounds::around(p))
    }

    pub fn expanded(self, d: f32) -> Bounds {
        Bounds {
            x0: self.x0 - d,
            y0: self.y0 - d,
            x1: self.x1 + d,
            y1: self.y1 + d,
        }
    }

    pub fn contains(self, p: Pt) -> bool {
        p.x >= self.x0 && p.x <= self.x1 && p.y >= self.y0 && p.y <= self.y1
    }

    pub fn overlap(self, o: Bounds) -> f32 {
        let w = (self.x1.min(o.x1) - self.x0.max(o.x0)).max(0.0);
        let h = (self.y1.min(o.y1) - self.y0.max(o.y0)).max(0.0);
        w * h
    }
}

/// A 2-D affine transform: `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
///
/// Construction works in a local frame (a head at the origin, a building one
/// unit wide) and places it with one of these. That is how a ponytail can be
/// authored once and attached to any head.
#[derive(Clone, Copy, Debug)]
pub struct Affine {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn translate(dx: f32, dy: f32) -> Affine {
        Affine {
            e: dx,
            f: dy,
            ..Affine::IDENTITY
        }
    }

    pub fn scale(sx: f32, sy: f32) -> Affine {
        Affine {
            a: sx,
            d: sy,
            ..Affine::IDENTITY
        }
    }

    pub fn rotate(radians: f32) -> Affine {
        let (s, c) = radians.sin_cos();
        Affine {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }

    /// A rotation around a local origin point.
    pub fn about(origin: Pt, radians: f32) -> Affine {
        Affine::translate(-origin.x, -origin.y)
            .then(Affine::rotate(radians))
            .then(Affine::translate(origin.x, origin.y))
    }

    /// Apply `self` first, then `o`.
    pub fn then(self, o: Affine) -> Affine {
        Affine {
            a: o.a * self.a + o.c * self.b,
            b: o.b * self.a + o.d * self.b,
            c: o.a * self.c + o.c * self.d,
            d: o.b * self.c + o.d * self.d,
            e: o.a * self.e + o.c * self.f + o.e,
            f: o.b * self.e + o.d * self.f + o.f,
        }
    }

    pub fn apply(self, p: Pt) -> Pt {
        Pt::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    pub fn scale_of(self) -> f32 {
        (self.a.abs() + self.d.abs()) * 0.5
    }
}

#[derive(Clone, Debug)]
pub enum Seg {
    Line(Pt),
    Cubic(Pt, Pt, Pt),
}

impl Seg {
    pub fn end(&self) -> Pt {
        match self {
            Seg::Line(p) => *p,
            Seg::Cubic(_, _, p) => *p,
        }
    }

    pub fn transform(&self, m: Affine) -> Seg {
        match self {
            Seg::Line(p) => Seg::Line(m.apply(*p)),
            Seg::Cubic(a, b, c) => Seg::Cubic(m.apply(*a), m.apply(*b), m.apply(*c)),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Sub {
    pub start: Pt,
    pub segs: Vec<Seg>,
    pub closed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Path {
    pub subs: Vec<Sub>,
}

impl Path {
    pub fn new() -> Path {
        Path { subs: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.subs.is_empty()
    }

    pub fn move_to(&mut self, p: Pt) -> &mut Sub {
        self.subs.push(Sub {
            start: p,
            segs: Vec::new(),
            closed: false,
        });
        self.subs.last_mut().unwrap()
    }

    pub fn line_to(&mut self, p: Pt) {
        if let Some(s) = self.subs.last_mut() {
            s.segs.push(Seg::Line(p));
        }
    }

    pub fn curve_to(&mut self, c1: Pt, c2: Pt, p: Pt) {
        if let Some(s) = self.subs.last_mut() {
            s.segs.push(Seg::Cubic(c1, c2, p));
        }
    }

    pub fn close(&mut self) {
        if let Some(s) = self.subs.last_mut() {
            s.closed = true;
        }
    }

    pub fn poly(points: &[Pt], closed: bool) -> Path {
        let mut p = Path::new();
        if points.is_empty() {
            return p;
        }
        p.move_to(points[0]);
        for q in &points[1..] {
            p.line_to(*q);
        }
        if closed {
            p.close();
        }
        p
    }

    /// A smooth path through the supplied points, using Catmull-Rom control
    /// points. Every silhouette in the engine is built this way: landmarks in,
    /// continuous contour out.
    pub fn smooth(points: &[Pt], closed: bool, tension: f32) -> Path {
        let n = points.len();
        let mut p = Path::new();
        if n < 2 {
            if n == 1 {
                p.move_to(points[0]);
            }
            return p;
        }
        let at = |i: isize| -> Pt {
            if closed {
                let n = n as isize;
                points[(((i % n) + n) % n) as usize]
            } else {
                points[i.clamp(0, n as isize - 1) as usize]
            }
        };
        p.move_to(points[0]);
        let segs = if closed { n } else { n - 1 };
        for i in 0..segs as isize {
            let p0 = at(i - 1);
            let p1 = at(i);
            let p2 = at(i + 1);
            let p3 = at(i + 2);
            let c1 = p1.add(p2.sub(p0).mul(tension / 6.0));
            let c2 = p2.sub(p3.sub(p1).mul(tension / 6.0));
            p.curve_to(c1, c2, p2);
        }
        if closed {
            p.close();
        }
        p
    }

    pub fn ellipse(center: Pt, rx: f32, ry: f32) -> Path {
        let k = 0.552_284_8;
        let mut p = Path::new();
        p.move_to(Pt::new(center.x + rx, center.y));
        p.curve_to(
            Pt::new(center.x + rx, center.y + ry * k),
            Pt::new(center.x + rx * k, center.y + ry),
            Pt::new(center.x, center.y + ry),
        );
        p.curve_to(
            Pt::new(center.x - rx * k, center.y + ry),
            Pt::new(center.x - rx, center.y + ry * k),
            Pt::new(center.x - rx, center.y),
        );
        p.curve_to(
            Pt::new(center.x - rx, center.y - ry * k),
            Pt::new(center.x - rx * k, center.y - ry),
            Pt::new(center.x, center.y - ry),
        );
        p.curve_to(
            Pt::new(center.x + rx * k, center.y - ry),
            Pt::new(center.x + rx, center.y - ry * k),
            Pt::new(center.x + rx, center.y),
        );
        p.close();
        p
    }

    pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Path {
        Path::poly(
            &[
                Pt::new(x, y),
                Pt::new(x + w, y),
                Pt::new(x + w, y + h),
                Pt::new(x, y + h),
            ],
            true,
        )
    }

    pub fn transform(&self, m: Affine) -> Path {
        Path {
            subs: self
                .subs
                .iter()
                .map(|s| Sub {
                    start: m.apply(s.start),
                    segs: s.segs.iter().map(|g| g.transform(m)).collect(),
                    closed: s.closed,
                })
                .collect(),
        }
    }

    pub fn translated(&self, dx: f32, dy: f32) -> Path {
        self.transform(Affine::translate(dx, dy))
    }

    fn flatten_sub(&self, s: &Sub, out: &mut Vec<Pt>) {
        out.push(s.start);
        let mut from = s.start;
        for seg in &s.segs {
            match seg {
                Seg::Line(p) => out.push(*p),
                Seg::Cubic(c1, c2, p) => {
                    let est = from.dist(*c1) + c1.dist(*c2) + c2.dist(*p);
                    let steps = ((est / 2.0).ceil() as usize).clamp(6, 48);
                    for i in 1..=steps {
                        let t = i as f32 / steps as f32;
                        let u = 1.0 - t;
                        let x = from.x * u * u * u
                            + c1.x * 3.0 * u * u * t
                            + c2.x * 3.0 * u * t * t
                            + p.x * t * t * t;
                        let y = from.y * u * u * u
                            + c1.y * 3.0 * u * u * t
                            + c2.y * 3.0 * u * t * t
                            + p.y * t * t * t;
                        out.push(Pt::new(x, y));
                    }
                }
            }
            from = seg.end();
        }
        if s.closed && from.dist(s.start) > 1e-4 {
            out.push(s.start);
        }
    }

    /// Closed polylines, one per subpath; a closed subpath repeats its first
    /// point at the end so the fill rule can walk it as a cycle.
    pub fn polylines(&self) -> Vec<Vec<Pt>> {
        let mut v = Vec::with_capacity(self.subs.len());
        for s in &self.subs {
            let mut pts = Vec::new();
            self.flatten_sub(s, &mut pts);
            v.push(pts);
        }
        v
    }

    pub fn bounds(&self) -> Bounds {
        let mut b = Bounds::empty();
        for line in self.polylines() {
            for p in line {
                b = b.with(p);
            }
        }
        b
    }

    /// Signed area of the largest subpath (positive is clockwise on screen).
    pub fn area(&self) -> f32 {
        let mut total = 0.0;
        for line in self.polylines() {
            if line.len() < 3 {
                continue;
            }
            let mut a = 0.0;
            for i in 0..line.len() - 1 {
                a += line[i].x * line[i + 1].y - line[i + 1].x * line[i].y;
            }
            total += a * 0.5;
        }
        total
    }

    /// Non-zero winding test against every subpath.
    pub fn contains(&self, p: Pt) -> bool {
        let mut winding = 0i32;
        for line in self.polylines() {
            for i in 0..line.len().saturating_sub(1) {
                let a = line[i];
                let b = line[i + 1];
                if a.y <= p.y {
                    if b.y > p.y && (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y) > 0.0 {
                        winding += 1;
                    }
                } else if b.y <= p.y
                    && (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y) < 0.0
                {
                    winding -= 1;
                }
            }
        }
        winding != 0
    }

    pub fn distance(&self, p: Pt) -> f32 {
        let mut best = f32::INFINITY;
        for line in self.polylines() {
            for i in 0..line.len().saturating_sub(1) {
                best = best.min(seg_distance(p, line[i], line[i + 1]));
            }
        }
        best
    }

    /// A ribbon of constant width around the path. With non-zero winding this
    /// fills as a ring for a closed path and as a stroke for an open one.
    pub fn stroke(&self, width: f32) -> Path {
        self.tapered(width, width)
    }

    /// A ribbon that narrows from `w0` at the start to `w1` at the end. Hair
    /// locks, branches and rain streaks are all this function.
    pub fn tapered(&self, w0: f32, w1: f32) -> Path {
        let mut out = Path::new();
        for line in self.polylines() {
            if line.len() < 2 {
                continue;
            }
            let n = line.len();
            let mut left = Vec::with_capacity(n);
            let mut right = Vec::with_capacity(n);
            for i in 0..n {
                let prev = line[i.saturating_sub(1)];
                let next = line[(i + 1).min(n - 1)];
                let tangent = next.sub(prev).unit();
                let normal = tangent.perp();
                let t = i as f32 / (n - 1) as f32;
                let w = w0 + (w1 - w0) * t;
                left.push(line[i].add(normal.mul(w * 0.5)));
                right.push(line[i].sub(normal.mul(w * 0.5)));
            }
            let mut poly = left;
            poly.extend(right.into_iter().rev());
            out.subs.push(Sub {
                start: poly[0],
                segs: poly[1..].iter().map(|p| Seg::Line(*p)).collect(),
                closed: true,
            });
        }
        out
    }

    /// Approximate parallel offset by `d` along the outward normal.
    pub fn offset(&self, d: f32) -> Path {
        let mut out = Path::new();
        for line in self.polylines() {
            if line.len() < 2 {
                continue;
            }
            let n = line.len();
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let prev = line[i.saturating_sub(1)];
                let next = line[(i + 1).min(n - 1)];
                let tangent = next.sub(prev).unit();
                pts.push(line[i].add(tangent.perp().mul(d)));
            }
            out.subs.push(Sub {
                start: pts[0],
                segs: pts[1..].iter().map(|p| Seg::Line(*p)).collect(),
                closed: true,
            });
        }
        out
    }
}

fn seg_distance(p: Pt, a: Pt, b: Pt) -> f32 {
    let ab = b.sub(a);
    let l2 = ab.dot(ab);
    if l2 < 1e-9 {
        return p.dist(a);
    }
    let t = (p.sub(a).dot(ab) / l2).clamp(0.0, 1.0);
    p.dist(a.add(ab.mul(t)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_smooth_path_contains_its_own_interior() {
        let p = Path::smooth(
            &[
                Pt::new(10.0, 0.0),
                Pt::new(20.0, 10.0),
                Pt::new(10.0, 20.0),
                Pt::new(0.0, 10.0),
            ],
            true,
            1.0,
        );
        assert!(p.contains(Pt::new(10.0, 10.0)));
        assert!(!p.contains(Pt::new(30.0, 10.0)));
    }

    #[test]
    fn the_smooth_path_passes_through_every_landmark() {
        let pts = [
            Pt::new(0.0, 0.0),
            Pt::new(40.0, 8.0),
            Pt::new(30.0, 60.0),
            Pt::new(-6.0, 30.0),
        ];
        let p = Path::smooth(&pts, true, 1.0);
        let line = &p.polylines()[0];
        for want in pts {
            let best = line
                .iter()
                .map(|q| q.dist(want))
                .fold(f32::INFINITY, f32::min);
            assert!(best < 0.5, "landmark {want:?} missed by {best}");
        }
    }

    #[test]
    fn a_ribbon_is_wider_than_the_path_it_follows() {
        let spine = Path::poly(&[Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)], false);
        let ribbon = spine.tapered(10.0, 2.0);
        let b = ribbon.bounds();
        assert!((b.h() - 10.0).abs() < 1.5, "height {:?}", b);
        assert!(ribbon.area().abs() > 300.0);
    }

    #[test]
    fn an_affine_composition_applies_left_to_right() {
        let m = Affine::translate(10.0, 0.0).then(Affine::scale(2.0, 2.0));
        let p = m.apply(Pt::new(1.0, 1.0));
        assert_eq!(p, Pt::new(22.0, 2.0));
    }

    #[test]
    fn offset_moves_a_line_sideways_not_along_it() {
        let line = Path::poly(&[Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)], false);
        let b = line.offset(5.0).bounds();
        assert!((b.y0 - 5.0).abs() < 0.01 && (b.y1 - 5.0).abs() < 0.01);
    }
}
