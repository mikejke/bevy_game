//! Lightweight damped spring net: 7 rows x 14 strands of knots.
use super::*;

const ROWS: usize = RADII.len();
const KNOTS: usize = ROWS * NET_STRANDS;
const MAX_DT: f32 = 0.25;
const MAX_STEP: f32 = 1.0 / 90.0;
/// Spring pull toward the scored pose.
const STIFF: f32 = 320.0;
const DAMP: f32 = 8.0;
/// Coupling of ring and diagonal neighbours to the offset.
const COUPLE: f32 = 400.0;
const ITERS: usize = 2;
const HEAD_RADIUS: f32 = 0.39;
const REST_EPS: f32 = 5e-4;
const VEL_EPS: f32 = 8e-3;

#[derive(Clone, Copy, Default)]
struct Knot {
    p: Vec3,
    v: Vec3,
}

pub(super) struct Cloth {
    knots: [Knot; KNOTS],
    rest: [Vec3; KNOTS],
    active: bool,
}

impl Default for Cloth {
    fn default() -> Self {
        let rest = std::array::from_fn(|i| {
            let (row, col) = (i / NET_STRANDS, i % NET_STRANDS);
            let angle = TAU * (col as f32 + 0.5 * (row % 2) as f32) / NET_STRANDS as f32;
            let (sin, cos) = angle.sin_cos();
            Vec3::new(
                RADII[row] * cos,
                -NET_DROP * row as f32 / (ROWS - 1) as f32,
                RADII[row] * sin,
            )
        });
        let mut cloth = Self {
            knots: [Knot::default(); KNOTS],
            rest,
            active: false,
        };
        cloth.reset();
        cloth
    }
}

impl Cloth {
    pub(super) fn offset(&self, row: usize, col: usize) -> Vec3 {
        let i = row * NET_STRANDS + col;
        self.knots[i].p - self.rest[i]
    }

    /// Advances the net; true only when the mesh needs refreshing.
    pub(super) fn step(&mut self, dt: f32, head: Vec3, ball: Vec3, stretch: f32) -> bool {
        if dt <= 0. || dt.is_nan() {
            return false;
        }
        let stretch = if stretch.is_finite() { stretch } else { 0. };
        if !self.active && stretch.abs() < 1e-3 && !self.touched(head, ball) {
            return false;
        }
        let mut remaining = dt.min(MAX_DT);
        while remaining > 0. {
            let h = remaining.min(MAX_STEP);
            remaining -= h;
            self.integrate(h, head, ball, stretch);
        }
        let settled = self.settled(head, ball);
        if settled {
            self.reset();
        }
        self.active = !settled;
        true
    }

    /// Whether a sphere center is inside the margin around the rest net.
    fn touched(&self, head: Vec3, ball: Vec3) -> bool {
        let near = |c: Vec3, r: f32| {
            (NET_STRANDS..KNOTS).any(|i| (self.rest[i] - c).length_squared() < r * r)
        };
        near(head, HEAD_RADIUS) || near(ball, crate::ball::RADIUS)
    }

    fn settled(&self, head: Vec3, ball: Vec3) -> bool {
        (NET_STRANDS..KNOTS).all(|i| {
            let k = &self.knots[i];
            (k.p - self.rest[i]).length_squared() < REST_EPS * REST_EPS
                && k.v.length_squared() < VEL_EPS * VEL_EPS
        }) && !self.overlaps(head, ball)
    }

    /// Whether a sphere still overlaps a knot (so the net stays awake).
    fn overlaps(&self, head: Vec3, ball: Vec3) -> bool {
        let hit = |c: Vec3, r: f32| {
            (NET_STRANDS..KNOTS).any(|i| (self.knots[i].p - c).length_squared() < r * r)
        };
        hit(head, HEAD_RADIUS) || hit(ball, crate::ball::RADIUS)
    }

    fn reset(&mut self) {
        for (k, r) in self.knots.iter_mut().zip(&self.rest) {
            *k = Knot {
                p: *r,
                v: Vec3::ZERO,
            };
        }
    }

    /// Scored pose: rest point with depth stretch and a twist about Y.
    fn target(r: Vec3, stretch: f32) -> Vec3 {
        let (s, c) = (0.14 * stretch).sin_cos();
        Vec3::new(
            r.x * c - r.z * s,
            r.y * (1.0 + 0.42 * stretch),
            r.x * s + r.z * c,
        )
    }

    /// Up to six neighbours of knot `i`: two on its row, up to two on the
    /// diagonal lattice above and below. Sentinels are `usize::MAX`.
    fn neighbors(i: usize) -> [usize; 6] {
        let (row, col) = (i / NET_STRANDS, i % NET_STRANDS);
        let mut n = [usize::MAX; 6];
        n[0] = row * NET_STRANDS + (col + NET_STRANDS - 1) % NET_STRANDS;
        n[1] = row * NET_STRANDS + (col + 1) % NET_STRANDS;
        let shift = row % 2;
        let mut k = 2;
        for r in [row.checked_sub(1), row.checked_add(1).filter(|&r| r < ROWS)] {
            let Some(r) = r else { continue };
            for c in [
                (col + shift + NET_STRANDS - 1) % NET_STRANDS,
                (col + shift) % NET_STRANDS,
            ] {
                n[k] = r * NET_STRANDS + c;
                k += 1;
            }
        }
        n
    }

    fn integrate(&mut self, h: f32, head: Vec3, ball: Vec3, stretch: f32) {
        let spheres = [(head, HEAD_RADIUS), (ball, crate::ball::RADIUS)];
        // Spring toward the scored pose, on offsets from rest: at zero stretch
        // the target offset is zero, so rest is an exact equilibrium.
        for (k, r) in self.knots.iter_mut().zip(&self.rest).skip(NET_STRANDS) {
            let force = Self::target(*r, stretch) - k.p;
            k.v += (STIFF * force - DAMP * k.v) * h;
        }
        // Couple ring and diagonal neighbours by their offsets.
        let offsets: [Vec3; KNOTS] = std::array::from_fn(|i| self.knots[i].p - self.rest[i]);
        for i in NET_STRANDS..KNOTS {
            let mut acc = Vec3::ZERO;
            for j in Self::neighbors(i) {
                if j != usize::MAX {
                    acc += (offsets[j] - offsets[i]) * COUPLE;
                }
            }
            self.knots[i].v += acc * h;
        }
        for k in &mut self.knots[NET_STRANDS..] {
            k.p += k.v * h;
        }
        // Sphere contacts: push knots out radially, cancelling inward motion.
        for _ in 0..ITERS {
            for k in &mut self.knots[NET_STRANDS..] {
                for (c, r) in spheres {
                    let d = k.p - c;
                    let dist2 = d.length_squared();
                    if dist2 >= r * r {
                        continue;
                    }
                    let dist = dist2.sqrt();
                    let n = if dist > 1e-6 { d / dist } else { Vec3::Y };
                    k.p = c + n * r;
                    let vn = k.v.dot(n);
                    if vn < 0. {
                        k.v -= n * vn;
                    }
                }
                k.p.y = k.p.y.min(0.);
            }
        }
    }
}
