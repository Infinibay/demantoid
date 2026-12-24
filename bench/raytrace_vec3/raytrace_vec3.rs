// 3D Ray-Sphere Tracer Benchmark (400x400, 8 spheres, 3 reflection bounces)

#[derive(Clone, Copy)]
struct Vec3 {
    x: f64,
    y: f64,
    z: f64,
}

impl Vec3 {
    #[inline]
    fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[inline]
    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    #[inline]
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    #[inline]
    fn mul(self, s: f64) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }

    #[inline]
    fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    #[inline]
    fn norm(self) -> Vec3 {
        let len = self.dot(self).sqrt();
        self.mul(1.0 / len)
    }

    #[inline]
    fn reflect(self, n: Vec3) -> Vec3 {
        let d = 2.0 * self.dot(n);
        self.sub(n.mul(d))
    }
}

#[derive(Clone, Copy)]
struct Sphere {
    center: Vec3,
    radius: f64,
    color: Vec3,
    refl: f64,
}

#[inline]
fn clamp01(v: f64) -> f64 {
    if v < 0.0 {
        0.0
    } else if v > 1.0 {
        1.0
    } else {
        v
    }
}

fn trace(ro: Vec3, rd: Vec3, spheres: &[Sphere], depth: i64) -> Vec3 {
    let mut best_t = 1e30_f64;
    let mut hit: i64 = -1;
    for i in 0..spheres.len() {
        let sp = spheres[i];
        let oc = ro.sub(sp.center);
        let b = oc.dot(rd);
        let c = oc.dot(oc) - sp.radius * sp.radius;
        let disc = b * b - c;
        if disc > 0.0 {
            let sq = disc.sqrt();
            let t = -b - sq;
            if t > 1e-4 && t < best_t {
                best_t = t;
                hit = i as i64;
            }
        }
    }

    if hit < 0 {
        let t = 0.5 * (rd.y + 1.0);
        return Vec3::new(0.2 + 0.3 * t, 0.3 + 0.4 * t, 0.5 + 0.5 * t);
    }

    let sp = spheres[hit as usize];
    let p = ro.add(rd.mul(best_t));
    let n = p.sub(sp.center).norm();
    let light_dir = Vec3::new(0.6, 0.8, -0.5).norm();
    let mut diff = n.dot(light_dir);
    if diff < 0.0 {
        diff = 0.0;
    }

    let mut shadow = 1.0_f64;
    let shadow_ro = p.add(n.mul(1e-4));
    for i in 0..spheres.len() {
        let s2 = spheres[i];
        let oc = shadow_ro.sub(s2.center);
        let b = oc.dot(light_dir);
        let c = oc.dot(oc) - s2.radius * s2.radius;
        let disc = b * b - c;
        if disc > 0.0 {
            let t = -b - disc.sqrt();
            if t > 1e-4 {
                shadow = 0.25;
                break;
            }
        }
    }

    let local = sp.color.mul(0.15 + 0.85 * diff * shadow);
    if depth < 3 && sp.refl > 0.0 {
        let rdir = rd.reflect(n).norm();
        let rcol = trace(shadow_ro, rdir, spheres, depth + 1);
        let rf = sp.refl;
        return local.mul(1.0 - rf).add(rcol.mul(rf));
    }
    local
}

fn main() {
    let spheres = [
        Sphere { center: Vec3::new( 0.0, -1001.0,  0.0), radius: 1000.0, color: Vec3::new(0.6, 0.6, 0.65),  refl: 0.25 },
        Sphere { center: Vec3::new( 0.0,     0.0, -5.0), radius:    1.0, color: Vec3::new(0.9, 0.2, 0.2),   refl: 0.45 },
        Sphere { center: Vec3::new(-2.2,     0.2, -5.8), radius:    1.1, color: Vec3::new(0.2, 0.85, 0.3),  refl: 0.35 },
        Sphere { center: Vec3::new( 2.1,    -0.1, -5.4), radius:    0.9, color: Vec3::new(0.2, 0.35, 0.9),  refl: 0.50 },
        Sphere { center: Vec3::new(-0.9,     1.5, -6.5), radius:    0.7, color: Vec3::new(0.95, 0.8, 0.2),  refl: 0.30 },
        Sphere { center: Vec3::new( 1.2,     1.4, -6.2), radius:   0.65, color: Vec3::new(0.85, 0.3, 0.85), refl: 0.40 },
        Sphere { center: Vec3::new(-1.1,    -0.5, -3.7), radius:   0.45, color: Vec3::new(0.2, 0.85, 0.85), refl: 0.55 },
        Sphere { center: Vec3::new( 0.9,   -0.55, -3.6), radius:   0.42, color: Vec3::new(0.95, 0.55, 0.2), refl: 0.35 },
    ];

    let width: i64 = 400;
    let height: i64 = 400;
    let ro = Vec3::new(0.0, 0.4, 1.2);
    let mut sum_r: i64 = 0;
    let mut sum_g: i64 = 0;
    let mut sum_b: i64 = 0;

    for py in 0..height {
        let v = 1.0 - 2.0 * (py as f64 + 0.5) / (height as f64);
        for px in 0..width {
            let u = 2.0 * (px as f64 + 0.5) / (width as f64) - 1.0;
            let rd = Vec3::new(u, v, -1.6).norm();
            let col = trace(ro, rd, &spheres, 0);
            let r = (clamp01(col.x) * 255.0) as i64;
            let g = (clamp01(col.y) * 255.0) as i64;
            let b = (clamp01(col.z) * 255.0) as i64;
            sum_r += r;
            sum_g += g;
            sum_b += b;
        }
    }

    println!("{} {} {}", sum_r, sum_g, sum_b);
}
