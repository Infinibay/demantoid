/* 3D Ray-Sphere Tracer Benchmark (400x400, 8 spheres, 3 reflection bounces) */
#include <math.h>
#include <stdint.h>
#include <stdio.h>

typedef struct {
    double x, y, z;
} Vec3;

static inline Vec3 vec3_new(double x, double y, double z) {
    Vec3 v = {x, y, z};
    return v;
}

static inline Vec3 vec3_add(Vec3 a, Vec3 b) {
    return vec3_new(a.x + b.x, a.y + b.y, a.z + b.z);
}

static inline Vec3 vec3_sub(Vec3 a, Vec3 b) {
    return vec3_new(a.x - b.x, a.y - b.y, a.z - b.z);
}

static inline Vec3 vec3_mul(Vec3 a, double s) {
    return vec3_new(a.x * s, a.y * s, a.z * s);
}

static inline double vec3_dot(Vec3 a, Vec3 b) {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

static inline Vec3 vec3_norm(Vec3 a) {
    double len = sqrt(vec3_dot(a, a));
    return vec3_mul(a, 1.0 / len);
}

static inline Vec3 vec3_reflect(Vec3 v, Vec3 n) {
    double d = 2.0 * vec3_dot(v, n);
    return vec3_sub(v, vec3_mul(n, d));
}

typedef struct {
    Vec3 center;
    double radius;
    Vec3 color;
    double refl;
} Sphere;

static inline double clamp01(double v) {
    if (v < 0.0) return 0.0;
    if (v > 1.0) return 1.0;
    return v;
}

static Vec3 trace(Vec3 ro, Vec3 rd, const Sphere *spheres, int n_spheres, int depth) {
    double best_t = 1e30;
    int hit = -1;
    for (int i = 0; i < n_spheres; i++) {
        Vec3 oc = vec3_sub(ro, spheres[i].center);
        double b = vec3_dot(oc, rd);
        double c = vec3_dot(oc, oc) - spheres[i].radius * spheres[i].radius;
        double disc = b * b - c;
        if (disc > 0.0) {
            double sq = sqrt(disc);
            double t = -b - sq;
            if (t > 1e-4 && t < best_t) {
                best_t = t;
                hit = i;
            }
        }
    }

    if (hit < 0) {
        double t = 0.5 * (rd.y + 1.0);
        return vec3_new(0.2 + 0.3 * t, 0.3 + 0.4 * t, 0.5 + 0.5 * t);
    }

    Vec3 p = vec3_add(ro, vec3_mul(rd, best_t));
    Vec3 n = vec3_norm(vec3_sub(p, spheres[hit].center));
    Vec3 light_dir = vec3_norm(vec3_new(0.6, 0.8, -0.5));
    double diff = vec3_dot(n, light_dir);
    if (diff < 0.0) diff = 0.0;

    /* Shadow ray */
    double shadow = 1.0;
    Vec3 shadow_ro = vec3_add(p, vec3_mul(n, 1e-4));
    for (int i = 0; i < n_spheres; i++) {
        Vec3 oc = vec3_sub(shadow_ro, spheres[i].center);
        double b = vec3_dot(oc, light_dir);
        double c = vec3_dot(oc, oc) - spheres[i].radius * spheres[i].radius;
        double disc = b * b - c;
        if (disc > 0.0) {
            double t = -b - sqrt(disc);
            if (t > 1e-4) {
                shadow = 0.25;
                break;
            }
        }
    }

    Vec3 local = vec3_mul(spheres[hit].color, 0.15 + 0.85 * diff * shadow);
    if (depth < 3 && spheres[hit].refl > 0.0) {
        Vec3 rdir = vec3_norm(vec3_reflect(rd, n));
        Vec3 rcol = trace(shadow_ro, rdir, spheres, n_spheres, depth + 1);
        double rf = spheres[hit].refl;
        return vec3_add(vec3_mul(local, 1.0 - rf), vec3_mul(rcol, rf));
    }
    return local;
}

int main(void) {
    Sphere spheres[8] = {
        {{ 0.0, -1001.0,  0.0}, 1000.0, {0.6, 0.6, 0.65}, 0.25},
        {{ 0.0,     0.0, -5.0},    1.0, {0.9, 0.2, 0.2},  0.45},
        {{-2.2,     0.2, -5.8},    1.1, {0.2, 0.85, 0.3}, 0.35},
        {{ 2.1,    -0.1, -5.4},    0.9, {0.2, 0.35, 0.9}, 0.50},
        {{-0.9,     1.5, -6.5},    0.7, {0.95, 0.8, 0.2}, 0.30},
        {{ 1.2,     1.4, -6.2},    0.65,{0.85, 0.3, 0.85},0.40},
        {{-1.1,    -0.5, -3.7},    0.45,{0.2, 0.85, 0.85},0.55},
        {{ 0.9,    -0.55,-3.6},    0.42,{0.95, 0.55, 0.2},0.35},
    };

    const int width = 400;
    const int height = 400;
    Vec3 ro = vec3_new(0.0, 0.4, 1.2);
    int64_t sum_r = 0, sum_g = 0, sum_b = 0;

    for (int py = 0; py < height; py++) {
        double v = (1.0 - 2.0 * ((double)py + 0.5) / (double)height);
        for (int px = 0; px < width; px++) {
            double u = (2.0 * ((double)px + 0.5) / (double)width - 1.0);
            Vec3 rd = vec3_norm(vec3_new(u, v, -1.6));
            Vec3 col = trace(ro, rd, spheres, 8, 0);
            int64_t r = (int64_t)(clamp01(col.x) * 255.0);
            int64_t g = (int64_t)(clamp01(col.y) * 255.0);
            int64_t b = (int64_t)(clamp01(col.z) * 255.0);
            sum_r += r;
            sum_g += g;
            sum_b += b;
        }
    }

    printf("%lld %lld %lld\n", (long long)sum_r, (long long)sum_g, (long long)sum_b);
    return 0;
}
