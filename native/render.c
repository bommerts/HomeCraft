#include "desktop.h"
#include <process.h>
#define RAD (PI / 180)

static V3 diff(V3 a, V3 b) {
    return (V3){a.x - b.x, a.y - b.y, a.z - b.z};
}
static V3 tint(V3 a, V3 b) {
    return (V3){a.x * b.x, a.y * b.y, a.z * b.z};
}
static V3 vector3(Json *j) {
    return (V3){num(j, "x"), num(j, "y"), num(j, "z")};
}
static double component(V3 a, int k) {
    return k == 0 ? a.x : k == 1 ? a.y : a.z;
}
typedef struct {
    V3 p, ab, ac;
    uint32_t color;
    int map, image;
} Facet;
typedef struct {
    V3 lo, hi;
    int first, count, second, axis;
} Branch;
typedef struct {
    V3 eye, forward, right, up;
    double scale;
    bool ortho;
} Lens;
typedef struct {
    volatile LONG cancel, completed, next, frames;
    HANDLE worker;
    int command, width, height, samples, bounces, fps;
    int first_row, rows, capacity_rows, output_first, output_end;
    bool strips;
    const wchar_t *path;
    Json *options, *walk, *model, *camera, *render;
    TerrainField *ground;
    Sky sky;
    int tone, transmission, sample, limit;
    double environment, lighting, shadow, aperture, focus, near_clip, peak;
    bool lamp_shadows;
    double hue_sin, hue_cos, saturation, brightness;
    bool reflect, opaque, only_backdrop, denoising, animated;
    float *radiance;
    uint32_t *front;
    SRWLOCK lock;
    volatile LONG published;
    int view, level;
    double exposure, day;
    V3 sun;
    Lamps lights;
    Lens lens;
    MaterialBook book;
    Facet *faces;
    Branch *tree;
    int count, branches;
    uint32_t *pixels, *surfaces, *filtered;
    bool failed, success;
} Job;
enum { TRI_LIMIT = 1000000, GLASS_BIT = 0x1000000 };
static void collect(void *data, V3 a, V3 b, V3 c, uint32_t color0) {
    Job *j = data;
    if (j->failed || j->cancel)
        return;
    V3 ab = diff(b, a), ac = diff(c, a), n = normal3(ab, ac);
    if (dot3(n, n) < 1e-17)
        return;
    if (j->count >= TRI_LIMIT || !isfinite(dot3(n, n) + dot3(a, a))) {
        j->failed = true;
        return;
    }
    if (j->count % 8192 == 0)
        j->faces = resize(j->faces, ((size_t)j->count + 8192) * sizeof(Facet));
    int map = -1, image = 0;
    if (color0 & CUT_FACE)
        color0 = 0x393633;
    if ((color0 & SURFACE_CODE) && SURFACE_INDEX(color0) < j->book.count) {
        FinishRef *ref = j->book.refs + SURFACE_INDEX(color0);
        Json *props = get(ref->owner, "props");
        if (is(props, "render", "image") && option(props, "facesCamera", true) &&
            !strncmp(text(ref->owner, "catalogId"), "plant-", 6))
            image = SURFACE_INDEX(color0) + 1;
        map = ref->map;
        color0 = ref->rgb | (color0 & GLASS_BIT);
        if (map >= 0) {
            MaterialMap *m = j->book.maps + map;
            if (!m->prepared)
                prepare_map(&j->book, map, j->model, !strncmp(text(m->def, "texture"), "asset:", 6) ? 512 : 256,
                            false);
            if (m->opacity < .5 || m->transmission > .5)
                color0 |= GLASS_BIT;
            else if (*surface_override(j->model, ref->owner, ref->slot))
                color0 &= ~(uint32_t)GLASS_BIT;
        }
    }
    if (j->opaque)
        color0 &= ~(uint32_t)GLASS_BIT;
    j->faces[j->count++] = (Facet){a, ab, ac, color0, map, image};
}
static void glass(void *data, V3 a, V3 b, V3 c, uint32_t rgb) {
    collect(data, a, b, c, rgb | GLASS_BIT);
}
static void enclose(Branch *branch, V3 q) {
    if (q.x < branch->lo.x)
        branch->lo.x = q.x;
    if (q.y < branch->lo.y)
        branch->lo.y = q.y;
    if (q.z < branch->lo.z)
        branch->lo.z = q.z;
    if (q.x > branch->hi.x)
        branch->hi.x = q.x;
    if (q.y > branch->hi.y)
        branch->hi.y = q.y;
    if (q.z > branch->hi.z)
        branch->hi.z = q.z;
}
/* Split the longest centroid range, falling back to an even split for coincident triangles. */
static int build_tree(Job *j, int start, int n, int depth) {
    int ref = j->branches++;
    Branch *b = j->tree + ref;
    Facet *base = j->faces + start;
    *b = (Branch){.lo = base->p, .hi = base->p, .first = start, .count = n};
    Branch centers = {.lo = {1e30, 1e30, 1e30}, .hi = {-1e30, -1e30, -1e30}};
    for (int i = 0; i < n; i++) {
        Facet *t = base + i;
        enclose(b, t->p);
        enclose(b, plus(t->p, t->ab));
        enclose(b, plus(t->p, t->ac));
        enclose(&centers, plus(times(t->p, 3), plus(t->ab, t->ac)));
    }
    if (n <= 8 || depth >= 36 || j->cancel)
        return ref;
    V3 size = diff(centers.hi, centers.lo);
    int k = b->axis = size.x > size.y ? (size.x > size.z ? 0 : 2) : (size.y > size.z ? 1 : 2);
    double mid = component(plus(centers.lo, centers.hi), k) / 2;
    int left = 0;
    for (int i = 0; i < n; i++) {
        Facet t = base[i];
        double at0 = component(t.p, k) * 3 + component(t.ab, k) + component(t.ac, k);
        if (at0 < mid) {
            base[i] = base[left];
            base[left++] = t;
        }
    }
    if (left < n / 16 + 1 || left >= n - n / 16)
        left = n / 2;
    b->count = 0;
    b->first = build_tree(j, start, left, depth + 1);
    b->second = build_tree(j, start + left, n - left, depth + 1);
    return ref;
}
typedef struct {
    V3 origin, dir;
} Ray;
static bool slab_hit(double a, double b, double inv, double *lo, double *hi) {
    double x = a * inv, y = b * inv;
    if (x > y) {
        double t = x;
        x = y;
        y = t;
    }
    if (x > *lo)
        *lo = x;
    if (y < *hi)
        *hi = y;
    return *hi >= *lo;
}
static double inverse(double x) {
    return fabs(x) < 1e-18 ? copysign(1e18, x) : 1 / x;
}
static Facet *hit(Job *j, Ray ray, double *range, bool shadow) {
    int stack[40] = {0}, top = 1;
    V3 dir = ray.dir, o = ray.origin, inv = {inverse(dir.x), inverse(dir.y), inverse(dir.z)};
    Facet *best = NULL;
    while (top) {
        Branch *b = j->tree + stack[--top];
        double lo = .00005, hi = *range;
        if (!slab_hit(b->lo.x - o.x, b->hi.x - o.x, inv.x, &lo, &hi) ||
            !slab_hit(b->lo.y - o.y, b->hi.y - o.y, inv.y, &lo, &hi) ||
            !slab_hit(b->lo.z - o.z, b->hi.z - o.z, inv.z, &lo, &hi))
            continue;
        if (!b->count) {
            bool back = component(dir, b->axis) < 0;
            stack[top++] = back ? b->first : b->second;
            stack[top++] = back ? b->second : b->first;
            continue;
        }
        for (int k = 0; k < b->count; k++) {
            Facet *t = &j->faces[b->first + k];
            if (shadow && (t->color & GLASS_BIT))
                continue;
            V3 p = normal3(dir, t->ac);
            double det = dot3(t->ab, p);
            if (fabs(det) < 1e-11)
                continue;
            V3 r = diff(o, t->p);
            double u = dot3(r, p) / det;
            if (u < 0 || u > 1)
                continue;
            V3 q = normal3(r, t->ab);
            double v0 = dot3(dir, q) / det;
            if (v0 < 0 || u + v0 > 1)
                continue;
            double d = dot3(t->ac, q) / det;
            if (d <= .00005 || d >= *range)
                continue;
            if (shadow)
                return t;
            best = t;
            *range = d;
        }
    }
    return best;
}
static double random01(uint32_t *state) {
    uint32_t x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    return x * (1. / 4294967296.);
}
static V3 random_direction(uint32_t *state) {
    double a = random01(state) * 2 * PI, y = random01(state) * 2 - 1, r = sqrt(1 - y * y);
    return (V3){r * cos(a), y, r * sin(a)};
}
static V3 sky(Job *j, V3 ray) {
    double z = fmax(1e-8, dot3(j->lens.forward, ray));
    double k = .5 / (z * fmax(.001, j->lens.scale));
    double u = .5 + k * dot3(ray, j->lens.right) * j->height / j->width;
    double v0 = .5 - k * dot3(ray, j->lens.up);
    V3 c = sky_color(&j->sky, ray, u, v0);
    return times(tint(c, c), j->environment);
}
static V3 rgb_vector(uint32_t c) {
    return (V3){((c >> 16) & 255) / 255., ((c >> 8) & 255) / 255., (c & 255) / 255.};
}
static V3 raised_normal(const MaterialMap *m, V3 n, V uv) {
    double du = 1. / m->width, dv = 1. / m->height;
    double u = texture_height(m, add(uv, v(du, 0))) - texture_height(m, sub(uv, v(du, 0)));
    double t = texture_height(m, add(uv, v(0, dv))) - texture_height(m, sub(uv, v(0, dv)));
    V3 tx = fabs(n.y) > .9999 ? (V3){1, 0, 0} : normalized((V3){n.z, 0, -n.x});
    V3 ty = fabs(n.y) > .9999 ? (V3){0, 0, -1} : normal3(n, tx);
    V gradient = rotate(v(-u, t), m->angle);
    return normalized(plus(n, times(plus(times(tx, gradient.x), times(ty, gradient.y)), m->bump * 1.8)));
}
static V3 radiance(Job *j, Ray ray, uint32_t *seed, uint32_t *surface_id) {
    V3 flux = {1, 1, 1}, sum = {0};
    int panes = 0;
    for (int bounce = 0; bounce <= j->bounces;) {
        double d = 1e12;
        Facet *facet = hit(j, ray, &d, false);
        V3 n, albedo;
        const MaterialMap *map = facet && facet->map >= 0 ? j->book.maps + facet->map : NULL;
        if (!facet)
            return plus(sum, tint(flux, sky(j, ray.dir)));
        {
            n = normalized(normal3(facet->ab, facet->ac));
            V3 surface = plus(ray.origin, times(ray.dir, d));
            uint32_t rgb = facet->color & 0xffffff;
            double opacity = map ? map->opacity : 1;
            if (map && map->pixels) {
                V uv = map->flame
                           ? card_uv(surface, n, facet->p, plus(facet->p, facet->ab), plus(facet->p, facet->ac))
                           : texture_uv(map, surface, n);
                uint32_t pixel = texture_color(map, uv);
                rgb = pixel & 0xffffff;
                opacity *= (pixel >> 24) / 255.;
                if (map->bump > 0)
                    n = raised_normal(map, n, uv);
            }
            if (dot3(n, ray.dir) > 0)
                n = times(n, -1);
            double pass = 1 - opacity * (1 - (map ? map->transmission : 0));
            if ((facet->color & GLASS_BIT) && pass < .01)
                pass = 1;
            if (j->opaque && map && map->transmission > 0)
                pass = 0;
            if (pass > 0 && panes < j->transmission && (pass >= 1 || random01(seed) < pass)) {
                panes++;
                double reflect = .04 + .9 * pow(1 + dot3(ray.dir, n), 5);
                if (j->reflect && opacity > .01 && (j->samples > 1 || j->radiance) && random01(seed) < reflect)
                    ray.dir = diff(ray.dir, times(n, 2 * dot3(n, ray.dir)));
                else if (opacity > .01)
                    flux = tint(flux, plus((V3){.8, .8, .8}, times(rgb_vector(rgb), .2)));
                ray.origin = plus(surface, times(ray.dir, .0003));
                continue;
            }
            if (map && map->glow > 0)
                sum = plus(sum, times(tint(flux, rgb_vector(map->light)), map->glow));
            if (surface_id && !bounce) {
                unsigned normal = (unsigned)round((n.x + 1) * 31) | ((unsigned)round((n.y + 1) * 31) << 6) |
                                  ((unsigned)round((n.z + 1) * 31) << 12);
                *surface_id = 2 + ((rgb * 2654435761u) ^ normal);
            }
            albedo = rgb_vector(rgb);
            albedo = tint(albedo, albedo);
        }
        V3 p = plus(plus(ray.origin, times(ray.dir, d)), times(n, .0003));
        if (j->reflect && map && map->rough < .95) {
            double gloss = clamp((1 - map->rough) * (.055 + map->metal * .945), 0, 1);
            V3 direction = diff(ray.dir, times(n, 2 * dot3(n, ray.dir)));
            if (bounce < j->bounces && random01(seed) < gloss) {
                flux = tint(flux, plus(times((V3){1, 1, 1}, 1 - map->metal), times(albedo, map->metal)));
                ray = (Ray){
                    p, normalized(plus(direction, times(random_direction(seed), map->rough * map->rough)))};
                if (dot3(ray.dir, n) <= 0)
                    ray.dir = direction;
                bounce++;
                continue;
            }
            if (bounce == j->bounces && gloss > .01) {
                V3 environment = sky(j, direction);
                double specular = pow(fmax(0, dot3(j->sun, direction)), 4 + 124 * (1 - map->rough));
                environment = plus(environment, times((V3){1, .93, .81}, specular * j->day));
                sum = plus(sum, times(tint(flux, environment), gloss));
                albedo = times(albedo, 1 - gloss);
            }
        }
        flux = tint(flux, albedo);
        for (int i = 0; i < j->lights.count; i++) {
            Lamp l = j->lights.lamps[i];
            V3 delta = diff(l.point, p);
            double d2 = dot3(delta, delta);
            if (d2 < .00001 || d2 >= l.range * l.range)
                continue;
            double distance = sqrt(d2);
            V3 dir = times(delta, 1 / distance);
            double facing = dot3(n, dir);
            if (facing <= 0)
                continue;
            if (l.spot) {
                double dot = -dot3(dir, l.dir);
                if (dot <= l.cosine)
                    continue;
                double edge = clamp((dot - l.cosine) / fmax(.00001, l.dropoff * (1 - l.cosine)), 0, 1);
                facing *= edge * edge * (3 - 2 * edge);
            }
            double far_lamp = distance - .001;
            if (l.shadows && j->lamp_shadows && hit(j, (Ray){p, dir}, &far_lamp, true))
                continue;
            double a = d2 / (l.range * l.range), t = 1 - a * a;
            double gain = facing * t * t * l.gain / fmax(9, d2);
            sum = plus(sum, times(tint(flux, l.rgb), gain));
        }
        V3 sun = j->sun;
        if (j->samples > 1 || j->radiance)
            sun = normalized(plus(sun, times(random_direction(seed), .00465)));
        double light = dot3(sun, n), far0 = 1e12;
        if (light > 0 && sun.y > 0 && !j->only_backdrop) {
            if (j->shadow > 0 && hit(j, (Ray){p, sun}, &far0, true))
                light *= 1 - j->shadow;
            double gain = light * 1.85 * j->sky.intensity / 2.6;
            sum = plus(sum, times(tint(flux, tint(j->sky.tint, (V3){1, .93, .81})), gain));
        }
        if (bounce++ == j->bounces) {
            double fill = (.06 + .51 * j->day) * (.8 + .2 * n.y) * j->lighting;
            sum = plus(sum, times(flux, fill));
            break;
        }
        sum = plus(sum, times(flux, .065 * j->lighting));
        ray = (Ray){p, normalized(plus(n, random_direction(seed)))};
    }
    return sum;
}
static int channel(double x, int tone) {
    return (int)(255 * sqrt(film_curve(x, tone)) + .5);
}
static uint32_t display_color(Job *j, V3 rgb) {
    if (j->saturation != 1 || j->hue_sin != 0 || j->hue_cos != 1) {
        double val = dot3(rgb, (V3){.299, .587, .114});
        double a = (rgb.z - val) * .565, b = (rgb.x - val) * .713;
        double u = j->saturation * (a * j->hue_cos - b * j->hue_sin);
        double v0 = j->saturation * (b * j->hue_cos + a * j->hue_sin);
        rgb = (V3){val + 1.403 * v0, val - .344 * u - .714 * v0, val + 1.77 * u};
    }
    rgb = times(rgb, j->brightness);
    return (uint32_t)((channel(rgb.x, j->tone) << 16) | (channel(rgb.y, j->tone) << 8) |
                      channel(rgb.z, j->tone));
}
static Ray primary(Job *j, double x, double y) {
    Lens l = j->lens;
    if (j->command == PANORAMA_FILE) {
        double a = (2 * x / j->width - 1) * PI, p = (.5 - y / j->height) * PI;
        V3 d = plus(times(l.forward, cos(a) * cos(p)), times(l.right, sin(a) * cos(p)));
        d.y = sin(p);
        return (Ray){l.eye, d};
    }
    V3 offset = plus(times(l.right, (2 * x - j->width) * l.scale / j->height),
                     times(l.up, (j->height - 2 * y) * l.scale / j->height));
    if (l.ortho)
        return (Ray){plus(l.eye, offset), l.forward};
    return (Ray){l.eye, normalized(plus(l.forward, offset))};
}
static int compare_lum(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}
// Take the geometric mean below the brightest two percent. The light
// meter and the sample clamp use the same scene brightness.
double trace_exposure(double *values, int count0, double *limit) {
    int n = 0;
    for (int i = 0; i < count0; i++)
        if (isfinite(values[i]))
            values[n++] = fmax(values[i], 1e-5);
    if (!n) {
        *limit = 8;
        return 1;
    }
    qsort(values, (size_t)n, sizeof *values, compare_lum);
    n = (int)fmax(1, floor(n * .98));
    double sum = 0;
    for (int i = 0; i < n; i++)
        sum += log(values[i]);
    double avg = exp(sum / n);
    *limit = clamp(avg * 12, .6, 16);
    return clamp(.2 * (avg < .02 ? pow(avg / .02, .25) : 1) / avg, .05, 24);
}
static double luminance(V3 v0) {
    return dot3(v0, (V3){.2126, .7152, .0722});
}
static void meter_scene(Job *j) {
    double values[1024];
    uint32_t seed = 7879;
    for (int i = 0; i < COUNT(values); i++) {
        if (j->cancel)
            return;
        Ray ray = primary(j, (i % 32 + .5) * j->width / 32, (i / 32 + .5) * j->height / 32);
        if (j->near_clip > 0 && j->command != PANORAMA_FILE)
            ray.origin =
                plus(ray.origin, times(ray.dir, j->near_clip / fmax(.001, dot3(ray.dir, j->lens.forward))));
        values[i] = luminance(radiance(j, ray, &seed, NULL));
    }
    double gain = trace_exposure(values, COUNT(values), &j->peak);
    if (flag(j->render, "autoExposure"))
        j->exposure *= gain;
}
static unsigned __stdcall scanlines(void *data) {
    Job *j = data;
    for (;;) {
        int row = InterlockedIncrement(&j->next) - 1;
        if (row >= j->rows || j->cancel)
            break;
        int y = row + j->first_row;
        for (int x = 0; x < j->width; x++) {
            int index = row * j->width + x;
            uint32_t seed =
                ((uint32_t)(y * j->width + x) + 1) * 2654435761u + (uint32_t)j->sample * 2246822519u;
            V3 rgb = {0};
            for (int s = 0; s < j->samples; s++) {
                if ((s & 15) == 0 && j->cancel)
                    return 0;
                bool vary = j->samples > 1 || j->radiance != NULL;
                double a = vary ? random01(&seed) : .5, b = vary ? random01(&seed) : .5;
                Ray ray = primary(j, x + a, y + b);
                double front = fmax(.001, dot3(ray.dir, j->lens.forward));
                if (j->aperture > 0 && vary && !j->lens.ortho && j->command != PANORAMA_FILE) {
                    V3 focus = plus(ray.origin, times(ray.dir, j->focus / front));
                    double angle = random01(&seed) * 2 * PI, r = sqrt(random01(&seed)) * j->aperture;
                    ray.origin = plus(ray.origin, plus(times(j->lens.right, r * cos(angle)),
                                                       times(j->lens.up, r * sin(angle))));
                    ray.dir = normalized(diff(focus, ray.origin));
                    front = fmax(.001, dot3(ray.dir, j->lens.forward));
                }
                if (j->near_clip > 0 && j->command != PANORAMA_FILE)
                    ray.origin = plus(ray.origin, times(ray.dir, j->near_clip / front));
                V3 c = radiance(j, ray, &seed, j->surfaces && !s ? j->surfaces + index : NULL);
                double energy = luminance(c);
                if (j->peak > 0 && energy > j->peak)
                    c = times(c, j->peak / energy);
                rgb = plus(rgb, c);
            }
            if (j->radiance) {
                float *acc = j->radiance + (size_t)index * 3;
                acc[0] += (float)rgb.x;
                acc[1] += (float)rgb.y;
                acc[2] += (float)rgb.z;
                rgb = times((V3){acc[0], acc[1], acc[2]}, j->exposure / (j->sample + 1));
            } else
                rgb = times(rgb, j->exposure / j->samples);
            j->pixels[index] = display_color(j, rgb);
            if ((x & 31) == 31 && j->cancel)
                return 0;
        }
        if (y >= j->output_first && y < j->output_end)
            InterlockedIncrement(&j->completed);
    }
    return 0;
}
static void render_frame(Job *j) {
    HANDLE pool[15];
    DWORD n = 0, processors = GetActiveProcessorCount(ALL_PROCESSOR_GROUPS);
    j->next = 0;
    if (j->surfaces)
        memset(j->surfaces, 0, (size_t)j->width * j->rows * sizeof *j->surfaces);
    while (n + 1 < processors && n < COUNT(pool)) {
        pool[n] = (HANDLE)_beginthreadex(NULL, 0, scanlines, j, 0, NULL);
        if (!pool[n])
            break;
        n++;
    }
    scanlines(j);
    if (n)
        WaitForMultipleObjects(n, pool, TRUE, INFINITE);
    for (DWORD i = 0; i < n; i++)
        CloseHandle(pool[i]);
}
/* Smooth low-sample indirect light across coplanar surfaces. The material,
   normal and local color difference keep silhouettes and shadow edges sharp. */
static void denoise(Job *j) {
    if (!j->surfaces || j->cancel)
        return;
    int w = j->width, h = j->rows;
    if (!j->filtered)
        j->filtered = resize(NULL, (size_t)w * j->capacity_rows * sizeof *j->filtered);
    uint32_t *out = j->filtered;
    for (int y = 0; y < h && !j->cancel; y++) {
        for (int x = 0; x < w; x++) {
            int i = y * w + x;
            uint32_t key = j->surfaces[i], p = j->pixels[i];
            if (!key) {
                out[i] = p;
                continue;
            }
            int r = (p >> 16) & 255, g = (p >> 8) & 255, b = p & 255;
            int red = 0, green = 0, blue = 0, total = 0;
            for (int dy = -2; dy <= 2; dy++) {
                if (y + dy < 0 || y + dy >= h)
                    continue;
                for (int dx = -2; dx <= 2; dx++) {
                    int col = x + dx;
                    if (j->command == PANORAMA_FILE)
                        col = (col + w) % w;
                    else if (col < 0 || col >= w)
                        continue;
                    int q = (y + dy) * w + col;
                    if (j->surfaces[q] != key)
                        continue;
                    uint32_t other = j->pixels[q];
                    int a = (other >> 16) & 255, c = (other >> 8) & 255, d = other & 255;
                    int delta = abs(a - r) + abs(c - g) + abs(d - b);
                    if (delta > 140)
                        continue;
                    int weight = (4 - abs(dx)) * (4 - abs(dy)) * (141 - delta);
                    red += weight * a;
                    green += weight * c;
                    blue += weight * d;
                    total += weight;
                }
            }
            out[i] = (uint32_t)(((red / total) << 16) | ((green / total) << 8) | (blue / total));
        }
    }
    j->filtered = j->pixels;
    j->pixels = out;
}

// Two rows on each side let the denoiser use the same neighborhood at a
// strip boundary. Ray directions and noise seeds stay in image coordinates.
static const BYTE *trace_rows(void *source, int y, int lines) {
    Job *j = source;
    if (j->cancel)
        return NULL;
    int pad = j->surfaces ? 2 : 0;
    j->output_first = y;
    j->output_end = y + lines;
    j->first_row = y > pad ? y - pad : 0;
    int end = y + lines + pad;
    j->rows = (end > j->height ? j->height : end) - j->first_row;
    if (j->rows > j->capacity_rows)
        return NULL;
    render_frame(j);
    denoise(j);
    return j->cancel ? NULL : (const BYTE *)(j->pixels + (size_t)(y - j->first_row) * j->width);
}

/* Interpolate by distance along a centripetal Catmull-Rom curve. */
static void aim(Job *j, V3 pos, V3 target, double fov, bool ortho) {
    V3 forward = diff(target, pos);
    if (j->command == PANORAMA_FILE)
        forward.y = 0;
    forward = normalized(forward);
    if (dot3(forward, forward) < .5)
        forward = (V3){0, 0, -1};
    V3 right = normalized(normal3(forward, (V3){0, 1, 0}));
    if (dot3(right, right) < .5)
        right = (V3){1, 0, 0};
    j->lens = (Lens){
        pos,  forward, right, normal3(right, forward), ortho ? fov / 2 : tan(clamp(fov, 10, 130) * RAD / 2),
        ortho};
}
typedef struct {
    Ray ray;
    double distance, clip;
    uint32_t surface;
    V3 normal;
    const Timber *member;
    Timber nearest;
    bool wood;
    double far_clip;
} PointerRay;
static void closest_model(void *data, V3 a, V3 b, V3 c, uint32_t rgb) {
    PointerRay *mouse = data;
    if ((rgb & XRAY_OUTLINE) || ((mouse->surface & XRAY_RUN) && !(rgb & XRAY_RUN)))
        return;
    V3 ab = diff(b, a), ac = diff(c, a), p = normal3(mouse->ray.dir, ac);
    double det = dot3(ab, p);
    if (fabs(det) < 1e-12)
        return;
    V3 r = diff(mouse->ray.origin, a), q = normal3(r, ab);
    double u = dot3(r, p) / det, v0 = dot3(mouse->ray.dir, q) / det;
    if (u < 0 || v0 < 0 || u + v0 > 1)
        return;
    double d = dot3(ac, q) / det;
    double bound = (rgb & XRAY_RUN) && !(mouse->surface & XRAY_RUN) ? mouse->far_clip : mouse->distance;
    if (d > mouse->clip && d < bound) {
        mouse->distance = d;
        mouse->surface = rgb;
        mouse->wood = mouse->member != NULL;
        if (mouse->member)
            mouse->nearest = *mouse->member;
        V3 normal = normalized(normal3(ab, ac));
        mouse->normal = dot3(mouse->ray.dir, normal) > 0 ? times(normal, -1) : normal;
    }
}
bool walk_surface(V3 start, V3 direction, V3 *hit) {
    if (!hit || dot3(direction, direction) < 1e-10)
        return false;
    PointerRay pick0 = {{start, normalized(direction)}, 1200, .01, 0};
    MaterialBook book = {0};
    Scene scene = {app.lib, plan(), closest_model, &pick0, false, true, NULL, false, closest_model, &book};
    scene.camera = v(start.x, start.z);
    scene.camera_known = true;
    build_view(&scene, NULL);
    bool ok = pick0.distance < 1200 && pick0.normal.y >= .7;
    if (ok && (pick0.surface & SURFACE_CODE) && SURFACE_INDEX(pick0.surface) < book.count) {
        FinishRef *ref = book.refs + SURFACE_INDEX(pick0.surface);
        if (SAME(ref->slot, "ceiling"))
            ok = false;
    }
    if (ok)
        *hit = plus(start, times(pick0.ray.dir, pick0.distance));
    free_material_book(&book);
    return ok;
}
bool view_ray(V pixel, V3 *position, V3 *direction) {
    if (app.width <= 0 || app.height <= 0 || app.view == PLAN_VIEW)
        return false;
    Json *cam = node(OBJECT);
    capture_camera(cam);
    Job job = {.width = app.width, .height = app.height};
    aim(&job, vector3(get(cam, "position")), vector3(get(cam, "target")), num(cam, "fov"),
        is(cam, "kind", "orthographic"));
    Ray r = primary(&job, pixel.x + .5, pixel.y + .5);
    *position = r.origin;
    *direction = r.dir;
    drop(cam);
    return true;
}
static bool model_pick(int x, int y, PaintHit *picked, bool select_member) {
    if (app.width <= 0 || app.height <= 0 || app.view == PLAN_VIEW ||
        (app.view == FRAME_VIEW && !select_member))
        return false;
    Json *camera = node(OBJECT);
    capture_camera(camera);
    Json *options = render_options(plan(), app.lens);
    display_slices(options, camera);
    drop(options);
    Job job = {.width = app.width, .height = app.height};
    bool ortho = is(camera, "kind", "orthographic"), walk = app.view == WALK_VIEW,
         overview = app.view == FLOOR_VIEW;
    aim(&job, vector3(get(camera, "position")), vector3(get(camera, "target")), num(camera, "fov"), ortho);
    Ray ray = primary(&job, x + .5, y + .5);
    double factor = fmax(.001, dot3(job.lens.forward, ray.dir)), far0 = fmax(1600, 4 * app.distance);
    PointerRay pick0 = {ray, far0 / factor, (ortho ? -far0 : near_plane(walk, app.distance, camera)) / factor,
                        0};
    MaterialBook book = {0};
    Scene scene = {app.lib,  plan(),        closest_model, &pick0, false, walk, overview ? level_id() : NULL,
                   overview, closest_model, &book};
    scene.framing = app.view == FRAME_VIEW;
    scene.xray = app.mep_xray && !scene.framing;
    pick0.far_clip = pick0.distance;
    if (select_member)
        scene.drawing_member = &pick0.member;
    scene.camera = v(job.lens.eye.x, job.lens.eye.z);
    scene.camera_known = true;
    draw_ground(&scene, camera, app.level, walk);
    build_view(&scene, camera);
    drop(camera);
    bool success = (pick0.surface & SURFACE_CODE) != 0 && SURFACE_INDEX(pick0.surface) < book.count;
    if (pick0.wood && select_member) {
        V3 pos = plus(ray.origin, times(ray.dir, pick0.distance));
        *picked = (PaintHit){.owner = timber_pick(&pick0.nearest),
                             .level = pick0.nearest.level,
                             .room = -1,
                             .normal = pick0.normal,
                             .at = {pos.x, pos.z},
                             .elevation = pos.y,
                             .distance = pick0.distance};
        success = picked->owner != NULL;
    } else if (success) {
        FinishRef *r = book.refs + SURFACE_INDEX(pick0.surface);
        V3 position = plus(ray.origin, times(ray.dir, pick0.distance));
        *picked =
            (PaintHit){.owner = r->owner, .level = r->level, .at = {position.x, position.z}, .room = r->room};
        picked->elevation = position.y;
        picked->molding = r->molding;
        picked->source = r->map >= 0 ? book.maps[r->map].def : NULL;
        picked->distance = pick0.distance;
        picked->normal = pick0.normal;
        strcpy(picked->slot, r->slot);
        bool is_ground = !r->owner && SAME(r->slot, "ground");
        if (!is_ground && r->room < 0 && r->level) {
            Faces f = detect(plan(), id(r->level));
            if (SAME(r->slot, "left") || SAME(r->slot, "right"))
                picked->room = side_room(&f, r->owner, SAME(r->slot, "left"), picked->at);
            else
                picked->room = room_at(&f, get(r->owner, "x") ? xy(r->owner) : picked->at);
            free_faces(&f);
        }
        success = picked->level && (r->owner || picked->room >= 0 || is_ground);
    }
    free_material_book(&book);
    return success;
}
bool view_surface(int x, int y, PaintHit *picked) {
    return model_pick(x, y, picked, false);
}
bool model_selection(int x, int y, bool extend) {
    Json *o = room_card_hit(x, y);
    PaintHit hit = {0};
    if (!o && model_pick(x, y, &hit, true))
        o = hit.owner;
    if (o && o != app.preview_member && (!*entity_group(plan(), o) || item_locked(o)))
        o = NULL;
    if (o && extend)
        toggle_selection(o);
    else if (!extend)
        select_one(o);
    app.picked_owner = o;
    app.picked_normal = v(hit.normal.x, hit.normal.z);
    update_ui();
    redraw();
    return o != NULL;
}
bool paint_model_hit(int x, int y) {
    PaintHit target;
    return view_surface(x, y, &target) && paint_hit(target);
}
static void walk_pose(Job *j, Route *r, double fraction) {
    V3 pos, target;
    route_pose(j->model, j->walk, r, fraction * r->duration, 1. / j->fps, &pos, &target);
    aim(j, pos, target, clamp(number(j->walk, "fov", number(camera_defaults(j->model), "fov", 55)), 10, 120),
        false);
}
static void trace_settings(Job *j, Json *options) {
    j->render = copy(options);
    display_slices(j->render, j->camera);
    V3 eye = vector3(get(j->camera, "position")), target = vector3(get(j->camera, "target")),
       forward = normalized(diff(target, eye));
    sky_build(&j->sky, plan(), j->render, j->camera, forward, true);
    j->sun = j->sky.key;
    j->day = j->sky.day;
    j->transmission = (int)clamp(number(options, "ptTransBounces", 8), 1, 30);
    j->reflect = option(options, "reflections", true);
    j->lamp_shadows = option(options, "shadows", true);
    j->opaque = flag(options, "opaqueGlass");
    j->shadow = j->sky.casts ? clamp(num(options, "shadowIntensity") * 1.8, 0, 1) : 0;
    j->only_backdrop = flag(options, "ptOnlyBackdrop");
    j->environment = number(options, j->sky.night ? "ptNightEnvironment" : "ptEnvironment", 1) * 1.6;
    j->lighting = number(options,
                         j->view == WALK_VIEW ? "interiorAmbient"
                         : j->sky.night       ? "nighttimeAmbient"
                                              : "daytimeAmbient",
                         1);
    j->tone = film_type(options);
    j->exposure *= number(options, "exposure", 1);
    j->hue_sin = sin(num(options, "hue") * RAD);
    j->hue_cos = cos(num(options, "hue") * RAD);
    j->saturation = number(options, "saturation", 1);
    j->brightness = number(options, "brightness", 1);
    j->denoising = option(options, "ptDenoise", true);
    if (flag(options, "dof"))
        j->aperture =
            .23622 / (tan(clamp(num(j->camera, "fov"), 5, 150) * .5 * RAD) * fmax(.5, num(options, "fStop")));
    j->focus = num(options, "focusDistance");
    if (!is(j->camera, "kind", "orthographic"))
        j->near_clip = near_plane(j->view == WALK_VIEW, app.distance, j->camera);
}
static bool trace_scene(Job *j, Scene *out, V3 eye, bool walk, bool movie) {
    Json *camera = j->camera;
    bool overview = j->view == FLOOR_VIEW && !movie;
    Scene scene = {app.lib,
                   j->model,
                   collect,
                   j,
                   j->view == FRAME_VIEW && !walk,
                   walk || j->view == WALK_VIEW,
                   overview ? id(at(get(j->model, "levels"), j->level)) : NULL,
                   overview,
                   glass,
                   &j->book};
    scene.ground = j->ground;
    scene.camera = v(eye.x, eye.z);
    scene.camera_known = true;
    if (!j->only_backdrop)
        draw_ground(&scene, movie ? NULL : camera, j->level, scene.ceilings);
    build_view(&scene, movie ? NULL : camera);
    if (!j->count || j->cancel || j->failed)
        return false;
    j->tree = resize(NULL, 2 * (size_t)j->count * sizeof(Branch));
    build_tree(j, 0, j->count, 0);
    if (j->cancel)
        return false;
    j->strips =
        !movie && j->command != R_PBR && !is(j->options, "format", "webp") && !flag(j->options, "alpha");
    j->output_end = j->rows = j->height;
    j->capacity_rows = j->strips ? image_strip(j->width, j->height) + 4 : j->height;
    if (j->capacity_rows > j->height)
        j->capacity_rows = j->height;
    size_t capacity = (size_t)j->width * j->capacity_rows;
    j->pixels = resize(NULL, capacity * sizeof(uint32_t));
    if (!movie && (j->samples > 1 || j->command == R_PBR) && j->bounces && j->denoising)
        j->surfaces = calloc(capacity, sizeof(uint32_t));

    *out = scene;
    return true;
}
static void auto_focus(Job *j) {
    if (j->focus > 0 || j->aperture <= 0)
        return;
    double distance = 1e8;
    Ray mid = primary(j, j->width * .5, j->height * .5);
    j->focus = hit(j, mid, &distance, false) ? distance : 180;
}
static void trace_free(Job *j) {
    free(j->pixels);
    free(j->filtered);
    free(j->surfaces);
    free(j->faces);
    free(j->tree);
    free(j->radiance);
    free(j->front);
    free_material_book(&j->book);
    sky_free(&j->sky);
    drop(j->render);
}
static bool draw_sequence(Job *j, Route *route) {
    bool movie = j->command == WALK_FILE || j->command == ORBIT_FILE;
    bool walk = j->command == WALK_FILE;
    if (walk && !path_curve(j->walk, route))
        return false;
    if (walk)
        route_heights(j->model, j->walk, route);
    Json *opt = j->options;
    double duration = walk ? route->duration : number(opt, "duration", 10);
    if (movie && (!(duration > 0) || duration > 300 || duration * j->fps > 18000))
        return false;
    int frames = movie ? (int)fmax(2, round(duration * j->fps) + (walk && !route->closed ? 1 : 0)) : 1;
    if (frames > 18000)
        frames = 18000;
    InterlockedExchange(&j->frames, frames);
    Json *camera = j->camera;
    V3 eye = vector3(get(camera, "position")), target = vector3(get(camera, "target"));
    bool ortho = is(camera, "kind", "orthographic");
    double fov = num(camera, "fov");
    if (j->command == ORBIT_FILE && j->view == WALK_VIEW) {
        Bounds b = bounds(j->model, NULL);
        V center = mul(add(b.lo, b.hi), .5);
        double size = fmax(180, dist(b.lo, b.hi));
        target = (V3){center.x, 45, center.y};
        eye = plus(target, (V3){0, size * .5, size * 1.2});
    }
    Scene scene;
    if (!trace_scene(j, &scene, eye, walk, movie))
        return false;
    Movie *stream = movie ? movie_begin(j->path, j->width, j->height, j->fps, text(opt, "quality")) : NULL;
    if (movie && !stream)
        return false;
    bool ok = true;
    for (int i = 0; i < frames && !j->cancel && ok; i++) {
        if (walk)
            walk_pose(j, route, (double)i / (route->closed ? frames : frames > 1 ? frames - 1 : 1));
        else {
            V3 pos = eye;
            if (movie) {
                V d = rotate(v(eye.x - target.x, eye.z - target.z), 2 * PI * i / frames);
                pos.x = target.x + d.x;
                pos.z = target.z + d.y;
            }
            aim(j, pos, target, fov, ortho);
        }
        if (movie && flag(j->render, "sunFollowsCamera")) {
            render_sun(j->render, j->model, j->lens.forward, &j->sun, &j->sky.tint);
            j->sky.sun = j->sun;
        }
        auto_focus(j);
        if (scene.turning_plants && movie) {
            V target_eye = v(j->lens.eye.x, j->lens.eye.z);
            if (dist(scene.camera, target_eye) > .001) {
                for (int k = 0; k < j->count; k++) {
                    Facet *f = j->faces + k;
                    if (!f->image)
                        continue;
                    V center = xy(j->book.refs[f->image - 1].owner);
                    V next_dir = sub(target_eye, center);
                    if (length(next_dir) < .00001)
                        continue;
                    V old_dir = sub(scene.camera, center);
                    double prior = length(old_dir) > 1e-5 ? atan2(-old_dir.x, old_dir.y)
                                                          : num(j->book.refs[f->image - 1].owner, "rotation");
                    double turn = atan2(-next_dir.x, next_dir.y) - prior;
                    V3 *parts[] = {&f->p, &f->ab, &f->ac};
                    for (int u = 0; u < 3; u++) {
                        V pivot = u == 0 ? center : v(0, 0);
                        V point0 = add(pivot, rotate(sub(v(parts[u]->x, parts[u]->z), pivot), turn));
                        parts[u]->x = point0.x;
                        parts[u]->z = point0.y;
                    }
                }
                scene.camera = target_eye;
                j->branches = 0;
                build_tree(j, 0, j->count, 0);
                if (j->cancel)
                    break;
            }
        }
        if (!scene.framing && interior_lights(j->model, walk ? WALK_VIEW : j->view))
            collect_lamps(j->model, j->lens.eye, &j->lights, light_limit(j->model));
        if (!movie)
            meter_scene(j);
        if (j->strips)
            return !j->cancel &&
                   save_image_rows(j->path, j->width, j->height, j->options, trace_rows, j, &j->cancel);
        render_frame(j);
        if (movie && !j->cancel)
            ok = movie_frame(stream, j->pixels);
    }
    if (stream)
        return movie_end(stream, ok && !j->cancel);
    denoise(j);
    if (j->cancel)
        return false;
    FileOutput out;
    FILE *f = begin_output(&out, j->path);
    return f &&
           end_output(&out, encode_pixels(f, (BYTE *)j->pixels, j->width, j->height, j->options) && !j->cancel);
}

/* The UI thread snapshots the model, camera and lighting before the
   worker starts. Only the finished display buffer crosses threads. */
static Job *live;
static uint64_t last_signature;
static ULONGLONG last_move;
static LONG last_sample;

static unsigned __stdcall progressive(void *arg) {
    Job *j = arg;
    int n = j->width * j->height;
    meter_scene(j);
    for (j->sample = 0; j->sample < j->limit && !j->cancel; j->sample++) {
        j->completed = 0;
        render_frame(j);
        if (j->cancel)
            break;
        if (j->surfaces)
            denoise(j);
        if (j->cancel)
            break;
        AcquireSRWLockExclusive(&j->lock);
        for (int i = 0; i < n; i++) {
            uint32_t pixel = j->pixels[i];
            j->front[i] = 0xff000000u | (pixel & 0xff00) | ((pixel >> 16) & 255) | ((pixel & 255) << 16);
        }
        InterlockedExchange(&j->published, j->sample + 1);
        ReleaseSRWLockExclusive(&j->lock);
    }
    return 0;
}
static void end_preview(Job *j) {
    if (!j)
        return;
    if (j->worker) {
        InterlockedExchange(&j->cancel, 1);
        WaitForSingleObject(j->worker, INFINITE);
        CloseHandle(j->worker);
    }
    trace_free(j);
    drop(j->camera);
    terrain_free(j->ground);
    drop(j->model);
    free(j);
}
void preview_stop(void) {
    if (!last_signature && !live)
        return;
    if (app.main)
        KillTimer(app.main, 7);
    end_preview(live);
    live = NULL;
    last_sample = 0;
    last_move = 0;
    last_signature = 0;
}
static Job *begin_preview(Json *o, Json *camera, bool single) {
    Job *j = calloc(1, sizeof *j);
    if (!j)
        return NULL;
    double scale = fmin(1, sqrt((single ? 4194304. : 1600000.) / (app.width * (double)app.height)));
    j->width = (int)fmax(1, round(app.width * scale));
    j->height = (int)fmax(1, round(app.height * scale));
    j->command = R_PBR;
    j->view = app.view;
    j->level = app.level;
    j->samples = 1;
    j->bounces = (int)clamp(num(o, "ptBounces"), 1, 20);
    j->limit = (int)clamp(num(o, "ptMaxSamples"), 1, single ? 4 : 100000);
    j->model = copy(plan());
    j->ground = terrain_field(plan());
    j->camera = copy(camera);
    j->exposure = 1;
    V3 eye = vector3(get(camera, "position")), target = vector3(get(camera, "target"));
    trace_settings(j, o);
    Scene scene;
    if (!trace_scene(j, &scene, eye, false, false)) {
        end_preview(j);
        return NULL;
    }
    aim(j, eye, target, num(camera, "fov"), false);
    auto_focus(j);
    if (!scene.framing && interior_lights(plan(), app.view))
        collect_lamps(j->model, eye, &j->lights, light_limit(j->model));
    size_t n = (size_t)j->width * j->height;
    j->front = resize(NULL, n * sizeof(uint32_t));
    j->radiance = calloc(n * 3, sizeof(float));
    if (!j->radiance) {
        end_preview(j);
        return NULL;
    }
    InitializeSRWLock(&j->lock);
    j->worker = (HANDLE)_beginthreadex(NULL, 0, progressive, j, 0, NULL);
    if (!j->worker) {
        end_preview(j);
        return NULL;
    }
    return j;
}
void preview_timer(void) {
    if (app.printing || !last_signature)
        return;
    if (app.view == PLAN_VIEW && !app.tiled) {
        preview_stop();
        return;
    }
    if (!live || live->published != last_sample) {
        if (live)
            last_sample = live->published;
        if (app.gl)
            InvalidateRect(app.gl, NULL, FALSE);
        if (live && app.view != PLAN_VIEW)
            status();
    }
    if (live && last_sample >= live->limit && app.main)
        KillTimer(app.main, 7);
}
static bool show_preview(Job *j) {
    if (!j || !j->published)
        return false;
    AcquireSRWLockShared(&j->lock);
    show_pixels(j->front, j->width, j->height, (double)app.width / j->width, -(double)app.height / j->height);
    ReleaseSRWLockShared(&j->lock);
    return true;
}
bool tracing_view(void) {
    return live != NULL;
}
static uint64_t preview_key(Json *o, Json *camera) {
    uint64_t key = json_stamp(json_stamp(drawing_revision(&app.doc), camera), o);
    key = json_stamp(key, get(app.prefs, "lighting"));
    const int fields[] = {app.width, app.height, app.view, app.level, app.lights_mode};
    key = (key ^ app.doc.instance) * UINT64_C(1099511628211);
    for (int i = 0; i < COUNT(fields); i++)
        key = (key ^ (uint32_t)fields[i]) * UINT64_C(1099511628211);
    return key ? key : 1;
}
int trace_progress(void) {
    return live && app.view == live->view && app.level == live->level ? (int)live->published : 0;
}
int trace_samples(void) {
    if (!live || !live->published || app.view != live->view || app.level != live->level)
        return 0;
    Json *camera = node(OBJECT), *o = render_options(plan(), app.lens);
    capture_camera(camera);
    display_slices(o, camera);
    V3 sun, tint0;
    render_sun(o, plan(), live->lens.forward, &sun, &tint0);
    bool current = preview_key(o, camera) == last_signature;
    drop(camera);
    drop(o);
    return current ? (int)live->published : 0;
}
bool save_live_preview(const wchar_t *path, Json *options) {
    int w = app.width, h = app.height;
    if (!trace_samples() || w < 1 || w > 8192 || h < 1 || h > 8192 || (size_t)w * h > 16777216)
        return false;
    uint32_t *pixels = malloc((size_t)w * h * sizeof *pixels);
    if (!pixels)
        return false;
    AcquireSRWLockShared(&live->lock);
    for (int y = 0; y < h; y++) {
        const uint32_t *row = live->front + ((2 * y + 1) * live->height / (2 * h)) * live->width;
        for (int x = 0; x < w; x++) {
            uint32_t v0 = row[(2 * x + 1) * live->width / (2 * w)];
            pixels[y * w + x] = (v0 & 0xff00) | ((v0 >> 16) & 255) | ((v0 & 255) << 16);
        }
    }
    ReleaseSRWLockShared(&live->lock);
    bool ok = save_picture(path, (BYTE *)pixels, w, h, options);
    free(pixels);
    return ok;
}
bool preview_trace(Json *o, Json *camera, ULONGLONG now) {
    if (app.width <= 0 || app.height <= 0 || !camera || !o)
        return false;
    if (app.printing || !app.main) {
        Job *single = begin_preview(o, camera, true);
        if (!single)
            return false;
        WaitForSingleObject(single->worker, INFINITE);
        bool displayed = show_preview(single);
        end_preview(single);
        return displayed;
    }
    uint64_t signature = preview_key(o, camera);
    if (signature != last_signature) {
        preview_stop();
        last_signature = signature;
        last_move = now;
        if (!SetTimer(app.main, 7, 90, NULL))
            preview_stop();
        return false;
    }
    if (!live && now - last_move >= 160 && !app.drag && !app.spin) {
        live = begin_preview(o, camera, false);
        if (!live)
            KillTimer(app.main, 7);
    }
    return show_preview(live);
}

static unsigned __stdcall run_job(void *data) {
    Job *j = data;
    Route r = {0};
    j->success = draw_sequence(j, &r);
    release_route(&r);
    trace_free(j);
    return 0;
}
static INT_PTR CALLBACK progress(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    Job *j = (Job *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        j = (Job *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        if (SetTimer(h, 1, 100, NULL))
            j->worker = (HANDLE)_beginthreadex(NULL, 0, run_job, j, 0, NULL);
        if (!j->worker)
            EndDialog(h, 0);
        return TRUE;
    }
    if (!j)
        return FALSE;
    if (msg == WM_TIMER) {
        if (WaitForSingleObject(j->worker, 0) == WAIT_OBJECT_0) {
            KillTimer(h, 1);
            EndDialog(h, IDOK);
        } else if (j->completed && !j->cancel) {
            wchar_t caption[128];
            int total = j->frames * j->height;
            int percent = (int)(j->completed * 100LL / total);
            swprintf(caption, COUNT(caption), L"%d x %d pixels, %d%% complete", j->width, j->height, percent);
            SetDlgItemTextW(h, 10, caption);
            SendDlgItemMessageW(h, 11, PBM_SETPOS, (WPARAM)percent, 0);
        }
        return TRUE;
    }
    if (msg == WM_CLOSE || (msg == WM_COMMAND && LOWORD(wp) == IDCANCEL)) {
        InterlockedExchange(&j->cancel, 1);
        EnableWindow(GetDlgItem(h, IDCANCEL), FALSE);
        SetDlgItemTextW(h, 10, L"Stopping...");
        return TRUE;
    }
    return FALSE;
}
static bool whole(double n, int lo, int hi) {
    return n >= lo && n <= hi && n == floor(n);
}
bool render_media(const wchar_t *path, int command, Json *opt, Json *walk) {
    bool movie = command == ORBIT_FILE || command == WALK_FILE, pan = command == PANORAMA_FILE;
    double w = num(opt, "width"), h = pan ? w / 2 : num(opt, "height"), samples = number(opt, "samples", 1);
    double bounces = number(opt, "bounces", 0), fps = number(opt, "fps", 24), ev = num(opt, "exposure");
    int minimum = command == R_EXPORT ? 16 : 64;
    if (!whole(w, minimum, movie ? 4096 : 8192) || !whole(h, minimum, movie ? 4096 : 8192) ||
        w * h > (movie ? 4096 * 2304
                 : pan ? 8192 * 4096
                       : 16777216) ||
        !whole(samples, 1, command == R_EXPORT ? 100000 : 256) || !whole(bounces, 0, 20) ||
        !whole(fps, 1, 60) || fabs(ev) > 10 || (movie && (((int)w | (int)h) & 1)))
        return false;
    Job job = {.command = command,
               .path = path,
               .options = opt,
               .walk = walk,
               .camera = node(OBJECT),
               .model = copy(plan()),
               .view = app.view,
               .level = app.level,
               .width = (int)w,
               .height = (int)h,
               .samples = (int)samples,
               .bounces = (int)bounces,
               .fps = (int)fps,
               .exposure = exp2(ev)};
    Json *recent = pan && app.view == PLAN_VIEW ? recent_camera_pose() : NULL;
    if (recent && camera_usable(recent) && !is(recent, "kind", "orthographic")) {
        merge_fields(job.camera, recent);
        job.view = camera_view_kind(recent);
        Json *levels = get(job.model, "levels");
        EACH (levels, i)
            if (is(recent, "levelId", id(at(levels, i))))
                job.level = i;
    } else
        capture_camera(job.camera);
    job.ground = terrain_field(plan());
    Json *options = render_options(plan(), recent ? job.camera : app.lens);
    trace_settings(&job, options);
    drop(options);
    if (!app.main)
        run_job(&job);
    else {
        native_dialog(app.instance, MAKEINTRESOURCEW(204), app.main, progress, (LPARAM)&job);
        if (job.worker) {
            WaitForSingleObject(job.worker, INFINITE);
            CloseHandle(job.worker);
        } else
            trace_free(&job);
    }
    drop(job.camera);
    terrain_free(job.ground);
    drop(job.model);
    return job.success || job.cancel;
}

static Json *new_route(void) {
    Json *walk = node(OBJECT);
    put(walk, "points", node(ARRAY));
    char name[64];
    Json *paths = get(plan(), "walkPaths");
    int n = count(paths);
    bool *used = calloc((size_t)n + 1, sizeof *used);
    int next = 1;
    if (used) {
        EACH (paths, i) {
            const char *s = text(at(paths, i), "name");
            if (strncmp(s, "Path ", 5) || s[5] < '1' || s[5] > '9')
                continue;
            char *end;
            long v0 = strtol(s + 5, &end, 10);
            if (!*end && v0 > 0 && v0 <= n)
                used[v0] = true;
        }
        while (next <= n && used[next])
            ++next;
        free(used);
    } else
        next = n + 1;
    snprintf(name, sizeof name, "Path %d", next);
    setstr(walk, "name", name);
    setstr(walk, "levelId", level_id());
    Json *defaults = camera_defaults(plan());
    setnum(walk, "eyeHeight", number(defaults, "pathEyeHeight", 60));
    setnum(walk, "speed", number(defaults, "pathSpeed", 36));
    setnum(walk, "fov", number(defaults, "fov", 55));
    setnum(walk, "pitch", 0);
    return walk;
}
void walk_click(V q) {
    if (!app.draft_path)
        app.draft_path = new_route();
    Json *a = get(app.draft_path, "points");
    int n = count(a);
    if (n >= 4096) {
        notice(L"A walkthrough can have up to 4,096 points.");
        return;
    }
    if (n >= 3 && dist(q, xy(at(a, 0))) * tool_zoom() < 8) {
        setbool(app.draft_path, "closed", true);
        media_command(WALK_PATH);
        return;
    }
    if (!n || dist(q, xy(at(a, n - 1))) > 1)
        push(a, point(q));
    app.end = q;
    redraw();
}
bool walk_draft_key(int key) {
    if (app.view != PLAN_VIEW || app.tool != WALK_PATH || !app.draft_path)
        return false;
    if (key == VK_RETURN)
        media_command(WALK_PATH);
    else if (key == VK_ESCAPE || key == VK_BACK) {
        Json *a = get(app.draft_path, "points");
        if (key == VK_BACK)
            remove_at(a, count(a) - 1);
        app.walk_click_valid = false;
        if (key == VK_ESCAPE || !count(a))
            cancel_drag();
        else
            pointer_motion(app.mouse, 0);
        redraw();
        status();
    } else
        return false;
    return true;
}
/* Keep the CAD drawing intact. Join matching endpoints in either direction. */
Json *selected_path(void) {
    int n = selection_count();
    if (!n || n > 4095)
        return NULL;
    V *chain = resize(NULL, 8192 * sizeof(V));
    bool used[4096] = {0};
    int a = 4096, b = a;
    bool closed = false;
    for (int k = 0; k < n; k++) {
        bool found = false;
        for (int i = 0; i < n; i++) {
            if (used[i])
                continue;
            Json *o = selected_at(i), *list = get(o, "pts");
            int len = count(list);
            if (!here(o) || (!is(o, "kind", "line") && !is(o, "kind", "polyline")) || len < 2 ||
                len + b - a - (k ? 1 : 0) > 4096 || (flag(o, "closed") && n != 1))
                goto invalid;
            V start = xy(at(list, 0)), end = xy(at(list, len - 1));
            bool prepend = false, reverse = false;
            if (k) {
                if (dist(chain[b - 1], start) <= .5)
                    reverse = false;
                else if (dist(chain[b - 1], end) <= .5)
                    reverse = true;
                else if (dist(chain[a], end) <= .5)
                    prepend = true;
                else if (dist(chain[a], start) <= .5)
                    prepend = reverse = true;
                else
                    continue;
            }
            for (int z = k ? 1 : 0; z < len; z++) {
                V pt0 = xy(at(list, reverse != prepend ? len - z - 1 : z));
                if (prepend)
                    chain[--a] = pt0;
                else
                    chain[b++] = pt0;
            }
            closed = flag(o, "closed");
            used[i] = found = true;
            break;
        }
        if (!found)
            goto invalid;
    }
    if (b - a > 2 && dist(chain[a], chain[b - 1]) <= .5) {
        closed = true;
        b--;
    }
    Json *walk = new_route();
    Json *points = get(walk, "points");
    for (int i = a; i < b; i++)
        push(points, point(chain[i]));
    free(chain);
    setbool(walk, "closed", closed);
    return walk;
invalid:
    free(chain);
    return NULL;
}
typedef struct {
    DialogLayout layout;
    Json *paths;
    Route route;
    int index, command, ticks;
    bool changed, playing;
    double duration, elapsed, offset;
    ULONGLONG start;
} Preview;
static void pause_path(HWND h, Preview *p) {
    KillTimer(h, 1);
    SetDlgItemTextW(h, 17, L"Preview");
    p->playing = false;
}
static void seek_path(HWND h, Preview *p, double seconds) {
    p->elapsed = clamp(seconds, 0, p->duration);
    wchar_t value[128] = L"";
    if (p->duration > 0) {
        int frame = nearest_walk_key(&p->route, p->elapsed);
        swprintf(value, COUNT(value), L"Point %d    %.2f s", frame + 1, p->elapsed);
        SendDlgItemMessageW(h, 15, TBM_SETPOS, TRUE, (LPARAM)round(p->elapsed * p->ticks / p->duration));
    } else
        SendDlgItemMessageW(h, 15, TBM_SETPOS, TRUE, 0);
    SetDlgItemTextW(h, 23, value);
    InvalidateRect(GetDlgItem(h, 14), NULL, FALSE);
}
static void preview_path(HWND h, Preview *p, int index) {
    pause_path(h, p);
    p->index = index;
    release_route(&p->route);
    Json *walk = at(p->paths, index);
    bool ready = walk && path_curve(walk, &p->route);
    if (ready)
        route_heights(plan(), walk, &p->route);
    p->duration = ready ? p->route.duration : 0;
    wchar_t value[256] = L"No usable path";
    if (ready) {
        char len[64];
        plan_length(len, p->route.length, plan());
        wchar_t width[96];
        wide(width, COUNT(width), len);
        swprintf(value, COUNT(value), L"%.2f seconds, %ls%ls", p->duration, width,
                 p->duration > 300 ? L"\nVideo limit is 5 minutes." : L"");
    }
    SetDlgItemTextW(h, 16, value);
    Json *source = walk ? find_id(get(plan(), "walkPaths"), id(walk)) : NULL;
    bool editable = source && !item_locked(source);
    for (int i = 12; i <= 22; i++)
        if (i != 14 && i != 16)
            EnableWindow(GetDlgItem(h, i),
                         i <= 13 ? editable
                                 : ready && (i != 18 || p->duration <= 300) && (i != 19 || editable));
    p->ticks = (int)fmax(1000, ceil(p->duration * 100));
    SendDlgItemMessageW(h, 15, TBM_SETRANGEMAX, FALSE, p->ticks);
    SendDlgItemMessageW(h, 15, TBM_CLEARTICS, FALSE, 0);
    if (ready)
        for (int i = 1; i + 1 < p->route.controls; i++) {
            Key k = p->route.keys[i];
            if (count(get(k.point, "key")))
                SendDlgItemMessageW(h, 15, TBM_SETTIC, 0, (LPARAM)round(k.arrival * p->ticks / p->duration));
        }
    int preferred = p->command != WALK_PLAY || flag(app.prefs, "recordPath") ? 18 : 20;
    if (!IsWindowEnabled(GetDlgItem(h, preferred)))
        preferred = IDOK;
    SendMessageW(h, DM_SETDEFID, preferred, 0);
    seek_path(h, p, 0);
}
static void path_list(HWND h, Preview *p, int index) {
    SendDlgItemMessageW(h, 10, LB_RESETCONTENT, 0, 0);
    Json *levels = get(plan(), "levels");
    EACH (p->paths, i) {
        Json *walk = at(p->paths, i);
        wchar_t name[512], floor0[256], label[800];
        wide(name, COUNT(name), text(walk, "name"));
        wide(floor0, COUNT(floor0), text(find_id(levels, text(walk, "levelId")), "name"));
        swprintf(label, COUNT(label), L"%ls%ls%ls", name, *floor0 ? L"   /   " : L"", floor0);
        SendDlgItemMessageW(h, 10, LB_ADDSTRING, 0, (LPARAM)label);
    }
    if (index >= count(p->paths))
        index = count(p->paths) - 1;
    SendDlgItemMessageW(h, 10, LB_SETCURSEL, (WPARAM)index, 0);
    preview_path(h, p, index);
}
static void edit_key(HWND h, Preview *p, Json *walk) {
    if (!walk || !p->duration)
        return;
    pause_path(h, p);
    int closest0 = nearest_walk_key(&p->route, p->elapsed);
    if (walk_frame_editor(h, walk, &p->route, closest0)) {
        p->changed = true;
        preview_path(h, p, p->index);
        if (p->duration > 0 && closest0 < p->route.controls)
            seek_path(h, p, p->route.keys[closest0].arrival);
    }
}
static INT_PTR CALLBACK paths_dialog(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    Preview *p = (Preview *)GetWindowLongPtrW(h, DWLP_USER);
    if (msg == WM_INITDIALOG) {
        static const DialogAnchor anchors[] = {{10, GROW_Y},
                                               {12, MOVE_Y},
                                               {13, MOVE_Y},
                                               {14, GROW_X | GROW_Y},
                                               {15, GROW_X | MOVE_Y},
                                               {16, MOVE_Y},
                                               {17, MOVE_Y},
                                               {18, MOVE_Y},
                                               {19, MOVE_Y},
                                               {20, MOVE_Y},
                                               {21, MOVE_Y},
                                               {22, MOVE_Y},
                                               {23, GROW_X | MOVE_Y},
                                               {IDOK, MOVE_X | MOVE_Y},
                                               {IDCANCEL, MOVE_X | MOVE_Y}};
        p = (Preview *)lp;
        SetWindowLongPtrW(h, DWLP_USER, lp);
        init_dialog_layout(h, &p->layout, anchors, COUNT(anchors));
        Json *selection = find_id(get(plan(), "walkPaths"), id(app.sel));
        Json *active = p->command == WALK_FILE ? walk_panel_path() : selection;
        if (!active)
            active = selection ? selection : walk_panel_path();
        int index = -1;
        EACH (p->paths, i) {
            Json *walk = at(p->paths, i);
            if (active && is(walk, "id", id(active))) {
                index = i;
                break;
            }
            if (index < 0 && is(walk, "levelId", level_id()))
                index = i;
        }
        path_list(h, p, index >= 0 ? index : 0);
        return TRUE;
    }
    if (!p)
        return FALSE;
    if (size_dialog(h, &p->layout, msg, wp, lp))
        return TRUE;
    Json *walk = at(p->paths, p->index);
    if (msg == WM_DRAWITEM && wp == 14) {
        DRAWITEMSTRUCT *draw = (DRAWITEMSTRUCT *)lp;
        theme_fill(draw->hDC, &draw->rcItem, ui_palette.field);
        if (p->duration > 0) {
            Json *camera = walk_camera(walk, &p->route, p->elapsed);
            draw_camera(draw->hDC, draw->rcItem, camera);
            drop(camera);
        }
        return TRUE;
    }
    if (msg == WM_TIMER && wp == 1 && p->playing) {
        double t = p->offset + (double)(GetTickCount64() - p->start) * .001;
        seek_path(h, p, t);
        if (t >= p->duration)
            pause_path(h, p);
        return TRUE;
    }
    if (msg == WM_HSCROLL) {
        pause_path(h, p);
        seek_path(h, p, SendDlgItemMessageW(h, 15, TBM_GETPOS, 0, 0) * p->duration / p->ticks);
        return TRUE;
    }
    if (msg == WM_CLOSE) {
        EndDialog(h, IDCANCEL);
        return TRUE;
    }
    if (msg != WM_COMMAND)
        return FALSE;
    if ((LOWORD(wp) == 12 || LOWORD(wp) == 13 || LOWORD(wp) == 19) &&
        !IsWindowEnabled(GetDlgItem(h, LOWORD(wp))))
        return TRUE;
    switch (LOWORD(wp)) {
    case 10:
        if (HIWORD(wp) == LBN_SELCHANGE)
            preview_path(h, p, ListBox_GetCurSel(GetDlgItem(h, 10)));
        else if (HIWORD(wp) == LBN_DBLCLK)
            SendMessageW(h, WM_COMMAND, 12, 0);
        break;
    case 12:
        if (walk) {
            pause_path(h, p);
            Json *edit = copy(walk);
            if (path_spec(h, edit)) {
                drop(walk);
                p->paths->child[p->index] = edit;
                p->changed = true;
                path_list(h, p, p->index);
            } else
                drop(edit);
        }
        break;
    case 13:
        if (walk) {
            pause_path(h, p);
            remove_at(p->paths, p->index);
            p->changed = true;
            path_list(h, p, p->index);
        }
        break;
    case 17:
        if (p->playing)
            pause_path(h, p);
        else if (p->duration > 0 && SetTimer(h, 1, 33, NULL)) {
            if (p->elapsed >= p->duration)
                seek_path(h, p, 0);
            p->offset = p->elapsed;
            p->start = GetTickCount64();
            p->playing = true;
            SetDlgItemTextW(h, 17, L"Pause");
        }
        break;
    case 19:
        edit_key(h, p, walk);
        break;
    case 21:
    case 22:
        pause_path(h, p);
        if (p->duration > 0)
            seek_path(h, p, adjacent_walk_key(&p->route, p->elapsed, LOWORD(wp) == 21));
        break;
    case 18:
    case 20:
        if (!IsWindowEnabled(GetDlgItem(h, LOWORD(wp))))
            return TRUE;
        // Fall through.
    case IDOK:
    case IDCANCEL:
        EndDialog(h, LOWORD(wp));
        break;
    default:
        return FALSE;
    }
    return TRUE;
}
static Json *choose_path(int cmd) {
    Json *paths = get(plan(), "walkPaths");
    if (!count(paths)) {
        if (native_prompt(app.main, L"There are no walkthrough paths. Draw a path on the floor plan now?",
                          L"Walkthrough Paths", MB_YESNO | MB_ICONQUESTION) == IDYES) {
            show_view(PLAN_VIEW);
            set_tool(WALK_PATH);
        }
        return NULL;
    }
    Preview p = {.paths = copy(paths), .command = cmd};
    INT_PTR result = native_dialog(app.instance, MAKEINTRESOURCEW(205), app.main, paths_dialog, (LPARAM)&p);
    release_route(&p.route);
    Json *walk = result == 18 || result == 20 ? copy(at(p.paths, p.index)) : NULL;
    if ((result == IDOK || walk) && p.changed && json_stamp(0, paths) != json_stamp(0, p.paths)) {
        select_one(NULL);
        put(plan(), "walkPaths", p.paths);
        changed(true);
    } else
        drop(p.paths);
    if (cmd == WALK_PLAY && walk && app.prefs) {
        setbool(app.prefs, "recordPath", result == 18);
        preferences_save();
    }
    if (walk && result == 20) {
        Json *opts = node(OBJECT);
        const Setting f[] = {{L"Playback", "loop", L"Repeat", CHECK_BOX, flag(walk, "closed")},
                             {L"Playback", "speed", L"Playback speed", REAL_VALUE, 1, .1, 16}};
        Inspector ui = {L"Play Walkthrough", opts, f, COUNT(f)};
        if (inspect_settings(&ui) &&
            !walk_play(walk, option(opts, "loop", flag(walk, "closed")), number(opts, "speed", 1)))
            notice(L"The route could not be played. Check the path length and speed.");
        drop(opts);
        drop(walk);
        return NULL;
    }
    return walk;
}
static void panorama_width(HWND h, Json *edits, void *context) {
    Json *initial = context;
    bool custom = is(get(edits, "size") ? edits : initial, "size", "custom");
    enable_inspector_field(h, "width", custom);
}
static bool still_options(Json *opt, bool panorama) {
    Json *pose = panorama && app.view == PLAN_VIEW ? recent_camera_pose() : app.lens;
    if (panorama && (orthographic_view() || is(pose, "kind", "orthographic"))) {
        notice(L"Use a perspective camera or Walkthrough view to export a 360 degree panorama.");
        return false;
    }
    double width = number(app.prefs, "panoSize", 4096);
    if (!whole(width, 128, 8192) || ((int)width & 1))
        width = 4096;
    Json *defaults = render_options(plan(), pose);
    setnum(opt, "samples", panorama ? 1 : clamp(num(defaults, "ptMaxSamples"), 1, 8));
    setnum(opt, "bounces", panorama ? 0 : clamp(number(defaults, "ptBounces", 2), 0, 20));
    drop(defaults);
    setstr(opt, "format", "png");
    Setting fields[7];
    int n = 0;
    if (panorama) {
        setstr(opt, "size",
               width == 2048   ? "2048"
               : width == 4096 ? "4096"
               : width == 8192 ? "8192"
                               : "custom");
        setnum(opt, "width", width);
        fields[n++] = (Setting){L"Image",
                                "size",
                                L"Panorama size",
                                CHOICE,
                                1,
                                0,
                                0,
                                "2048=2048 x 1024 (preview)|4096=4096 x 2048 (recommended)|8192=8192 x 4096 "
                                "(maximum)|custom=Custom size"};
        fields[n++] = (Setting){L"Image", "width", L"Custom width (even)", INTEGER, 4096, 128, 8192};
        fields[n++] = (Setting){L"Image", "_format", L"Output", READ_FIELD,
                                0,        0,         0,         "Spherical PNG, 2:1 for 360 degree viewers"};
    } else {
        setnum(opt, "width", 1280);
        setnum(opt, "height", 720);
        fields[n++] = (Setting){L"Image", "width", L"Width in pixels", INTEGER, 1280, 64, 8192};
        fields[n++] = (Setting){L"Image", "height", L"Height in pixels", INTEGER, 720, 64, 8192};
    }
    fields[n++] = (Setting){L"Image", "samples", L"Samples per pixel", INTEGER, 1, 1, 256};
    fields[n++] = (Setting){L"Image", "bounces", L"Light bounces", INTEGER, 0, 0, 20};
    fields[n++] = (Setting){L"Image", "exposure", L"Exposure", REAL_VALUE, 0, -10, 10};
    Inspector ui = {panorama ? L"Export 360 Panorama" : L"Path Traced Image",
                    opt,
                    fields,
                    n,
                    .context = opt,
                    .on_edit = panorama ? panorama_width : NULL};
    while (inspect_settings(&ui)) {
        if (panorama) {
            if (!is(opt, "size", "custom"))
                setnum(opt, "width", atoi(text(opt, "size")));
            if ((int)num(opt, "width") & 1) {
                notice(L"Enter an even panorama width so the height is exactly half the width.");
                continue;
            }
            if (app.prefs) {
                setnum(app.prefs, "panoSize", num(opt, "width"));
                preferences_save();
            }
        } else if (num(opt, "width") * num(opt, "height") > 16777216) {
            notice(L"Choose a size up to 16 megapixels.");
            continue;
        }
        return true;
    }
    return false;
}
void media_command(int cmd) {
    if (cmd == PATH_FROM_CAD || cmd == WALK_PATH) {
        Json *walk = cmd == WALK_PATH ? app.draft_path : selected_path();
        if (cmd == WALK_PATH) {
            app.draft_path = NULL;
            app.walk_click_valid = false;
            Json *pts = get(walk, "points");
            int prev = 0;
            for (int k = 1; k < count(pts);) {
                if (dist(xy(at(pts, prev)), xy(at(pts, k))) <= 2)
                    remove_at(pts, k);
                else
                    prev = k++;
            }
            if (count(pts) < 2) {
                drop(walk);
                redraw();
                return;
            }
        }
        if (!walk) {
            notice(L"Select one CAD polyline or a connected chain of CAD lines on this floor.");
            return;
        }
        if (!walk_curve(walk, NULL, NULL))
            notice(L"The path is too short or too long. Choose another route.");
        else if (cmd == WALK_PATH || path_spec(app.main, walk)) {
            Json *entry = create(plan(), "walkPaths", level_id());
            EACH (walk, i)
                put(entry, at(walk, i)->key, copy(at(walk, i)));
            select_one(entry);
            changed(true);
        }
        drop(walk);
        if (cmd == WALK_PATH)
            set_tool(SELECT_TOOL);
        return;
    }
    Json *walk = NULL;
    if (cmd == WALK_FILE || cmd == WALK_SELECTED_FILE || cmd == WALK_PLAY) {
        walk = choose_path(cmd);
        if (!walk)
            return;
        cmd = WALK_FILE;
    }
    bool video = cmd == WALK_FILE || cmd == ORBIT_FILE, pan = cmd == PANORAMA_FILE;
    Json *opt = node(OBJECT);
    wchar_t *path = file_buffer();
    if (video) {
        char name[1024];
        video_title(name, COUNT(name), cmd == ORBIT_FILE);
        if (video_options(opt, cmd) && video_path(path, opt, *text(walk, "name") ? text(walk, "name") : name) &&
            !render_media(path, cmd, opt, walk))
            notice(L"Could not save the video. Check the Windows encoder, file location and path. "
                   L"Videos are limited to 5 minutes or 512 MB.");
    } else {
        if (still_options(opt, pan) &&
            choose_picture_path(path, opt, NULL, pan ? "Panorama" : "Path Traced Image") &&
            !render_media(path, cmd, opt, NULL))
            notice(L"Could not save the image. Check the file location, model size and settings.");
    }
    free(path);
    drop(opt);
    drop(walk);
}
