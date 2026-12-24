# Particle AoS Simulation Benchmark (100,000 particles x 200 ticks)

module BenchParticleSoaAos

struct Particle
  x: Float64
  y: Float64
  z: Float64
  vx: Float64
  vy: Float64
  vz: Float64
  mass: Float64
  drag: Float64
  id: Int64
  flags: Int64
end

impl Particle
  def apply_drag!(dt: Float64)
    factor = 1.0 - @drag * dt
    @vx *= factor
    @vy *= factor
    @vz *= factor
  end

  def step!(dt: Float64)
    g = (@flags & 1) != 0 ? -9.81 : -4.905
    inv_m = 1.0 / @mass
    @vy += g * dt
    @vx += 0.15 * inv_m * dt
    @vz -= 0.08 * inv_m * dt
    @x += @vx * dt
    @y += @vy * dt
    @z += @vz * dt
    if @y < -50.0
      @y = -50.0
      @vy = -@vy * 0.75
    end
    if @x > 100.0
      @x = 100.0
      @vx = -@vx * 0.8
    elsif @x < -100.0
      @x = -100.0
      @vx = -@vx * 0.8
    end
  end
end

def main
  n = 100_000
  ticks = 200
  dt = 0.016

  mut particles = Array[Particle].with_capacity(n.to_u64)
  seed: UInt64 = 0x9e3779b97f4a7c15_u64
  i = 0
  while i < n
    seed = seed * 6364136223846793005_u64 + 1442695040888963407_u64
    r1 = ((seed >> 33_u64) & 0xFFFF_u64).to_f64 / 65536.0
    seed = seed * 6364136223846793005_u64 + 1442695040888963407_u64
    r2 = ((seed >> 33_u64) & 0xFFFF_u64).to_f64 / 65536.0
    seed = seed * 6364136223846793005_u64 + 1442695040888963407_u64
    r3 = ((seed >> 33_u64) & 0xFFFF_u64).to_f64 / 65536.0

    particles.push!(Particle.new(
      x: (r1 - 0.5) * 80.0,
      y: r2 * 40.0,
      z: (r3 - 0.5) * 80.0,
      vx: (r2 - 0.5) * 20.0,
      vy: (r3 - 0.2) * 15.0,
      vz: (r1 - 0.5) * 20.0,
      mass: 0.5 + r1 * 4.5,
      drag: 0.05 + r2 * 0.15,
      id: i,
      flags: i & 3
    ))
    i += 1
  end

  t = 0
  while t < ticks
    i = 0
    while i < n
      particles[i].apply_drag!(dt)
      particles[i].step!(dt)
      i += 1
    end
    t += 1
  end

  checksum = 0
  i = 0
  while i < n
    checksum += (particles[i].x * 1000.0).to_i64
    checksum += (particles[i].y * 1000.0).to_i64
    checksum += (particles[i].z * 1000.0).to_i64
    i += 1
  end

  puts "#{checksum}"
end
