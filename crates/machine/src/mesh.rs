//! Shapes: turned parts, extruded parts, tubes, gears and bolts. All are closed, so that a cut through them shows solid metal.

use glam::{Affine3A, Quat, Vec2, Vec3, vec2, vec3};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub p: Vec3,
    pub n: Vec3,
    /// 0 moves with its body, 1 stays with the ground. For pipes and cables that lead away.
    pub flex: f32,
}

#[derive(Clone, Default, Debug)]
pub struct Mesh {
    pub v: Vec<Vertex>,
    pub i: Vec<u32>,
}

impl Mesh {
    pub fn add(&mut self, m: &Mesh) -> &mut Self {
        let o = self.v.len() as u32;
        self.v.extend_from_slice(&m.v);
        self.i.extend(m.i.iter().map(|i| i + o));
        self
    }

    pub fn with(mut self, m: Mesh) -> Self {
        self.add(&m);
        self
    }

    pub fn map(mut self, a: Affine3A) -> Self {
        let n = a.matrix3.inverse().transpose();
        for v in &mut self.v {
            v.p = a.transform_point3(v.p);
            v.n = (n * v.n).normalize_or_zero();
        }
        if a.matrix3.determinant() < 0.0 {
            self.i.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
        }
        self
    }

    pub fn at(self, x: f32, y: f32, z: f32) -> Self {
        self.map(Affine3A::from_translation(vec3(x, y, z)))
    }

    /// The x axis becomes `to`.
    pub fn along(self, to: Vec3) -> Self {
        self.map(Affine3A::from_quat(Quat::from_rotation_arc(Vec3::X, to.normalize())))
    }

    pub fn turn_x(self, a: f32) -> Self {
        self.map(Affine3A::from_rotation_x(a))
    }

    pub fn flex(mut self, f: impl Fn(Vec3) -> f32) -> Self {
        self.v.iter_mut().for_each(|v| v.flex = f(v.p).clamp(0.0, 1.0));
        self
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.i.extend([a, b, c, a, c, d]);
    }

    fn put(&mut self, p: Vec3, n: Vec3) -> u32 {
        self.v.push(Vertex { p, n, flex: 0.0 });
        self.v.len() as u32 - 1
    }

    /// Volume by the divergence theorem: positive when all faces look outwards.
    pub fn volume(&self) -> f32 {
        self.i.as_chunks::<3>().0.iter().map(|t| self.v[t[0] as usize].p.dot(self.v[t[1] as usize].p.cross(self.v[t[2] as usize].p)) / 6.0).sum()
    }

    fn outward(mut self) -> Self {
        if self.volume() < 0.0 {
            self.i.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
        }
        // Normals look to the same side as the faces
        for t in self.i.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| self.v[i as usize].p);
            let n = (b - a).cross(c - a);
            for i in t {
                if self.v[*i as usize].n.dot(n) < 0.0 && n.length_squared() > 1e-16 {
                    self.v[*i as usize].n *= -1.0;
                }
            }
        }
        self
    }
}

/// Turns a closed outline of (x, radius) around the x axis. Corners sharper than 35 degrees stay sharp.
pub fn lathe(outline: &[(f32, f32)], seg: usize) -> Mesh {
    let n = outline.len();
    let p: Vec<Vec2> = outline.iter().map(|(x, r)| vec2(*x, *r)).collect();
    let area: f32 = (0..n).map(|i| p[i].perp_dot(p[(i + 1) % n])).sum();
    let side = |i: usize| {
        let d = (p[(i + 1) % n] - p[i]).normalize_or_zero();
        if area > 0.0 { vec2(d.y, -d.x) } else { vec2(-d.y, d.x) }
    };
    let mut m = Mesh::default();
    for i in 0..n {
        let j = (i + 1) % n;
        if (p[i] - p[j]).length() < 1e-7 || (p[i].y <= 1e-7 && p[j].y <= 1e-7) {
            continue;
        }
        let own = side(i);
        let soft = |other: Vec2| if own.dot(other) > 0.82 { (own + other).normalize() } else { own };
        let (na, nb) = (soft(side((i + n - 1) % n)), soft(side(j)));
        let start = m.v.len() as u32;
        for s in 0..=seg {
            let (sin, cos) = (s as f32 / seg as f32 * TAU).sin_cos();
            for (q, k) in [(p[i], na), (p[j], nb)] {
                m.put(vec3(q.x, q.y * cos, q.y * sin), vec3(k.x, k.y * cos, k.y * sin));
            }
        }
        for s in 0..seg as u32 {
            let a = start + s * 2;
            m.quad(a, a + 1, a + 3, a + 2);
        }
    }
    m.outward()
}

/// A rod along x from `a` to `b` with slightly broken edges
pub fn rod(a: f32, b: f32, r: f32, seg: usize) -> Mesh {
    let e = (r * 0.12).min((b - a).abs() * 0.2);
    lathe(&[(a, 0.0), (a, r - e), (a + e, r), (b - e, r), (b, r - e), (b, 0.0)], seg)
}

pub fn ring(a: f32, b: f32, inner: f32, outer: f32, seg: usize) -> Mesh {
    let e = ((outer - inner) * 0.15).min((b - a) * 0.2);
    lathe(&[(a, inner), (a, outer - e), (a + e, outer), (b - e, outer), (b, outer - e), (b, inner)], seg)
}

pub fn ball(r: f32, seg: usize) -> Mesh {
    let half = seg / 2;
    lathe(&(0..=half).map(|k| PI * k as f32 / half as f32).map(|a| (-r * a.cos(), r * a.sin().max(0.0))).collect::<Vec<_>>(), seg)
}

fn area(p: &[Vec2]) -> f32 {
    (0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum::<f32>() * 0.5
}

/// The outline moved inwards by `by` (outwards for holes that run the other way).
fn inset(p: &[Vec2], by: f32) -> Vec<Vec2> {
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = ((p[i] - p[(i + n - 1) % n]).normalize_or_zero(), (p[(i + 1) % n] - p[i]).normalize_or_zero());
            let (na, nb) = (vec2(-a.y, a.x), vec2(-b.y, b.x));
            let m = (na + nb).normalize_or_zero();
            p[i] + m * by / m.dot(na).max(0.35)
        })
        .collect()
}

/// Pushes an outline in (y, z) along x from `a` to `b`. Holes go through. `bevel` breaks the edges. `twist` turns the far end, for helical gears.
pub fn prism_twisted(outer: &[Vec2], holes: &[Vec<Vec2>], a: f32, b: f32, bevel: f32, twist: f32, layers: usize) -> Mesh {
    let mut loops: Vec<Vec<Vec2>> = vec![outer.to_vec()];
    loops.extend(holes.iter().cloned());
    for (k, l) in loops.iter_mut().enumerate() {
        if (area(l) > 0.0) != (k == 0) {
            l.reverse();
        }
    }
    let mut m = Mesh::default();
    let place = |p: Vec2, x: f32| {
        let (s, c) = (twist * (x - a) / (b - a)).sin_cos();
        vec3(x, p.x * c - p.y * s, p.x * s + p.y * c)
    };
    let small: Vec<Vec<Vec2>> = loops.iter().map(|l| if bevel > 0.0 { inset(l, bevel) } else { l.clone() }).collect();
    // Ends
    let mut flat = Vec::new();
    let mut starts = Vec::new();
    for (k, l) in small.iter().enumerate() {
        if k > 0 {
            starts.push(flat.len() / 2);
        }
        l.iter().for_each(|p| flat.extend([p.x as f64, p.y as f64]));
    }
    let faces = earcutr::earcut(&flat, &starts, 2).unwrap_or_default();
    for (x, n) in [(a, -Vec3::X), (b, Vec3::X)] {
        let o = m.v.len() as u32;
        for p in flat.as_chunks::<2>().0 {
            m.put(place(vec2(p[0] as f32, p[1] as f32), x), n);
        }
        for t in faces.as_chunks::<3>().0 {
            let t = [t[0] as u32 + o, t[1] as u32 + o, t[2] as u32 + o];
            let (p, q, r) = (m.v[t[0] as usize].p, m.v[t[1] as usize].p, m.v[t[2] as usize].p);
            if (q - p).cross(r - p).dot(n) > 0.0 { m.i.extend(t) } else { m.i.extend([t[0], t[2], t[1]]) }
        }
    }
    // Sides
    let mut steps: Vec<(f32, bool)> = (0..=layers).map(|k| (a + bevel + (b - a - 2.0 * bevel) * k as f32 / layers as f32, false)).collect();
    if bevel > 0.0 {
        steps.insert(0, (a, true));
        steps.push((b, true));
    }
    for (l, s) in loops.iter().zip(&small) {
        let n = l.len();
        let normal = |i: usize| {
            let d = (l[(i + 1) % n] - l[i % n]).normalize_or_zero();
            vec2(d.y, -d.x)
        };
        for i in 0..n {
            let own = normal(i);
            let soft = |o: Vec2| if own.dot(o) > 0.82 { (own + o).normalize() } else { own };
            let (na, nb) = (soft(normal(i + n - 1)), soft(normal(i + 1)));
            for w in steps.windows(2) {
                let ((x0, s0), (x1, s1)) = (w[0], w[1]);
                let lean = if s0 {
                    -1.0
                } else if s1 {
                    1.0
                } else {
                    0.0
                };
                let get = |i: usize, x: f32, thin: bool| place(if thin { s[i % n] } else { l[i % n] }, x);
                let nn = |k: Vec2, x: f32| (place(k, x) * vec3(0.0, 1.0, 1.0) + vec3(lean, 0.0, 0.0)).normalize_or_zero();
                let v = [
                    m.put(get(i, x0, s0), nn(na, x0)),
                    m.put(get(i + 1, x0, s0), nn(nb, x0)),
                    m.put(get(i + 1, x1, s1), nn(nb, x1)),
                    m.put(get(i, x1, s1), nn(na, x1)),
                ];
                let f = (m.v[v[1] as usize].p - m.v[v[0] as usize].p).cross(m.v[v[2] as usize].p - m.v[v[0] as usize].p);
                if f.dot(m.v[v[0] as usize].n) >= 0.0 { m.quad(v[0], v[1], v[2], v[3]) } else { m.quad(v[0], v[3], v[2], v[1]) }
            }
        }
    }
    m
}

pub fn prism(outer: &[Vec2], holes: &[Vec<Vec2>], a: f32, b: f32, bevel: f32) -> Mesh {
    prism_twisted(outer, holes, a, b, bevel, 0.0, 1)
}

pub fn circle(r: f32, n: usize) -> Vec<Vec2> {
    circle_at(Vec2::ZERO, r, n)
}

pub fn circle_at(c: Vec2, r: f32, n: usize) -> Vec<Vec2> {
    (0..n).map(|k| c + r * Vec2::from_angle(TAU * k as f32 / n as f32)).collect()
}

/// A rectangle in (y, z) with round corners
pub fn rounded(c: Vec2, size: Vec2, r: f32, n: usize) -> Vec<Vec2> {
    let h = size * 0.5 - r;
    let mut out = Vec::new();
    for (k, s) in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, -1.0)].into_iter().enumerate() {
        for i in 0..=n {
            out.push(c + h * s + r * Vec2::from_angle(PI * 0.5 * (k as f32 + i as f32 / n as f32)));
        }
    }
    out
}

/// A block with broken edges, `size` along x, y and z, around its middle
pub fn block(size: Vec3, r: f32) -> Mesh {
    let b = r.min(size.min_element() * 0.3);
    prism(&rounded(Vec2::ZERO, vec2(size.y, size.z), b.max(1e-4), 3), &[], -size.x * 0.5, size.x * 0.5, b * 0.6)
}

/// A tube along a path, closed at both ends.
pub fn tube(path: &[Vec3], r: impl Fn(f32) -> f32, seg: usize) -> Mesh {
    let n = path.len();
    let ahead = |i: usize| (path[(i + 1).min(n - 1)] - path[i.saturating_sub(1)]).normalize_or_zero();
    let mut up = ahead(0).any_orthonormal_vector();
    let mut m = Mesh::default();
    for i in 0..n {
        let d = ahead(i);
        up = (up - d * up.dot(d)).normalize_or_zero();
        let right = d.cross(up);
        let radius = r(i as f32 / (n - 1) as f32);
        for s in 0..seg {
            let (sin, cos) = (TAU * s as f32 / seg as f32).sin_cos();
            let k = up * cos + right * sin;
            m.put(path[i] + k * radius, k);
        }
        if i > 0 {
            let (a, b) = (((i - 1) * seg) as u32, (i * seg) as u32);
            for s in 0..seg as u32 {
                let t = (s + 1) % seg as u32;
                m.quad(a + s, a + t, b + t, b + s);
            }
        }
    }
    for (i, back) in [(0, true), (n - 1, false)] {
        let normal = ahead(i) * if back { -1.0 } else { 1.0 };
        let c = m.put(path[i], normal);
        let rim: Vec<u32> = (0..seg).map(|s| m.put(m.v[i * seg + s].p, normal)).collect();
        for s in 0..seg {
            let (a, b) = (rim[s], rim[(s + 1) % seg]);
            if back { m.i.extend([c, b, a]) } else { m.i.extend([c, a, b]) }
        }
    }
    m.outward()
}

/// A smooth line through points
pub fn curve(points: &[Vec3], steps: usize) -> Vec<Vec3> {
    let n = points.len();
    let mut out = Vec::new();
    for i in 0..n - 1 {
        let (a, b, c, d) = (points[i.saturating_sub(1)], points[i], points[i + 1], points[(i + 2).min(n - 1)]);
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            out.push(0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t));
        }
    }
    out.push(points[n - 1]);
    out
}

/// Straight lines with round bends, for pipes
pub fn bent(points: &[Vec3], r: f32, steps: usize) -> Vec<Vec3> {
    let mut out = vec![points[0]];
    for w in points.windows(3) {
        let (a, b) = ((w[0] - w[1]).normalize(), (w[2] - w[1]).normalize());
        let r = r.min((w[0] - w[1]).length() * 0.49).min((w[2] - w[1]).length() * 0.49);
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            out.push(w[1] + a * r * (1.0 - t) * (1.0 - t) + b * r * t * t);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

pub fn spring(a: f32, b: f32, r: f32, wire: f32, turns: f32) -> Mesh {
    let n = (turns * 24.0) as usize;
    let path: Vec<Vec3> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            let (s, c) = (TAU * turns * t).sin_cos();
            vec3(a + (b - a) * t, r * c, r * s)
        })
        .collect();
    tube(&path, |_| wire, 8)
}

/// Outline of an involute gear
pub fn teeth(z: u32, module: f32) -> Vec<Vec2> {
    let r = module * z as f32 * 0.5;
    let (tip, root, base) = (r + module, r - 1.25 * module, r * 20f32.to_radians().cos());
    let inv = |a: f32| a.tan() - a;
    let half = PI / (2.0 * z as f32) + inv(20f32.to_radians());
    let mut out = Vec::new();
    for t in 0..z {
        let c = TAU * t as f32 / z as f32;
        let flank: Vec<(f32, f32)> = (0..6)
            .map(|k| {
                let q = base.max(root) + (tip - base.max(root)) * k as f32 / 5.0;
                (q, half - inv((base / q).min(1.0).acos()))
            })
            .collect();
        out.push(root * Vec2::from_angle(c - flank[0].1 * 1.12));
        flank.iter().for_each(|(q, a)| out.push(*q * Vec2::from_angle(c - a)));
        flank.iter().rev().for_each(|(q, a)| out.push(*q * Vec2::from_angle(c + a)));
        out.push(root * Vec2::from_angle(c + flank[0].1 * 1.12));
    }
    out
}

pub fn gear(z: u32, module: f32, width: f32, helix: f32, bore: f32) -> Mesh {
    let r = module * z as f32 * 0.5;
    let mut holes = vec![circle(bore, 48)];
    let web = r - 3.2 * module - bore * 1.7;
    if web > 0.012 {
        let mid = bore * 1.7 + web * 0.5;
        holes.extend((0..6).map(|k| circle_at(mid * Vec2::from_angle(TAU * k as f32 / 6.0), web * 0.38, 24)));
    }
    prism_twisted(&teeth(z, module), &holes, -width * 0.5, width * 0.5, module * 0.12, width * helix.tan() / r, 6)
}

/// Head of a hexagon bolt that looks along +x, its seat at zero. `d` is the size of the thread.
pub fn bolt_head(d: f32) -> Mesh {
    let hex: Vec<Vec2> = (0..6).map(|k| d * 0.92 * Vec2::from_angle(TAU * k as f32 / 6.0)).collect();
    prism(&hex, &[], 0.0, d * 0.64, d * 0.07).with(rod(d * 0.6, d * 0.68, d * 0.72, 20))
}

pub fn nut(d: f32) -> Mesh {
    let hex: Vec<Vec2> = (0..6).map(|k| d * 0.92 * Vec2::from_angle(TAU * k as f32 / 6.0)).collect();
    prism(&hex, &[circle(d * 0.47, 20)], 0.0, d * 0.8, d * 0.07)
}

pub fn washer(d: f32) -> Mesh {
    ring(0.0, d * 0.16, d * 0.53, d * 1.05, 28)
}

/// A shank with thread from `a` to `b`
pub fn thread(a: f32, b: f32, d: f32) -> Mesh {
    let pitch = d * 0.16;
    let n = (((b - a) / pitch) as usize).max(1);
    let mut p = vec![(a, 0.0), (a, d * 0.40)];
    for k in 0..n {
        let x = a + (b - a) * (k as f32 + 0.5) / n as f32;
        p.push((x, d * 0.5));
        p.push((a + (b - a) * (k + 1) as f32 / n as f32, d * 0.42));
    }
    p.push((b, 0.0));
    lathe(&p, 14)
}

/// Cap screw with a socket
pub fn socket_screw(d: f32) -> Mesh {
    let hex: Vec<Vec2> = (0..6).map(|k| d * 0.45 * Vec2::from_angle(TAU * k as f32 / 6.0)).collect();
    prism(&circle(d * 0.78, 24), &[hex], d * 0.3, d, d * 0.05).with(rod(0.0, d * 0.32, d * 0.78, 24))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_closed_and_look_outwards() {
        let all = [
            ("rod", rod(0.0, 1.0, 0.5, 64), PI * 0.25),
            ("ball", ball(0.5, 48), PI / 6.0),
            ("ring", ring(0.0, 1.0, 0.3, 0.5, 64), PI * 0.16),
            ("prism", prism(&circle(0.5, 64), &[circle(0.2, 32)], 0.0, 1.0, 0.0), PI * 0.21),
            ("tube", tube(&[Vec3::ZERO, Vec3::Y * 0.5, Vec3::Y], |_| 0.1, 32), PI * 0.01),
            ("block", block(vec3(1.0, 2.0, 3.0), 0.01), 6.0),
        ];
        for (name, m, want) in all {
            let v = m.volume();
            assert!((v / want - 1.0).abs() < 0.12, "{name}: {v} and not {want}");
            for t in m.i.as_chunks::<3>().0 {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.v[i as usize]);
                let f = (b.p - a.p).cross(c.p - a.p);
                assert!(f.dot(a.n + b.n + c.n) >= -1e-9, "{name}");
            }
        }
        let g = gear(23, 0.004, 0.03, 0.2, 0.012);
        assert!(g.volume() > 0.0);
    }
}
