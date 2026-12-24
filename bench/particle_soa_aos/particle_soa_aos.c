/* Particle AoS Simulation Benchmark (100,000 particles x 200 ticks) */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    double x;
    double y;
    double z;
    double vx;
    double vy;
    double vz;
    double mass;
    double drag;
    int64_t id;
    int64_t flags;
} Particle;

static inline void particle_apply_drag(Particle *p, double dt) {
    double factor = 1.0 - p->drag * dt;
    p->vx *= factor;
    p->vy *= factor;
    p->vz *= factor;
}

static inline void particle_step(Particle *p, double dt) {
    double g = ((p->flags & 1) != 0) ? -9.81 : -4.905;
    double inv_m = 1.0 / p->mass;
    p->vy += g * dt;
    p->vx += 0.15 * inv_m * dt;
    p->vz -= 0.08 * inv_m * dt;
    p->x += p->vx * dt;
    p->y += p->vy * dt;
    p->z += p->vz * dt;
    if (p->y < -50.0) {
        p->y = -50.0;
        p->vy = -p->vy * 0.75;
    }
    if (p->x > 100.0) {
        p->x = 100.0;
        p->vx = -p->vx * 0.8;
    } else if (p->x < -100.0) {
        p->x = -100.0;
        p->vx = -p->vx * 0.8;
    }
}

int main(void) {
    const int64_t n = 100000;
    const int64_t ticks = 200;
    const double dt = 0.016;

    Particle *particles = (Particle *)malloc((size_t)n * sizeof(Particle));
    if (!particles) return 1;

    uint64_t seed = 0x9e3779b97f4a7c15ULL;
    for (int64_t i = 0; i < n; i++) {
        seed = seed * 6364136223846793005ULL + 1442695040888963407ULL;
        double r1 = (double)((seed >> 33) & 0xFFFF) / 65536.0;
        seed = seed * 6364136223846793005ULL + 1442695040888963407ULL;
        double r2 = (double)((seed >> 33) & 0xFFFF) / 65536.0;
        seed = seed * 6364136223846793005ULL + 1442695040888963407ULL;
        double r3 = (double)((seed >> 33) & 0xFFFF) / 65536.0;

        particles[i].x = (r1 - 0.5) * 80.0;
        particles[i].y = r2 * 40.0;
        particles[i].z = (r3 - 0.5) * 80.0;
        particles[i].vx = (r2 - 0.5) * 20.0;
        particles[i].vy = (r3 - 0.2) * 15.0;
        particles[i].vz = (r1 - 0.5) * 20.0;
        particles[i].mass = 0.5 + r1 * 4.5;
        particles[i].drag = 0.05 + r2 * 0.15;
        particles[i].id = i;
        particles[i].flags = i & 3;
    }

    for (int64_t t = 0; t < ticks; t++) {
        for (int64_t i = 0; i < n; i++) {
            particle_apply_drag(&particles[i], dt);
            particle_step(&particles[i], dt);
        }
    }

    int64_t checksum = 0;
    for (int64_t i = 0; i < n; i++) {
        checksum += (int64_t)(particles[i].x * 1000.0);
        checksum += (int64_t)(particles[i].y * 1000.0);
        checksum += (int64_t)(particles[i].z * 1000.0);
    }

    free(particles);
    printf("%lld\n", (long long)checksum);
    return 0;
}
