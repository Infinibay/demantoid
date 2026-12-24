# 3D Ray-Sphere Tracer Benchmark (400x400, 8 spheres, 3 reflection bounces)

module BenchRaytraceVec3

import std.math

struct Vec3
  x: Float64
  y: Float64
  z: Float64
end

impl Vec3
  def add(other: Vec3) -> Vec3
    Vec3.new(x: @x + other.x, y: @y + other.y, z: @z + other.z)
  end

  def sub(other: Vec3) -> Vec3
    Vec3.new(x: @x - other.x, y: @y - other.y, z: @z - other.z)
  end

  def mul(s: Float64) -> Vec3
    Vec3.new(x: @x * s, y: @y * s, z: @z * s)
  end

  def dot(other: Vec3) -> Float64
    @x * other.x + @y * other.y + @z * other.z
  end

  def norm -> Vec3
    len = Math.sqrt(@x * @x + @y * @y + @z * @z)
    self.mul(1.0 / len)
  end

  def reflect(n: Vec3) -> Vec3
    d = 2.0 * self.dot(n)
    self.sub(n.mul(d))
  end
end

struct Sphere
  center: Vec3
  radius: Float64
  color: Vec3
  refl: Float64
end

def clamp01(v: Float64) -> Float64
  if v < 0.0
    0.0
  elsif v > 1.0
    1.0
  else
    v
  end
end

def trace(ro: Vec3, rd: Vec3, spheres: Array[Sphere], depth: Int64) -> Vec3
  best_t = 1.0e30
  hit = -1
  n_spheres = spheres.len
  i = 0
  while i < n_spheres
    sp = spheres[i]
    oc = ro.sub(sp.center)
    b = oc.dot(rd)
    c = oc.dot(oc) - sp.radius * sp.radius
    disc = b * b - c
    if disc > 0.0
      sq = Math.sqrt(disc)
      t = -b - sq
      if t > 1.0e-4 && t < best_t
        best_t = t
        hit = i
      end
    end
    i += 1
  end

  if hit < 0
    t = 0.5 * (rd.y + 1.0)
    return Vec3.new(x: 0.2 + 0.3 * t, y: 0.3 + 0.4 * t, z: 0.5 + 0.5 * t)
  end

  sp = spheres[hit]
  p = ro.add(rd.mul(best_t))
  n = p.sub(sp.center).norm
  light_dir = Vec3.new(x: 0.6, y: 0.8, z: -0.5).norm
  diff = n.dot(light_dir)
  if diff < 0.0
    diff = 0.0
  end

  shadow = 1.0
  shadow_ro = p.add(n.mul(1.0e-4))
  i = 0
  while i < n_spheres
    s2 = spheres[i]
    oc = shadow_ro.sub(s2.center)
    b = oc.dot(light_dir)
    c = oc.dot(oc) - s2.radius * s2.radius
    disc = b * b - c
    if disc > 0.0
      t = -b - Math.sqrt(disc)
      if t > 1.0e-4
        shadow = 0.25
        break
      end
    end
    i += 1
  end

  local = sp.color.mul(0.15 + 0.85 * diff * shadow)
  if depth < 3 && sp.refl > 0.0
    rdir = rd.reflect(n).norm
    rcol = trace(shadow_ro, rdir, spheres, depth + 1)
    rf = sp.refl
    return local.mul(1.0 - rf).add(rcol.mul(rf))
  end
  local
end

def main
  mut spheres = Array[Sphere].with_capacity(8_u64)
  spheres.push!(Sphere.new(center: Vec3.new(x: 0.0, y: -1001.0, z: 0.0), radius: 1000.0, color: Vec3.new(x: 0.6, y: 0.6, z: 0.65), refl: 0.25))
  spheres.push!(Sphere.new(center: Vec3.new(x: 0.0, y: 0.0, z: -5.0), radius: 1.0, color: Vec3.new(x: 0.9, y: 0.2, z: 0.2), refl: 0.45))
  spheres.push!(Sphere.new(center: Vec3.new(x: -2.2, y: 0.2, z: -5.8), radius: 1.1, color: Vec3.new(x: 0.2, y: 0.85, z: 0.3), refl: 0.35))
  spheres.push!(Sphere.new(center: Vec3.new(x: 2.1, y: -0.1, z: -5.4), radius: 0.9, color: Vec3.new(x: 0.2, y: 0.35, z: 0.9), refl: 0.50))
  spheres.push!(Sphere.new(center: Vec3.new(x: -0.9, y: 1.5, z: -6.5), radius: 0.7, color: Vec3.new(x: 0.95, y: 0.8, z: 0.2), refl: 0.30))
  spheres.push!(Sphere.new(center: Vec3.new(x: 1.2, y: 1.4, z: -6.2), radius: 0.65, color: Vec3.new(x: 0.85, y: 0.3, z: 0.85), refl: 0.40))
  spheres.push!(Sphere.new(center: Vec3.new(x: -1.1, y: -0.5, z: -3.7), radius: 0.45, color: Vec3.new(x: 0.2, y: 0.85, z: 0.85), refl: 0.55))
  spheres.push!(Sphere.new(center: Vec3.new(x: 0.9, y: -0.55, z: -3.6), radius: 0.42, color: Vec3.new(x: 0.95, y: 0.55, z: 0.2), refl: 0.35))

  width = 400
  height = 400
  ro = Vec3.new(x: 0.0, y: 0.4, z: 1.2)
  sum_r = 0
  sum_g = 0
  sum_b = 0

  py = 0
  while py < height
    v = 1.0 - 2.0 * (py.to_f64 + 0.5) / height.to_f64
    px = 0
    while px < width
      u = 2.0 * (px.to_f64 + 0.5) / width.to_f64 - 1.0
      rd = Vec3.new(x: u, y: v, z: -1.6).norm
      col = trace(ro, rd, spheres, 0)
      r = (clamp01(col.x) * 255.0).to_i64
      g = (clamp01(col.y) * 255.0).to_i64
      b = (clamp01(col.z) * 255.0).to_i64
      sum_r += r
      sum_g += g
      sum_b += b
      px += 1
    end
    py += 1
  end

  puts "#{sum_r} #{sum_g} #{sum_b}"
end
