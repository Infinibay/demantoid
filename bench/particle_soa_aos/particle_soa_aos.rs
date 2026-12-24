// Particle AoS Simulation Benchmark (100,000 particles x 200 ticks)

struct Particle {
    x: f64,
    y: f64,
    z: f64,
    vx: f64,
    vy: f64,
    vz: f64,
    mass: f64,
    drag: f64,
    #[allow(dead_code)]
    id: i64,
    flags: i64,
}

impl Particle {
    #[inline]
    fn apply_drag(&mut self, dt: f64) {
        let factor = 1.0 - self.drag * dt;
        self.vx *= factor;
        self.vy *= factor;
        self.vz *= factor;
    }

    #[inline]
    fn step(&mut self, dt: f64) {
        let g = if (self.flags & 1) != 0 { -9.81 } else { -4.905 };
        let inv_m = 1.0 / self.mass;
        self.vy += g * dt;
        self.vx += 0.15 * inv_m * dt;
        self.vz -= 0.08 * inv_m * dt;
        self.x += self.vx * dt;
        self.y += self.vy * dt;
        self.z += self.vz * dt;
        if self.y < -50.0 {
            self.y = -50.0;
            self.vy = -self.vy * 0.75;
        }
        if self.x > 100.0 {
            self.x = 100.0;
            self.vx = -self.vx * 0.8;
        } else if self.x < -100.0 {
            self.x = -100.0;
            self.vx = -self.vx * 0.8;
        }
    }
}

fn main() {
    let n: usize = 100_000;
    let ticks: usize = 200;
    let dt: f64 = 0.016;

    let mut particles = Vec::with_capacity(n);
    let mut seed: u64 = 0x9e3779b97f4a7c15;
    for i in 0..n {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let r1 = ((seed >> 33) & 0xFFFF) as f64 / 65536.0;
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let r2 = ((seed >> 33) & 0xFFFF) as f64 / 65536.0;
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let r3 = ((seed >> 33) & 0xFFFF) as f64 / 65536.0;

        particles.push(Particle {
            x: (r1 - 0.5) * 80.0,
            y: r2 * 40.0,
            z: (r3 - 0.5) * 80.0,
            vx: (r2 - 0.5) * 20.0,
            vy: (r3 - 0.2) * 15.0,
            vz: (r1 - 0.5) * 20.0,
            mass: 0.5 + r1 * 4.5,
            drag: 0.05 + r2 * 0.15,
            id: i as i64,
            flags: (i as i64) & 3,
        });
    }

    for _ in 0..ticks {
        for p in particles.iter_mut() {
            p.apply_drag(dt);
            p.step(dt);
        }
    }

    let mut checksum: i64 = 0;
    for p in particles.iter() {
        checksum += (p.x * 1000.0) as i64;
        checksum += (p.y * 1000.0) as i64;
        checksum += (p.z * 1000.0) as i64;
    }

    println!("{}", checksum);
}
