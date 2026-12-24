# Computer Language Benchmarks Game: n-body
# Symplectic Euler orbital simulation of the 5 outer planets + Sun.
# Default N = 5,000,000 steps.

module BenchNBody

import std.math

const PI: Float64 = 3.141592653589793
const SOLAR_MASS: Float64 = 4.0 * 3.141592653589793 * 3.141592653589793
const DAYS_PER_YEAR: Float64 = 365.24

struct Body
  x: Float64
  y: Float64
  z: Float64
  vx: Float64
  vy: Float64
  vz: Float64
  mass: Float64
end

def offset_momentum!(mut bodies: Array[Body])
  px = 0.0
  py = 0.0
  pz = 0.0
  i = 0
  while i < 5
    px += bodies[i].vx * bodies[i].mass
    py += bodies[i].vy * bodies[i].mass
    pz += bodies[i].vz * bodies[i].mass
    i += 1
  end
  bodies[0].vx = -px / SOLAR_MASS
  bodies[0].vy = -py / SOLAR_MASS
  bodies[0].vz = -pz / SOLAR_MASS
end

def energy(bodies: Array[Body]) -> Float64
  e = 0.0
  i = 0
  while i < 5
    bi = bodies[i]
    e += 0.5 * bi.mass * (bi.vx * bi.vx + bi.vy * bi.vy + bi.vz * bi.vz)
    j = i + 1
    while j < 5
      bj = bodies[j]
      dx = bi.x - bj.x
      dy = bi.y - bj.y
      dz = bi.z - bj.z
      dist = Math.sqrt(dx * dx + dy * dy + dz * dz)
      e -= (bi.mass * bj.mass) / dist
      j += 1
    end
    i += 1
  end
  e
end

def advance!(mut bodies: Array[Body], dt: Float64)
  i = 0
  while i < 5
    j = i + 1
    while j < 5
      dx = bodies[i].x - bodies[j].x
      dy = bodies[i].y - bodies[j].y
      dz = bodies[i].z - bodies[j].z
      d2 = dx * dx + dy * dy + dz * dz
      dist = Math.sqrt(d2)
      mag = dt / (d2 * dist)

      mi = bodies[i].mass * mag
      mj = bodies[j].mass * mag

      bodies[i].vx -= dx * mj
      bodies[i].vy -= dy * mj
      bodies[i].vz -= dz * mj

      bodies[j].vx += dx * mi
      bodies[j].vy += dy * mi
      bodies[j].vz += dz * mi
      j += 1
    end
    i += 1
  end
  i = 0
  while i < 5
    bodies[i].x += dt * bodies[i].vx
    bodies[i].y += dt * bodies[i].vy
    bodies[i].z += dt * bodies[i].vz
    i += 1
  end
end

def main
  n_steps = 5_000_000
  mut bodies = Array[Body].with_capacity(5_u64)
  bodies.push!(Body.new(
    x: 0.0, y: 0.0, z: 0.0,
    vx: 0.0, vy: 0.0, vz: 0.0,
    mass: SOLAR_MASS
  ))
  bodies.push!(Body.new(
    x: 4.84143144246472090, y: -1.16032004402742839, z: -0.103622044471123109,
    vx: 0.00166007664274403694 * DAYS_PER_YEAR,
    vy: 0.00769901118419740425 * DAYS_PER_YEAR,
    vz: -0.0000690460016972063023 * DAYS_PER_YEAR,
    mass: 0.000954791938424326609 * SOLAR_MASS
  ))
  bodies.push!(Body.new(
    x: 8.34336671824457987, y: 4.12479856412430479, z: -0.403523417114321381,
    vx: -0.00276742510726862411 * DAYS_PER_YEAR,
    vy: 0.00499852801234917238 * DAYS_PER_YEAR,
    vz: 0.0000230417297573763929 * DAYS_PER_YEAR,
    mass: 0.000285885980666130812 * SOLAR_MASS
  ))
  bodies.push!(Body.new(
    x: 12.8943695621391310, y: -15.1111514016986312, z: -0.223307578892655734,
    vx: 0.00296460137564761618 * DAYS_PER_YEAR,
    vy: 0.00237847173959480950 * DAYS_PER_YEAR,
    vz: -0.0000296589568540237556 * DAYS_PER_YEAR,
    mass: 0.0000436624404335156298 * SOLAR_MASS
  ))
  bodies.push!(Body.new(
    x: 15.3796971148509165, y: -25.9193146099879641, z: 0.179258772950371181,
    vx: 0.00268067772490389322 * DAYS_PER_YEAR,
    vy: 0.00162824170038242295 * DAYS_PER_YEAR,
    vz: -0.0000951592254519715870 * DAYS_PER_YEAR,
    mass: 0.0000515138902046611451 * SOLAR_MASS
  ))

  offset_momentum!(mut bodies)
  e0 = energy(bodies)
  s = 0
  while s < n_steps
    advance!(mut bodies, 0.01)
    s += 1
  end
  e1 = energy(bodies)
  puts math.fmt_f64(e0, 9)
  puts math.fmt_f64(e1, 9)
end
