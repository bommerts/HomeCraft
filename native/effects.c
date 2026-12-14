#include "desktop.h"
#include <process.h>

/* Pixel colors are kept in display RGB for the Windows bitmap and OpenGL
   previews. The path tracer converts the sampled sky to light intensity. */
static V3 rgb(uint32_t c) {
    return (V3){((c >> 16) & 255) / 255., ((c >> 8) & 255) / 255., (c & 255) / 255.};
}
static V3 mix(V3 a, V3 b, double t) {
    return plus(times(a, 1 - t), times(b, t));
}
static double sat(double x) {
    return x < 0 ? 0 : x > 1 ? 1 : x;
}
static uint32_t pack(V3 c) {
    return ((uint32_t)(sat(c.x) * 255 + .5) << 16) | ((uint32_t)(sat(c.y) * 255 + .5) << 8) |
           (uint32_t)(sat(c.z) * 255 + .5);
}
static uint32_t swap_rgb(uint32_t x) {
    return (x >> 16 & 255) | (x & 0xff00) | ((x & 255) << 16) | 0xff000000;
}
static double gray(V3 c) {
    return dot3(c, (V3){.2126, .7152, .0722});
}
static double smooth(double t) {
    t = sat(t);
    return t * t * (3 - 2 * t);
}
static double random_cell(int x, int y) {
    uint32_t n = (uint32_t)x * 0x1f123bb5u + (uint32_t)y * 0x05491333u;
    n = (n ^ (n >> 16)) * 0x7feb352du;
    n = (n ^ (n >> 15)) * 0x846ca68bu;
    return (n ^ (n >> 16)) / 4294967295.;
}
static double noise(double x, double y) {
    int ix = (int)floor(x), iy = (int)floor(y);
    double u = smooth(x - ix), v0 = smooth(y - iy);
    return (1 - v0) * ((1 - u) * random_cell(ix, iy) + u * random_cell(ix + 1, iy)) +
           v0 * ((1 - u) * random_cell(ix, iy + 1) + u * random_cell(ix + 1, iy + 1));
}
void sky_build(Sky *s, Json *p, Json *o, Json *cam, V3 forward, bool picture) {
    *s = (Sky){.clouds = num(o, "clouds"),
               .sphere = flag(o, "backdropSpherical"),
               .rotation = num(o, "backdropRotation") / 360};
    int solar = render_sun(o, p, forward, &s->sun, &s->tint);
    double elevation = solar < 0 ? -90 : asin(clamp(s->sun.y, -1, 1)) * 180 / PI;
    s->day = smooth((elevation + 6) / 14);
    if (get(cam, "section") && solar >= 0)
        s->day = 1;
    double north = num(get(o, "_location") ? get(o, "_location") : settings(p), "northAngle");
    double az = number(o, "moonAzimuth", -1);
    if (az < 0)
        az = atan2(s->sun.x, -s->sun.z) * 180 / PI - north + 180;
    s->moon = sun_vector(v(az, number(o, "moonElevation", 38)), north);
    double e = fmax(-.5, elevation);
    double air = 1 / (sin(e * PI / 180) + .50572 * pow(e + 6.07995, -1.6364)) - 1;
    double red = exp(-.055 * air), green = exp(-.105 * air), blue = exp(-.22 * air);
    double sun = 2.6 * smooth((elevation + 1.5) / 6.5) * (.45 + .55 * (red + green + blue) / 3);
    double moon = .14 * (1 - smooth((elevation + 8) / 5));
    s->night = moon > sun;
    s->intensity = s->night ? moon : sun;
    s->key = s->night ? s->moon : s->sun;
    s->casts = flag(o, "shadows") && s->key.y > .01 && !s->night;
    if (s->night)
        s->tint = (V3){.72, .78, .92};
    else {
        double scale = fmax(red, fmax(green, blue));
        s->tint = (V3){s->tint.x * red / scale, s->tint.y * .96 * green / scale, s->tint.z * .9 * blue / scale};
    }
    if (solar < 0)
        s->sun = (V3){0, -1, 0};
    double dusk = smooth(1 - elevation / 10), night = 1 - smooth((elevation + 10) / 8);
    s->zenith = mix(mix((V3){.53, .7, .88}, (V3){.29, .36, .55}, dusk), (V3){.03, .045, .09}, night);
    s->horizon = mix(mix((V3){.78, .86, .93}, (V3){.93, .66, .45}, dusk * smooth((elevation + 7) / 6)),
                     (V3){.07, .09, .15}, night);
    s->background = color(text(o, "backgroundColor"), pack(s->horizon));
    s->sky = is(o, "backdrop", "sky") && !is(cam, "kind", "orthographic");
    if (is(cam, "backdrop", "custom") || is(cam, "backdrop", "plan") || get(cam, "section")) {
        s->sky = false;
        s->background = is(cam, "backdrop", "custom") ? color(text(cam, "backdropColor"), 0xffffff) : 0xffffff;
        return;
    }
    if (picture && is(o, "backdrop", "image")) {
        Json *asset = find_id(get(p, "renderBackdrops"), text(o, "backdropImage"));
        if (asset)
            backdrop_image(s, asset);
    }
}
static V3 sky_sample(const Sky *s, uint32_t pixel) {
    if (!s->hdr)
        return rgb(pixel);
    int exponent = (int)(pixel >> 24);
    double k = exponent ? ldexp(1, exponent - 136) : 0;
    return times((V3){(pixel >> 16) & 255, (pixel >> 8) & 255, pixel & 255}, k);
}
static V3 sample_image(const Sky *s, double u, double v0) {
    if (!isfinite(u) || !isfinite(v0))
        return rgb(s->background);
    if (s->sphere)
        u -= floor(u);
    double x = s->sphere ? u * s->w - .5 : sat(u) * (s->w - 1), y = sat(v0) * (s->h - 1);
    if (x < 0)
        x += s->w;
    if (x >= s->w)
        x = 0;
    int a = (int)x, b = (int)y, c = a + 1 < s->w ? a + 1 : s->sphere ? 0 : a, d = b + 1 < s->h ? b + 1 : b;
    uint32_t *p = s->pixels;
    V3 result = mix(mix(sky_sample(s, p[b * s->w + a]), sky_sample(s, p[b * s->w + c]), x - a),
                    mix(sky_sample(s, p[d * s->w + a]), sky_sample(s, p[d * s->w + c]), x - a), y - b);
    return s->hdr ? (V3){sqrt(result.x), sqrt(result.y), sqrt(result.z)} : result;
}
V3 sky_color(const Sky *s, V3 ray, double u, double v0) {
    if (s->pixels) {
        if (s->sphere) {
            u = .5 + atan2(ray.x, -ray.z) / (2 * PI) + s->rotation;
            v0 = .5 - asin(clamp(ray.y, -1, 1)) / PI;
        }
        return sample_image(s, u, v0);
    }
    if (!s->sky)
        return rgb(s->background);
    double h = sqrt(sat(ray.y)), facing = sat(dot3(ray, s->sun)), moon = sat(dot3(ray, s->moon));
    V3 horizon = s->horizon;
    V3 top = s->zenith;
    double dusk = sat(1 - fabs(s->sun.y) * 5);
    horizon = mix(horizon, (V3){1, .52, .24}, dusk * (.28 + .65 * facing));
    V3 c = mix(horizon, top, h);
    if (ray.y < 0)
        c = mix(horizon, times((V3){.47, .52, .4}, .16 + .84 * s->day), sat(-ray.y * 24));
    else if (s->clouds > .01) {
        double k = 2.8 / (.11 + ray.y), x = ray.x * k, z = ray.z * k;
        double cover = .57 * noise(x, z) + .28 * noise(x * 2.25, z * 2.25) + .15 * noise(x * 5, z * 5);
        double alpha = smooth((cover + s->clouds * .6 - .77) * 6) * smooth(ray.y * 7);
        c = mix(c, times((V3){1, 1, 1}, (.64 + .36 * cover) * (.14 + .86 * s->day)), alpha * .95);
    }
    if (facing > .88 && s->sun.y > -.08) {
        double glow = pow(facing, 90) * .24 + pow(facing, 1800) * .45 + (facing > .999985 ? .9 : 0);
        c = plus(c, times((V3){1, .85, .59}, glow));
    }
    if (s->night && moon > .96)
        c = plus(c, times((V3){.86, .9, 1}, .17 * pow(moon, 350) + (moon > .99995 ? .9 : 0)));
    return c;
}
int film_type(Json *o) {
    return is(o, "toneMapping", "hable")     ? 1
           : is(o, "toneMapping", "agx")     ? 2
           : is(o, "toneMapping", "neutral") ? 3
                                             : 0;
}
static double hable(double x) {
    return (x * (.15 * x + .05) + .004) / (x * (.15 * x + .5) + .06) - .02 / .30;
}
double film_curve(double x, int tone) {
    x = clamp(x, 0, 100000);
    if (tone == 1)
        return sat(hable(x * 2) / hable(11.2));
    if (tone == 2) {
        double t = sat((log2(fmax(x, 1e-10)) + 12.47393) / 16.5), t2 = t * t, t4 = t2 * t2;
        return sat(15.5 * t4 * t2 - 40.14 * t4 * t + 31.96 * t4 - 6.868 * t2 * t + .4298 * t2 + .1191 * t -
                   .00232);
    }
    if (tone == 3)
        return x < .76 ? x : 1 - .0576 / (x - .52);
    return sat(x * (2.51 * x + .03) / (x * (2.43 * x + .59) + .14));
}

/* Reuse the compiled scene to reflect the actual rooms across flat mirrors.
   A texture is projected on the original triangles, preserving cutouts. */
typedef struct {
    V3 p[3];
} MirrorFace;
typedef struct {
    V3 normal;
    double k, area;
    MirrorFace *faces;
    int n, cap;
    GLuint texture;
} Mirror;
struct MirrorBook {
    Mirror items[32];
    int n;
};
bool mirror_surface(MaterialMap *map) {
    return map && ((map->metal >= .9 && map->rough <= .05 && map->opacity > .95) ||
                   is(map->def, "type", "mirror") || is(map->def, "id", "mirror"));
}
void mirrors_reset(void) {
    struct MirrorBook *book = app.mirrors;
    if (!book)
        return;
    for (int i = 0; i < book->n; i++)
        free(book->items[i].faces);
    free(book);
    app.mirrors = NULL;
}
void mirror_face(V3 a, V3 b, V3 c) {
    V3 normal = normal3(plus(b, times(a, -1)), plus(c, times(a, -1)));
    double area = sqrt(dot3(normal, normal)) * .5;
    if (area < .01)
        return;
    normal = normalized(normal);
    if (normal.x < -.001 ||
        (fabs(normal.x) < .001 && (normal.y < -.001 || (fabs(normal.y) < .001 && normal.z < 0))))
        normal = times(normal, -1);
    double k = -dot3(normal, a);
    if (!app.mirrors)
        app.mirrors = calloc(1, sizeof *app.mirrors);
    struct MirrorBook *book = app.mirrors;
    if (!book)
        return;
    Mirror *m = NULL;
    for (int i = 0; i < book->n; i++) {
        Mirror *candidate = book->items + i;
        if (dot3(normal, candidate->normal) > .99999 && fabs(k - candidate->k) < .01) {
            m = candidate;
            break;
        }
    }
    if (!m) {
        if (book->n >= COUNT(book->items))
            return;
        m = book->items + book->n++;
        m->normal = normal;
        m->k = k;
    }
    if (m->n >= 2048)
        return;
    if (m->n == m->cap) {
        m->cap = m->cap ? 2 * m->cap : 8;
        m->faces = resize(m->faces, (size_t)m->cap * sizeof(MirrorFace));
    }
    m->faces[m->n++] = (MirrorFace){{a, b, c}};
    m->area += area;
}
static void mirror_coords(V3 p, const double model[16], const double proj[16], int w, int h, int size) {
    double a = p.x * model[0] + p.y * model[4] + p.z * model[8] + model[12];
    double b = p.x * model[1] + p.y * model[5] + p.z * model[9] + model[13];
    double c = p.x * model[2] + p.y * model[6] + p.z * model[10] + model[14];
    double x = proj[0] * a + proj[8] * c + proj[12], y = proj[5] * b + proj[9] * c + proj[13],
           z = proj[11] * c + proj[15];
    glTexCoord4d((x + z) * .5 * w / size, (y + z) * .5 * h / size, 0, z);
    glVertex3d(p.x, p.y, p.z);
}
void draw_reflections(V3 eye) {
    struct MirrorBook *book = app.mirrors;
    if (!book || !app.list) {
        if (app.list)
            glCallList(app.list);
        return;
    }
    GLdouble model[16], proj[16];
    glGetDoublev(GL_MODELVIEW_MATRIX, model);
    glGetDoublev(GL_PROJECTION_MATRIX, proj);
    GLint vp[4], maximum = 0;
    glGetIntegerv(GL_VIEWPORT, vp);
    glGetIntegerv(GL_MAX_TEXTURE_SIZE, &maximum);
    int size = maximum >= 1024 ? 1024 : maximum;
    if (size <= 0) {
        glCallList(app.list);
        return;
    }
    double scale = fmin(1, size / fmax((double)vp[2], vp[3]));
    int w = (int)fmax(1, vp[2] * scale), h = (int)fmax(1, vp[3] * scale), used = 0;
    glPushAttrib(GL_ALL_ATTRIB_BITS);
    glViewport(0, 0, w, h);
    for (int i = 0; i < book->n && used < 6; i++) {
        Mirror *m = book->items + i;
        if (m->area < 16)
            continue;
        double side = dot3(m->normal, eye) + m->k;
        V3 n = times(m->normal, side < 0 ? -1 : 1);
        double a = n.x, b = n.y, c = n.z, k = m->k * (side < 0 ? -1 : 1);
        GLdouble plane[] = {a, b, c, k - .025};
        GLdouble matrix[] = {1 - 2 * a * a, -2 * a * b, -2 * a * c, 0,          -2 * b * a,    1 - 2 * b * b,
                             -2 * b * c,    0,          -2 * c * a, -2 * c * b, 1 - 2 * c * c, 0,
                             -2 * k * a,    -2 * k * b, -2 * k * c, 1};
        glGenTextures(1, &m->texture);
        if (!m->texture)
            continue;
        glBindTexture(GL_TEXTURE_2D, m->texture);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGB, size, size, 0, GL_RGB, GL_UNSIGNED_BYTE, NULL);
        glPushMatrix();
        glMultMatrixd(matrix);
        glClipPlane(GL_CLIP_PLANE0, plane);
        glEnable(GL_CLIP_PLANE0);
        glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
        glCallList(app.list);
        glDisable(GL_CLIP_PLANE0);
        glPopMatrix();
        glCopyTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, 0, 0, w, h);
        used++;
    }
    glPopAttrib();
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glCallList(app.list);
    glPushAttrib(GL_ALL_ATTRIB_BITS);
    glEnable(GL_TEXTURE_2D);
    glDisable(GL_LIGHTING);
    glDisable(GL_BLEND);
    glColor3ub(232, 231, 228);
    glDepthFunc(GL_LEQUAL);
    glEnable(GL_POLYGON_OFFSET_FILL);
    glPolygonOffset(-1, -1);
    for (int i = 0; i < book->n; i++) {
        Mirror *m = book->items + i;
        if (!m->texture)
            continue;
        glBindTexture(GL_TEXTURE_2D, m->texture);
        glBegin(GL_TRIANGLES);
        for (int j = 0; j < m->n; j++)
            for (int k = 0; k < 3; k++)
                mirror_coords(m->faces[j].p[k], model, proj, w, h, size);
        glEnd();
        glDeleteTextures(1, &m->texture);
        m->texture = 0;
    }
    glPopAttrib();
}

typedef struct {
    int width, height, mode, pass, radius, tone;
    double proj[16], model[16];
    uint32_t *pixels, *dest;
    float *depth;
    const Sky *sky;
    const SunMap *shade;
    double shadow, ao, bloom, focus, aperture, cue, start, end, edge, paper, bleed;
    double light_mix, dark_mix, tone_balance, desat, overrun, amplitude, frequency;
    V3 depth_color, light, dark, ink;
    bool ortho, hand, denoise, depth_cue, contrast;
    double brightness, cosine, sine, saturation, exposure;
    volatile LONG next;
    unsigned char table[256];
} Effects;
static SunMap sun_cache;
static V3 cached_sun;
static HGLRC cached_context;
void effects_reset(void) {
    sun_map_drop(&sun_cache);
    cached_context = NULL;
}
static V3 world_axis(const double m[16], double x, double y, double z) {
    return (V3){m[0] * x + m[1] * y + m[2] * z, m[4] * x + m[5] * y + m[6] * z,
                m[8] * x + m[9] * y + m[10] * z};
}
static void pixel_world(Effects *f, int y) {
    const double *p = f->proj, *m = f->model;
    double v0 = (2 * y + 1.) / f->height - 1;
    for (int x = 0; x < f->width; x++) {
        int i = y * f->width + x;
        double depth = f->depth[i], u = (2 * x + 1.) / f->width - 1;
        if (depth >= 1) {
            V3 ray = normalized(world_axis(m, (u + p[8]) / p[0], (v0 + p[9]) / p[5], -1));
            V3 color0 = f->mode == LINE_MODE || f->mode == R_HAND || f->mode == R_TECH
                            ? (V3){1, 1, 1}
                            : sky_color(f->sky, ray, .5 + .5 * u, .5 - .5 * v0);
            if (f->mode == R_GLASS)
                color0 = rgb(0xf3f6fa);
            f->pixels[i] = pack(color0);
            f->depth[i] = 1e12f;
            continue;
        }
        double d = depth * 2 - 1;
        double z = (p[14] - d * p[15]) / (d * p[11] - p[10]), w = p[11] * z + p[15];
        double a = (u * w - p[8] * z - p[12]) / p[0], b = (v0 * w - p[9] * z - p[13]) / p[5];
        V3 surface = world_axis(m, a - m[12], b - m[13], z - m[14]);
        double distance = -z;
        f->depth[i] = (float)distance;
        uint32_t packed = swap_rgb(f->pixels[i]);
        V3 c = rgb(packed);
        double visibility = 1;
        if (f->shade && f->shadow > 0) {
            visibility = 1 - f->shadow * (1 - sun_visibility(f->shade, surface));
            if (f->mode != LINE_MODE && f->mode != R_TECH)
                c = times(c, visibility);
        }
        if (f->depth_cue) {
            double t = sat((distance - f->start) / fmax(.001, f->end - f->start));
            c = mix(c, f->depth_color, t * f->cue);
        }
        f->pixels[i] = pack(c) | ((uint32_t)(sat(visibility) * 255 + .5) << 24);
    }
}
static int offset_at(const Effects *f, int x, int y) {
    if (x < 0)
        x = 0;
    if (y < 0)
        y = 0;
    if (x >= f->width)
        x = f->width - 1;
    if (y >= f->height)
        y = f->height - 1;
    return y * f->width + x;
}
static double border_weight(const Effects *f, int x, int y, int r) {
    int i = offset_at(f, x, y);
    double d = f->depth[i], value = gray(rgb(f->pixels[i]));
    int j[] = {offset_at(f, x - r, y), offset_at(f, x + r, y), offset_at(f, x, y - r), offset_at(f, x, y + r)};
    double edge = 0;
    for (int k = 0; k + 1 < COUNT(j); k += 2) {
        double a = f->depth[j[k]], b = f->depth[j[k + 1]];
        double diff = fabs(a + b - 2 * d);
        if (diff > fmax(.2, fabs(d) * .003) * r)
            return 1;
        double v0 = gray(rgb(f->pixels[j[k]])), v1 = gray(rgb(f->pixels[j[k + 1]]));
        edge = fmax(edge, sat((fabs(v0 + v1 - 2 * value) - .045) * 3));
    }
    return edge;
}
static double edge_ink(const Effects *f, int x, int y) {
    int r = f->radius;
    double t = border_weight(f, x, y, r);
    if (!f->hand)
        return t;
    double fx = x * f->frequency * .048, fy = y * f->frequency * .048;
    int dx = (int)round(f->amplitude * (2 * noise(fx + 23, fy + 80) - 1));
    int dy = (int)round(f->amplitude * (2 * noise(fx + 113, fy + 55) - 1));
    double ink = border_weight(f, x + dx, y + dy, r);
    if (f->overrun > 0 && ink < 1) {
        int len = (int)round(f->overrun * random_cell(x / 7, y / 7));
        double h = border_weight(f, x + dx + len, y + dy, r), v0 = border_weight(f, x + dx, y + dy + len, r);
        ink = fmax(ink, .5 * fmax(h, v0));
    }
    return sat(ink + .22 * t) * (.76 + .24 * random_cell(x, y));
}
static double occlusion(const Effects *f, int x, int y) {
    int i = y * f->width + x;
    double z = f->depth[i], amount = 0;
    if (z > 1e10)
        return 0;
    double unit0 = f->ortho ? 1 : fmax(.001, z), scale = 4 * unit0 / (f->height * f->proj[5]);
    static const int delta[][2] = {{1, 0}, {0, 1}, {1, 1}, {-1, 1}, {3, 1}, {-1, 3}, {3, -2}, {2, 3}};
    for (int j = 0; j < COUNT(delta); j++) {
        int u = delta[j][0] * 2, v0 = delta[j][1] * 2;
        double a = z - f->depth[offset_at(f, x + u, y + v0)], b = z - f->depth[offset_at(f, x - u, y - v0)];
        double r = scale * sqrt((double)(u * u + v0 * v0));
        if (a > r * .03 && a < 36)
            amount += sat(a / r) * (1 - a / 36);
        if (b > r * .03 && b < 36)
            amount += sat(b / r) * (1 - b / 36);
    }
    return sat(f->ao * amount / COUNT(delta));
}
static V3 squared(V3 c) {
    return (V3){c.x * c.x, c.y * c.y, c.z * c.z};
}
/* Reconstruct the visible face normal from the depth buffer. At a silhouette
   use the nearer depth difference to avoid tinting one object with another. */
static double slope_at(const Effects *f, int i, int lo, int hi) {
    double a = f->depth[i] - f->depth[lo], b = f->depth[hi] - f->depth[i];
    double delta = fabs(a) < fabs(b) ? a : b;
    return fabs(delta) < fmax(.5, fabs(f->depth[i]) * .1) ? delta : 0;
}
static V3 illustrate(const Effects *f, V3 base, int x, int y) {
    int i = y * f->width + x;
    double u = ((2 * x + 1.) / f->width - 1) / f->proj[0];
    double v0 = ((2 * y + 1.) / f->height - 1) / f->proj[5];
    double z = f->ortho ? 1 : fmax(.001, f->depth[i]);
    double nx =
        slope_at(f, i, offset_at(f, x - 1, y), offset_at(f, x + 1, y)) * f->width * f->proj[0] / (2 * z);
    double ny =
        slope_at(f, i, offset_at(f, x, y - 1), offset_at(f, x, y + 1)) * f->height * f->proj[5] / (2 * z);
    V3 n = normalized(world_axis(f->model, nx, ny, f->ortho ? 1 : 1 + u * nx + v0 * ny));
    double shadow = (f->pixels[i] >> 24) / 255.;
    base = squared(base);
    if (f->mode == LINE_MODE) {
        double k = f->contrast ? .83 + .17 * dot3(n, (V3){-.4203, .7806, .4604}) : 1;
        base = times(base, k * shadow);
    } else {
        V3 light = f->sky->key;
        double cos0 = dot3(n, light), t = sat(.5 + .5 * cos0) * shadow;
        base = mix(base, (V3){1, 1, 1}, .3);
        V3 warm = mix(base, squared(f->light), f->light_mix);
        V3 cool = mix(times(base, .78), squared(f->dark), f->dark_mix);
        V3 r = plus(times(n, 2 * cos0), times(light, -1));
        V3 eye = normalized(world_axis(f->model, f->ortho ? 0 : -u, f->ortho ? 0 : -v0, 1));
        double spec = .35 * pow(sat(dot3(r, eye)), 28) * shadow;
        base = plus(times(mix(cool, warm, t), .84 + .2 * t), (V3){spec, spec, spec});
    }
    return (V3){sqrt(sat(base.x)), sqrt(sat(base.y)), sqrt(sat(base.z))};
}
static V3 filter_pixel(const Effects *f, int x, int y) {
    int i = y * f->width + x;
    V3 c = rgb(f->pixels[i]);
    double z = f->depth[i];
    double radius = f->bleed;
    if (f->aperture > 0 && z > .01)
        radius = fmax(radius, fmin(16, f->aperture * fabs(1 - f->focus / z)));
    if (radius > .1 || f->bloom > .001 || f->denoise) {
        static const double sample[][2] = {{.35, .31},  {-.42, .32}, {.31, -.4},   {-.27, -.29},
                                           {.79, .05},  {.34, .73},  {-.83, -.14}, {-.12, -.77},
                                           {-.52, .73}, {.74, -.53}, {-.75, -.62}, {.15, .98}};
        double total = 1;
        V3 merged = c, bloom = {0};
        for (int k = 0; k < COUNT(sample); k++) {
            double u = sample[k][0], v0 = sample[k][1];
            if (radius > .1 || f->denoise) {
                double extent = fmax(f->denoise ? 1.65 : 1, radius * 1.5);
                int j = offset_at(f, x + (int)round(u * extent), y + (int)round(v0 * extent));
                V3 other = rgb(f->pixels[j]);
                double delta = fabs(f->depth[j] - z);
                if (f->denoise && delta > fmax(.15, .01 * fabs(z)))
                    continue;
                double w = f->denoise ? 1 / (1 + 30 * fabs(gray(c) - gray(other))) : sat(radius);
                merged = plus(merged, times(other, w));
                total += w;
            }
            if (f->bloom > 0) {
                int j = offset_at(f, x + (int)round(u * 11), y + (int)round(v0 * 11));
                V3 other = rgb(f->pixels[j]);
                bloom = plus(bloom, times(other, sat((gray(other) - .73) * 3.7)));
            }
        }
        c = plus(times(merged, 1 / total), times(bloom, f->bloom / COUNT(sample)));
    }
    if (f->ao > 0)
        c = times(c, 1 - .65 * occlusion(f, x, y));
    double value = gray(c);
    if (f->mode == R_HAND)
        c = z < 1e10 ? rgb(0xfdfbf6) : rgb(0xfbf8f1);
    else if ((f->mode == R_TECH || f->mode == LINE_MODE) && z < 1e10)
        c = illustrate(f, c, x, y);
    else if (f->mode == R_DUO) {
        double t = sat(value + (.5 - f->tone_balance) * 1.5);
        c = mix(c, mix(f->dark, f->light, t), f->desat);
    } else if (f->mode == R_WATER) {
        double wet = noise(x * .052, y * .052) * .11 - .05;
        c = mix(c, (V3){1, .99, .97}, sat(.18 + wet));
        double grain = (random_cell(x, y) - .5) * .09 * f->paper;
        c = plus(c, (V3){grain, grain, grain});
    }
    if (f->edge > 0)
        c = mix(c, f->ink, sat(edge_ink(f, x, y) * f->edge));
    if (f->saturation != 1 || f->sine != 0 || f->cosine != 1) {
        value = gray(c);
        double u = (c.z - value) * .565, v0 = (c.x - value) * .713;
        double u0 = (u * f->cosine - v0 * f->sine) * f->saturation,
               v1 = (v0 * f->cosine + u * f->sine) * f->saturation;
        c = (V3){value + 1.403 * v1, value - .344 * u0 - .714 * v1, value + 1.77 * u0};
    }
    return c;
}
static unsigned __stdcall apply_lines(void *data) {
    Effects *f = data;
    for (;;) {
        int y = InterlockedIncrement(&f->next) - 1;
        if (y >= f->height)
            break;
        if (!f->pass)
            pixel_world(f, y);
        else
            for (int x = 0; x < f->width; x++) {
                int i = y * f->width + x;
                uint32_t value = pack(filter_pixel(f, x, y));
                f->dest[i] = 0xff000000u | (f->table[value & 255] << 16) | (f->table[value >> 8 & 255] << 8) |
                             f->table[value >> 16 & 255];
            }
    }
    return 0;
}
static void effect_pass(Effects *f, int pass) {
    f->pass = pass;
    f->next = 0;
    HANDLE pool[7];
    int n = 0;
    DWORD cores = GetActiveProcessorCount(ALL_PROCESSOR_GROUPS);
    while (n < COUNT(pool) && (DWORD)(n + 1) < cores && f->height * f->width > (n + 1) * 90000) {
        pool[n] = (HANDLE)_beginthreadex(NULL, 0, apply_lines, f, 0, NULL);
        if (!pool[n])
            break;
        n++;
    }
    apply_lines(f);
    if (n)
        WaitForMultipleObjects((DWORD)n, pool, TRUE, INFINITE);
    for (int i = 0; i < n; i++)
        CloseHandle(pool[i]);
}

void show_pixels(const uint32_t *pixels, int width, int height, double sx, double sy) {
    glPushAttrib(GL_ALL_ATTRIB_BITS);
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_LIGHTING);
    glDisable(GL_BLEND);
    glDisable(GL_ALPHA_TEST);
    glDisable(GL_TEXTURE_2D);
    glMatrixMode(GL_PROJECTION);
    glPushMatrix();
    glLoadIdentity();
    glMatrixMode(GL_MODELVIEW);
    glPushMatrix();
    glLoadIdentity();
    glRasterPos2d(-1, sy < 0 ? 1 : -1);
    glPixelZoom((GLfloat)sx, (GLfloat)sy);
    glDrawPixels(width, height, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
    glPopMatrix();
    glMatrixMode(GL_PROJECTION);
    glPopMatrix();
    glMatrixMode(GL_MODELVIEW);
    glPopAttrib();
}
void render_effects(Json *o, Json *camera, Sky *sky, bool rebuilt) {
    Effects f = {
        .width = app.width, .height = app.height, .mode = app.mode, .sky = sky, .ortho = orthographic_view()};
    if (f.width <= 0 || f.height <= 0 ||
        (size_t)f.width * f.height > (app.image_output ? 8192u * 8192u : 16777216u))
        return;
    int n = f.width * f.height;
    glGetDoublev(GL_PROJECTION_MATRIX, f.proj);
    glGetDoublev(GL_MODELVIEW_MATRIX, f.model);
    if (!f.proj[0] || !f.proj[5])
        return;
    if (sky->casts && app.mode != R_HAND && app.mode != R_GLASS && app.view != FRAME_VIEW) {
        if (rebuilt || app.rc != cached_context || dot3(cached_sun, sky->key) < .9999999) {
            effects_reset();
            cached_sun = sky->key;
            cached_context = app.rc;
            sun_map(plan(), camera, sky->key, false, &sun_cache);
        }
        f.shade = &sun_cache;
        f.shadow = num(o, "shadowIntensity");
    } else if (rebuilt)
        effects_reset();
    f.contrast = flag(o, "shadingContrast");
    f.ao = flag(o, "ao") || app.mode == CLAY ? num(o, "aoIntensity") : 0;
    f.bloom = flag(o, "bloom") && app.mode != LINE_MODE && app.mode != R_TECH ? num(o, "bloomStrength") : 0;
    if (flag(o, "dof") && !f.ortho)
        f.aperture = 24 / fmax(.5, num(o, "fStop"));
    f.depth_cue = flag(o, "depthCue");
    f.start = num(o, "depthStart");
    f.end = num(o, "depthEnd");
    f.cue = num(o, "depthOpacity");
    f.depth_color = rgb(color(text(o, "depthColor"), 0xffffff));
    f.focus = num(o, "focusDistance");
    DrawingEdges lines = drawing_edges(app.mode, o);
    f.hand = lines.hand;
    f.edge = app.feature_list && !app.feature_limited ? 0 : lines.alpha;
    f.ink = rgb(lines.ink);
    f.radius = (int)clamp(round(lines.width * .65), 1, 4);
    f.overrun = num(o, "hdExtend");
    f.amplitude = num(o, "hdAmplitude");
    f.frequency = num(o, "hdFrequency");
    f.paper = num(o, "watercolorGrain");
    f.bleed = app.mode == R_WATER ? num(o, "watercolorBleed") * 2.4 : 0;
    f.light = rgb(color(text(o, app.mode == R_DUO ? "duoLight" : "warmColor"), 0xffedd7));
    f.dark = rgb(color(text(o, app.mode == R_DUO ? "duoDark" : "coolColor"), 0x263245));
    f.light_mix = num(o, "warmBlend");
    f.dark_mix = num(o, "coolBlend");
    f.desat = num(o, "duoDesaturation");
    f.tone_balance = num(o, "duoTone");
    f.saturation = num(o, "saturation");
    f.cosine = cos(num(o, "hue") * PI / 180);
    f.sine = sin(num(o, "hue") * PI / 180);
    f.denoise = flag(o, "_denoise");
    f.pixels = malloc((size_t)n * 4);
    f.depth = malloc((size_t)n * sizeof(float));
    f.dest = malloc((size_t)n * 4);
    if (!f.pixels || !f.depth || !f.dest) {
        free(f.pixels);
        free(f.depth);
        free(f.dest);
        if (app.printing)
            effects_reset();
        if (app.image_output)
            app.image_failed = true;
        return;
    }
    glReadPixels(0, 0, f.width, f.height, GL_RGBA, GL_UNSIGNED_BYTE, f.pixels);
    glReadPixels(0, 0, f.width, f.height, GL_DEPTH_COMPONENT, GL_FLOAT, f.depth);
    effect_pass(&f, 0);
    if (f.focus <= 0) {
        f.focus = f.depth[(f.height / 2) * f.width + f.width / 2];
        if (f.focus > 1e10 || f.focus < 1)
            f.focus = app.view == WALK_VIEW ? 120 : app.distance;
    }
    f.exposure = number(o, "exposure", 1.05);
    if (flag(o, "autoExposure") && f.mode != LINE_MODE && f.mode != R_HAND) {
        double sum = 0;
        int samples = 0;
        for (int i = 0; i < n; i += 31)
            if (f.depth[i] < 1e10) {
                sum += gray(rgb(f.pixels[i]));
                samples++;
            }
        if (samples > 0)
            f.exposure *= clamp(.42 / fmax(.05, sum / samples), .78, 1.72);
    }
    f.tone = film_type(o);
    f.brightness = number(o, "brightness", 1);
    for (int i = 0; i < 256; i++) {
        double x = i / 255., v0 = film_curve(x * x * f.exposure, f.tone);
        double mapped =
            f.mode == LINE_MODE || f.mode == R_HAND || f.mode == R_TECH || f.mode == R_GLASS ? x : sqrt(v0);
        f.table[i] = (unsigned char)(sat(mapped * f.brightness) * 255 + .5);
    }
    effect_pass(&f, 1);
    show_pixels(f.dest, f.width, f.height, 1, 1);
    free(f.dest);
    free(f.pixels);
    free(f.depth);
    if (app.printing)
        effects_reset();
}
