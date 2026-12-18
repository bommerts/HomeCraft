#ifndef HOUSE_H
#define HOUSE_H
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

#define PI 3.14159265358979323846
#define LIMIT (32u * 1024u * 1024u)
enum { MAX_WALL_TYPES = 256, MAX_LAYER_SETS = 999 };
#define COUNT(a) ((int)(sizeof(a) / sizeof((a)[0])))
#define EACH(a, i) for (int i = 0; i < count(a); ++i)
#define SAME(a, b) (strcmp((a), (b)) == 0)

/* The plan itself is a typed JSON tree. Editors patch only the fields they own. */
typedef enum { NIL, J_BOOL, NUMBER, STRING, ARRAY, OBJECT } Kind;
typedef struct Json Json;
struct Json {
    char *key, *value;
    double number;
    Kind kind;
    int n, cap;
    Json **child;
};
static inline int count(const Json *j) {
    return j ? j->n : 0;
}
static inline Json *at(const Json *j, int i) {
    return i >= 0 && i < count(j) ? j->child[i] : NULL;
}
static inline const char *str(const Json *j) {
    return j && j->kind == STRING ? j->value : "";
}
void *resize(void *p, size_t n);
// The C regression drivers supply printf varargs to the same UTF-8 repair
// routine used by Rust's format_utf8! macro.
void repair_utf8(char *dst, size_t cap, int result);
#define format_utf8(dst, cap, ...) repair_utf8((dst), (cap), snprintf((dst), (cap), __VA_ARGS__))
Json *parse(const char *s, size_t len);
char *encode(const Json *j);
char *encode_fields(const Json *j, size_t *offsets);
uint64_t json_stamp(uint64_t seed, const Json *o);
Json *node(Kind kind);
void drop(Json *j);
Json *copy(const Json *j);
Json *get(const Json *j, const char *key);
Json *find_id(const Json *a, const char *id);
Json *put(Json *j, const char *key, Json *child);
Json *push(Json *a, Json *child);
void remove_at(Json *a, int i);
void unset(Json *o, const char *key);
Json *ensure(Json *o, const char *key, Kind kind);
Json *property(Json *root, const char *path);
bool assign_property(Json *root, const char *path, Json *value);
void merge_fields(Json *dst, const Json *src);
Json *string_value(const char *s);
static inline bool option(const Json *o, const char *key, bool fallback) {
    Json *v = get(o, key);
    return v && v->kind == J_BOOL ? v->number != 0 : fallback;
}
void setstr(Json *j, const char *key, const char *s);
const char *trim_field(Json *j, const char *key);
void setnum(Json *j, const char *key, double x);
void update_number(Json *value, double x);
void push_number(Json *array, double x);
void setbool(Json *j, const char *key, bool b);
double number(const Json *j, const char *key, double fallback);
static inline double num(const Json *j, const char *key) {
    return number(j, key, 0);
}
static inline bool flag(const Json *j, const char *key) {
    Json *v = get(j, key);
    return v && v->kind == J_BOOL && v->number != 0;
}
static inline const char *text(const Json *j, const char *key) {
    return str(get(j, key));
}
static inline const char *id(const Json *j) {
    return text(j, "id");
}
static inline bool is(const Json *j, const char *key, const char *value) {
    return SAME(text(j, key), value);
}
static inline double clamp(double x, double a, double b) {
    return fmin(b, fmax(a, x));
}

typedef struct {
    double x, y;
} V;
static inline V v(double x, double y) {
    V p = {x, y};
    return p;
}
static inline V xy(const Json *j) {
    return v(num(j, "x"), num(j, "y"));
}
static inline V pt(const Json *j, const char *key) {
    return xy(get(j, key));
}
static inline V add(V a, V b) {
    return v(a.x + b.x, a.y + b.y);
}
static inline V sub(V a, V b) {
    return v(a.x - b.x, a.y - b.y);
}
static inline V mul(V a, double t) {
    return v(a.x * t, a.y * t);
}
static inline double dot(V a, V b) {
    return a.x * b.x + a.y * b.y;
}
static inline double cross(V a, V b) {
    return a.x * b.y - a.y * b.x;
}
static inline V perp(V a) {
    return v(-a.y, a.x);
}
static inline double length(V a) {
    return hypot(a.x, a.y);
}
static inline double dist(V a, V b) {
    return length(sub(a, b));
}
static inline V unit(V a) {
    double d = length(a);
    return d > 1e-9 ? mul(a, 1 / d) : v(1, 0);
}
static inline V rotate(V a, double r) {
    return v(a.x * cos(r) - a.y * sin(r), a.x * sin(r) + a.y * cos(r));
}
static inline V vec(const Json *w) {
    return sub(pt(w, "b"), pt(w, "a"));
}
static inline V along(const Json *w, double s) {
    return add(pt(w, "a"), mul(unit(vec(w)), s));
}
static inline void setxy(Json *j, V p) {
    setnum(j, "x", p.x);
    setnum(j, "y", p.y);
}
Json *point(V p);
void setpt(Json *j, const char *key, V p);
V closest(V p, V a, V b);
bool arc_geometry(V a, V mid, V b, V *center, double *sweep);
typedef struct {
    V *p;
    int n;
    bool closed;
} CadPath;
CadPath cad_path(Json *shape, int detail);
double cad_length(Json *shape);
double cad_area(Json *shape);
void normalize_cad(Json *p);
void normalize_imports(Json *p, bool loading);
typedef struct {
    double lo, hi;
} Range1;
bool in_outline(Json *ring, V q);
int line_intervals(const V *q, int n, V u, V axis, double t, Range1 *out, int capacity);
int ring_spans(Json *ring, V origin, V dir, double lo, double hi, Range1 *out, int cap);
enum { SHAPE_UNION, SHAPE_DIFFERENCE, SHAPE_INTERSECTION };
Json *shape_boolean(Json *left, Json *right, int operation);
double polygon_signed_area(Json *ring);
bool normalize_outline(Json *pts);
bool *edge_flags(Json *indices, int n);
double ring_area(const V *q, int n);
V polygon_label(const V *p, int n, double area);
bool offset_ring(const V *points, int n, double inset, V *out);
int clip_polygon(const V *points, int n, V normal, double threshold, V *out, int capacity);
bool inside(V p, const V *poly, int n);
typedef struct {
    V lo, hi;
    bool valid;
} Bounds;
void include(Bounds *b, V p);
void include_cad(Bounds *box, Json *shape);
Bounds bounds(Json *plan, const char *level);
Bounds dim_bounds(Json *p, Json *d);
void normalize_layout(Json *p, bool loading);
void normalize_dimensions(Json *p, bool migration);
void dim_split(Json *p, Json *left, Json *right, double cut);
void dim_transfer(Json *p, Json *from, Json *to, V origin, V axis);
V dim_point(Json *d, int i);
Bounds cad_block_bounds(Json *p, Json *b);
Bounds imported_bounds(Json *p, Json *o);
Json *cad_source_data(Json *p, Json *o);
bool import_outline(Json *p, Json *o, V q[4]);
typedef struct {
    V *p, label;
    int n;
    double area;
    Json *tag;
    int *edges;
    double standard_area;
    Bounds bounds;
} Room;
typedef struct {
    V a, b;
    Json *wall;
    int left, right;
} Stretch;
typedef struct {
    Room *room;
    int n;
    Stretch *edge;
    int edges;
    bool limited;
    bool living_ready, living_valid;
    V living_spot;
} Faces;
Faces detect(Json *plan, const char *level);
Faces detect_boundaries(Json *plan, const char *level, Json *outer);
int room_at(const Faces *f, V p);
bool automatic_room(Json *o);
void free_faces(Faces *f);
bool carries_region(Json *w);
void full_region(Json *p, Json *w, Json *r, double x);
int region_spans(Json *p, Json *w, Json *r, const V q[4], Range1 **out);
void normalize_regions(Json *p);
typedef struct WallIndex WallIndex;
WallIndex *wall_index(Json *walls);
// The array is borrowed until the next query. Do not edit walls while indexing them.
Json *nearby_walls(WallIndex *index, Json *wall);
void free_wall_index(WallIndex *index);
void outline(Json *walls, Json *wall, V corners[4]);
typedef enum { WALL_UPPER, WALL_LOWER, WALL_CAP, WALL_FOOTING } WallSection;
typedef void (*LayerMeasure)(void *context, Json *type, int layer, double square_feet);
void measure_wall_layers(Json *p, Json *walls, Json *w, LayerMeasure visit, void *context);
double wall_net_area(Json *w, Json *ops, double x, double y, double low, double high);
typedef void (*StripVisitor)(void *ctx, V corners[4], Json *layer, bool boundary);
void wall_strips(Json *p, Json *walls, Json *w, WallSection section, double spacing, StripVisitor visit,
                 void *ctx);
Range1 wall_band(Json *p, Json *w, WallSection section);
void section_corners(Json *p, Json *w, WallSection section, double start, double end, V out[4]);
void section_outline(Json *p, Json *walls, Json *w, WallSection section, double start, double end, V out[4]);
typedef enum { FEET, INCHES, MM, CM, METERS } Units;
extern const char *const unit_names[];
Units units(Json *plan);
bool read_length(const char *s, Units u, double *x);
void format_length(char out[64], double inches, Units u, int fraction);
void plan_length(char out[64], double inches, Json *p);
int plan_fraction(Json *p);
int plan_decimals(Json *p);
void format_measurement(char out[64], double x, Units u, int fraction, int decimals);
void format_area(char out[64], double area, Units u);

#define STEPS 100
typedef struct HistoryField HistoryField;
typedef struct {
    HistoryField **fields;
    int n;
} HistoryFields;
typedef struct {
    /* Only the current entry holds an assembled copy for saving and recovery. */
    char *json;
    uint64_t revision;
    char label[128];
    char time_label[12];
    HistoryFields data;
} Snapshot;
typedef struct {
    Json *plan, *schedule_cache;
    Snapshot history[STEPS + 1];
    HistoryFields display;
    int current, last;
    int max_undos;
    size_t bytes;
    uint64_t revision, saved, roof_stamp, shadow_stamp, room_stamp;
    uint32_t instance;
    struct TerrainCache *terrain_cache;
    const wchar_t *edit_error;
} Document;
void normalize_structure(Json *p, bool loading);
int structure_kind(Json *o);
int beam_size(Json *o);
void beam_label(Json *o, bool custom, char name[256]);

void release_doc(Document *d);
bool load_doc(Document *d, Json *plan);
uint64_t drawing_revision(const Document *d);
uint64_t layer_style_revision(const Document *d);
bool commit(Document *d);
bool commit_action(Document *d, const char *label);
void history_limit(Document *d, int steps);
Json *saved_walls(const Document *d);
bool travel(Document *d, int delta);
bool dirty(Document *d);
void mark_saved(Document *d);
Json *settings(Json *p);
void normalize_plan_units(Json *p);
void assign_project_id(Json *p);
Json *create(Json *p, const char *collection, const char *level);
void assign_entity_id(Json *item, const char *collection);
Json *wall_add(Json *p, const char *level, V a, V b, double thickness, const char *kind);
typedef struct {
    double start, end;
} FreeWallInterval;
FreeWallInterval *wall_spans(Json *p, const char *level, V a, V b, bool skip_auto, Json **cover, int *size);
void slide_wall_references(Json *p, Json *w, V start, V end);
void turn_opening(Json *p, Json *o);
Json *wall_with(Json *p, const char *level, V a, V b, double thickness, const char *kind, Json *attributes);
Json *wall_insert(Json *p, const char *level, V a, V b, double thickness, const char *kind, Json *attributes,
                  bool interactive);
bool join_wall(Json *p, Json *keep, Json *other);
void reverse_wall(Json *p, Json *w);
bool split_wall(Json *p, Json *w, V pos);
void reflect_finishes(Json *p, Json *w);
bool move_wall(Json *p, Json *w, V a, V b);
void copy_finishes(Json *p, Json *o, Json *to);
bool has_paint(Json *p, Json *w);
bool place_opening(Json *p, Json *w, Json *o, double offset);
Json *opening_parts(Json *o);
void normalize_openings(Json *p, bool loading);
void refit_openings(Json *p);
bool clamp_opening(Json *w, Json *o, double first, double last);
Json *resolve_opening(Json *p, Json *style, Json *o);
typedef struct {
    V a, b, closed;
    double low, high, sweep;
    bool glass;
} Leaf;
int opening_leaves(Json *def, Json *w, Json *o, bool three, Leaf leaves[8]);
int opening_panels(Json *p, Json *def, Json *w, Json *o, Json *r, int exterior, bool three, Leaf leaves[8]);
double room_beside(Json *p, Json *w, Json *o, int side);
int bay_profile(Json *o, Json *r, V points[13]);
int opening_outline(const char *shape, const char *arch, double width, double height, double rise, V q[64]);
enum { MAX_LITE_LINES = 192 };
typedef struct {
    V a, b;
} LiteLine;
int opening_grid(Json *r, const V *q, int n, int sash, LiteLine lines[MAX_LITE_LINES]);
const char *bay_style(Json *r, int i, int n);
void wall_stretch(Json *p, Json *w, double want, double *lo, double *hi);
void opening_span(Json *p, Json *w, double offset, double *lo, double *hi);
Json *add_level(Json *p, Json *from, bool basement);
void restack(Json *p);
Json *new_floor(Json *p, int index, Json *from, Json *options);
bool floor_settings(Json *p, int index, Json *options);
int raised_floor(const Document *d, double *top, int *hits);
void derive_walls(Json *p, Json *from, Json *target, bool basement);
bool building_room(Json *p, const Room *r);
bool can_exchange_levels(Json *p, int first, int second);
bool exchange_levels(Json *p, int first, int second);
bool insert_level(Json *p, int index);
bool can_delete_level(Json *p, Json *level);
bool delete_level(Json *p, int index);
bool has_wall_layers(Json *p, Json *wall);
bool apply_wall_type(Json *p, Json *wall, Json *type);
double type_width(Json *type);
void normalize_wall_types(Json *p, bool loading, bool legacy);
void orient_wall_layers(Json *p, Json *w, const Faces *f);
Json *sized_wall_type(Json *p, Json *type, double width);
double pony_offset(Json *p, Json *w, Json *lower);
double wall_top(Json *w, double distance);
void erase(Json *p, Json *item);
void clear_entity_bindings(Json *p, Json *item);
enum { ROOF_EDGES = 512 };
typedef struct {
    V a, b;
    Json *wall;
    double base, pitch, overhang, change, upper;
    int next;
    bool fixed, abut;
} RoofEdge;
typedef struct {
    V normal;
    double pitch, offset, start;
    int edge, stage;
} RoofFace;
typedef bool (*RoofSweep)(void *ctx, RoofFace face, V *q, int n);
bool roof_skeleton(RoofEdge *edges, int count0, RoofSweep emit, void *ctx);
bool rebuild_roofs(Json *p, const char *style, bool *fallback);
bool roof_update(Json *p);
void mark_plane(Json *p, Json *plane);
bool change_plane(Json *plane, const char *key, double value, const char *lock);
Json *roof_at(Json *p, const char *level, V at0, const char *preferred);
bool join_roofs(Json *a, Json *b, V first, V second);
double roof_z(Json *r, V p);
int sky_outline(Json *o, Json *r, V q[24]);
Json *dormer_model(Json *p, Json *dm, Json *r);

typedef enum {
    EDGE_EAVE,
    EDGE_RAKE,
    EDGE_TOP,
    EDGE_RIDGE,
    EDGE_HIP,
    EDGE_VALLEY,
    EDGE_BREAK,
    EDGE_WALL,
    EDGE_KINDS
} RoofLineKind;
typedef struct {
    V a, b, out, ma, mb;
    double ha, hb, span, overhang;
    Json *plane, *other, *wall;
    RoofLineKind kind;
    bool gutter, down_a, down_b;
} RoofLine;
int roof_lines(Json *p, Json *level, RoofLine **out);
bool roof_option(Json *s, Json *plane, const char *opt);

double roof_covered(Json *p, int index);
bool refresh_children(Json *p);
Json *roof_openings(Json *plane);
double roof_footprint_area(Json *plane);
Json *stair_well(Json *p, Json *o, Json *upper);
bool through_floor(Json *p, Json *o, int index);

typedef struct {
    V a, b;
    double za, zb, height, step;
    Json *owner;
    const char *style;
    bool start, end, wall, guard;
    int posts, pickets;
    bool follows;
    double lower_a, lower_b;
    int columns; // Porch posts provided by the overhead beam.
} RailRun;
typedef struct {
    RailRun *runs;
    int n, cap;
} RailList;
void stair_rails(Json *p, Json *o, RailList *out);
double rail_post_width(Json *o);
const char *deck_rail_material(Json *o, const char *style);
void railing_runs(Json *p, Json *w, RailList *out);
void well_guards(Json *p, int index, const Faces *floor, RailList *out);
int rail_gaps(Json *p, Json *w, Range1 *out, int cap);
void rail_add(RailList *out, RailRun run0);

typedef enum {
    DK_PLANK,
    DK_BORDER,
    DK_JOINT,
    DK_RIM,
    DK_LEDGER,
    DK_JOIST,
    DK_BEAM,
    DK_POST,
    DK_FOOT,
    DK_SKIRT,
    DK_STEP,
    DK_STRINGER,
    DK_PAD,
    DK_COLUMN,
    DK_LINTEL,
    DK_GATE,
    DK_STEP_BLOCK,
    DK_KINDS
} DeckKind;
typedef struct {
    V q[4];
    double z, depth, length, slope;
    DeckKind type;
} DeckPart;
int gate_leaves(const DeckPart *gate, V hinge[2], V latch[2]);
typedef struct {
    Json *owner, *cfg, *level;
    const char *material, *surface_slot, *joist_size, *beam_size;
    V *outline, u, v;
    int n;
    bool slab, porch, patio, limited;
    double grade, top, thickness, plank_length, joist_top, joist_depth, beam_top, beam_depth, post_width,
        auto_angle;
    int plies, counts[DK_KINDS];
    double lengths[DK_KINDS];
    DeckPart *parts;
    int used, cap;
    RailList rails;
} Deck;
void free_deck(Deck *d);
bool is_platform(Json *p, Json *tag);
const char *deck_base_material(Json *o);
Deck deck_layout(Json *p, Json *o, const Faces *faces, int room);
Deck walking_deck(Json *p, Json *o, const Faces *faces, int room);
double deck_at(Deck *d, V pos);
Deck deck_railing(Json *p, Json *wall, const Faces *f);
Json *add_deck_room(Json *p, Json *level, const char *kind, Json *pts, Json *opts);
void normalize_decks(Json *p, bool loading);
double deck_surface(Json *p, Json *level, V pos, double last);
double platform_height(Json *p, Json *tag);

Json *stair_openings(Json *p, int floor_index);
Json *stair_outlines(Json *p, int index, Json *sources);
bool visible(Json *p, const char *layer, bool three);
const char *object_layer(Json *p, Json *o, const char *fallback);
bool object_visible(Json *p, Json *o, const char *fallback, bool three);
bool entity_collection(const char *group);
const char *entity_group(Json *p, Json *item);
const char *entity_position(Json *p, Json *item, int *index);
void isolate_entities(Json *p, Json *ids);
const char *entity_type(const char *group);
const char *entity_kind(const char *group, Json *o);
void set_object_layer(Json *p, Json *o, const char *layer);
void clear_layer(Json *p, Json *o);
Json *visibility(Json *p, bool three);
Json *host(Json *p, Json *o);
bool walkable(Json *p, const char *level, V pos);

typedef struct {
    Json *data;
    const unsigned char *models;
    size_t bytes;
    const unsigned char *stock;
    size_t stock_bytes;
} Library;
typedef struct {
    double x, y, z;
} V3;
static inline V3 plus(V3 a, V3 b) {
    return (V3){a.x + b.x, a.y + b.y, a.z + b.z};
}
static inline V3 times(V3 a, double b) {
    return (V3){a.x * b, a.y * b, a.z * b};
}
static inline double dot3(V3 a, V3 b) {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}
static inline V3 normal3(V3 a, V3 b) {
    return (V3){a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x};
}
static inline V3 normalized(V3 a) {
    double d = sqrt(dot3(a, a));
    return d > 1e-12 ? times(a, 1 / d) : (V3){0};
}
typedef struct {
    Json *def;
    double rough, metal, opacity, transmission, glow, bump, angle;
    uint32_t color, light, tint;
    V tile, offset;
    uint32_t *pixels;
    uint8_t *relief;
    int width, height;
    unsigned texture;
    bool prepared, flame;
} MaterialMap;
typedef struct {
    Json *owner, *level;
    char slot[128];
    int map, room;
    uint32_t rgb;
    bool used;
    int molding;
} FinishRef;
typedef struct {
    MaterialMap *maps;
    FinishRef *refs;
    int n, cap, count, capacity;
    size_t bytes;
    bool limited;
} MaterialBook;
#define SURFACE_CODE 0x40000000u
#define CUT_FACE 0x20000000u
#define XRAY_RUN 0x10000000u
#define XRAY_OUTLINE 0x08000000u
#define SURFACE_INDEX(c) ((int)((c) & 0x00ffffffu))
typedef struct {
    Json *owner;
    V q[16], center;
    double base, top, roof, radius, ceiling;
    int n;
    bool pipe, exterior, short_pipe;
} Chimney;
typedef void (*Triangle)(void *user, V3 a, V3 b, V3 c, uint32_t rgb);
typedef struct {
    Library lib;
    Json *plan;
    Triangle triangle;
    void *user;
    bool framing, ceilings;
    const char *only_level;
    bool omit_roofs;
    Triangle glass;
    MaterialBook *book;
    Json *level;
    const Faces *faces;
    int room;
    Json *proxy;
    Chimney *stacks;
    int nstacks;
    struct TerrainField *ground;
    V camera;
    bool camera_known, turning_plants;
    bool hide_facing;
    const char *cut_floor;
    int cut_index;
    bool section_solid, skip_terrain;
    Json *opening_hosts;
    const struct Timber **drawing_member;
    int molding;
    bool xray;
    Triangle cut_only;
    void (*part)(void *user, Json *level, Json *owner, const char *layer);
    Json *top_level;
    Json *neighbor_walls;
} Scene;
static inline void scene_part(Scene *s, Json *owner, const char *layer) {
    if (s->part)
        s->part(s->user, s->level, owner, layer);
}
int opening_side(Library lib, Json *p, const Faces *faces, Json *w, Json *o, int sides[2], bool *exterior);

void normalize_cameras(Json *p, bool loading);
void normalize_solar(Json *p, bool loading);
void normalize_render(Json *p, bool loading);
uint64_t shadow_revision(Json *p);
void update_shadows(Document *d);
bool facing_span(Stretch e, V eye);
bool behind_wall(Json *o, Json *w);
void clear_plant_models(void);
void plant_model(Scene *s, Json *o, Json *def, double base);
unsigned plant_seed(const char *s);
static inline double mulberry_next(unsigned *state) {
    uint32_t x = (*state += 0x6d2b79f5u);
    x = (x ^ (x >> 15)) * (x | 1u);
    x ^= x + (x ^ (x >> 7)) * (x | 61u);
    return (x ^ (x >> 14)) / 4294967296.;
}
void normalize_plants(Json *p);
Json *material_def(Library lib, Json *p, const char *name);
uint32_t plan_color(Library lib, Json *p, const char *name, uint32_t fallback);
uint32_t surface_finish(Scene *s, Json *o, const char *slot, const char *base, uint32_t fallback);
void normalize_materials(Json *p);
bool adopt_finishes(Json *p);
const char *surface_default(Library lib, Json *p, Json *owner, const char *slot);
const char *exterior_finish(Library lib, Json *p, const Faces *faces);
const char *opening_material(Library lib, Json *p, Json *o, const char *slot);
const char *surface_override(Json *p, Json *owner, const char *slot);
bool assign_surface(Json *p, Json *owner, const char *slot, const char *name);
int side_room(const Faces *faces, Json *wall, bool left, V position);
bool shared_side(const Faces *faces, Json *wall, bool left);
bool face_slot(const Faces *faces, Json *wall, bool left, int room, char slot[128]);

enum { FRAME_WALL = 1, FRAME_FLOOR = 2, FRAME_CEILING = 4, FRAME_ROOF = 8, FRAME_OTHER = 16, FRAME_EVERY = 31 };
typedef struct {
    const char *size;
    double depth, width, floor_span, ceiling_span;
    int nominal;
} Lumber;
typedef struct Timber {
    V3 a, b, axis;
    double width, depth, precut, span;
    Json *level, *parent, *source;
    const char *role, *size, *chord;
    char label[80];
    int group, plies;
    bool plumb;
} Timber;
typedef struct {
    V pos, u;
    double length;
    Json *level, *parent;
    int group;
    char label[96];
    V *region;
    int points;
} FrameNote;
typedef struct {
    Timber *items;
    int n, cap;
    FrameNote *notes;
    int count, capacity, note_points;
    double sheathing, subfloor;
    struct {
        double sheathing, subfloor;
    } areas[256];
    bool limited;
} HouseFrame;
const Lumber *lumber(const char *size);
const Lumber *stock_depth(double depth);
const Lumber *joist_stock(Json *p, Json *level, bool ceiling);
const Lumber *header_stock(Json *p, double width);
const char *frame_group(int group);
int group_id(const char *name);
bool frame_add(HouseFrame *f, Timber m);
void frame_note(HouseFrame *f, FrameNote note, Json *region);
void free_frame(HouseFrame *f);
HouseFrame build_frame(Json *p, unsigned mask, bool derived, const char *level);
bool store_frame(Json *p, unsigned mask, Json *parent, bool force);
bool retain_frame(Json *p, int group, Json *parent, bool retain);
void normalize_frames(Json *p, bool loading);
void frame_transfer(Json *p, Json *from, Json *to, bool split);
bool frame_endpoints(Json *o, V *a, V *b);
bool read_timber(Json *p, Json *o, Timber *m);
Json *write_timber(Json *p, const Timber *m, Json *target);
double timber_length(const Timber *m);
void timber_corners(const Timber *m, V3 q[8]);
int timber_outline(const Timber *m, V q[8]);
bool framed_wall(Json *p, Json *w);
double room_subfloor_area(Json *p, int level, const Faces *faces, int index);
typedef void (*FrameEdge)(void *context, V a, V b);
void framing_edges(Json *p, Json *walls, Json *w, const V corners[4], FrameEdge emit, void *context);
bool frame_retained(Json *p, int group, Json *parent);
bool rebuildable_parent(Json *p, Json *member);
bool frame_auto(Json *p, int group);
void framing_model(Scene *s);

typedef struct {
    Json *wall;
    double a, b, start, end;
    int rule; /* 0 ceiling, 1 exterior under roof, 2 knee or clipped wall */
} Rise;
typedef struct {
    Rise *items;
    int n, capacity;
} Profiles;
typedef struct {
    double floor, ceiling, board, beams, crown, peak;
} RoomMeasure;
double ceiling_peak(Library lib, Json *p, int level, const Faces *rooms, int index);
RoomMeasure *measure_rooms(Library lib, Json *p, int index, const Faces *rooms);
Profiles build_wall_profiles(Library lib, Json *p, int index, const Faces *f);
Profiles wall_profile(Profiles all, Json *w);
double wall_region_area(Library lib, Json *p, Json *region, const Faces *faces, Profiles profile);
double top_at(Json *w, Profiles profile, double x, double region);
bool sync_foundation(Json *p, bool force);
void normalize_foundation(Json *p, bool old);
bool apply_foundation(Json *p, Json *options);
Json *foundation_level(Json *p);
bool relink_gable(Json *line, Json *openings);
bool gable_covers(Json *line, const char *opening);
Json *foundation_layout(Json *p);
double grade_height(Json *p);
int pier_outline(Json *pier, V q[32]);
Json *monolithic_slab(Json *p, Json *ring);
double slab_volume(Json *p, Json *slab);
Json *slab_cuts(Json *p, Json *slab);
double sheet_area(Json *ring, Json *cuts);
double footing_offset(Json *p, Json *wall);
bool has_footing(Json *p, Json *w);
void footing_corners(Json *p, Json *w, const Faces *faces, V q[4]);
int outside_span(Stretch piece);
typedef void (*VentBuilder)(void *ctx, V center, V axis, V normal, double top, double height);
int foundation_vents(Json *p, Json *w, const Faces *faces, VentBuilder build, void *ctx);
double pier_pad(Json *f);
double sill_depth(Json *p, Json *wall);
double ceiling_at(Library lib, Json *p, Json *level, const Faces *faces, V pos, double *floor);
double beam_top(Library lib, Json *p, Json *level, const Faces *faces, Json *o);
Json *cabinet_type(Json *o);
void normalize_cabinets(Json *p);
void cabinet_model(Scene *s, Json *o, double base);
void kitchen_model(Scene *s, Json *level);
Json *item_variant(Json *def, Json *o);
void catalog_mesh(Scene *s, Json *o, Json *w, double base);
void object_model(Scene *s, Json *o, double base);
void scene_build(Scene *s);
void opening_model(Scene *s, Json *o, Json *w, double sill);
void normalize_fixtures(Json *p, bool migration);
Json *room_moldings(Library lib, Json *p, Json *room);
double molding_run(Scene *s, Json *item, int index, Json *polyline);
void molding_model(Scene *s);
void corner_model(Scene *s);
void normalize_mep(Json *p, bool migration);
void run_model(Scene *s, Json *o, bool overlay);
void normalize_electrical(Json *p, bool migration);
bool light_state(Json *p, Json *o, double *brightness);
void normalize_trim(Json *p, bool migration);
bool accepts_treatment(Json *o);
double blind_default(Json *o);
void treatment_model(Scene *s, Json *o, Json *w, double sill);
bool carries_object(Json *parent, Json *o);
bool chimney_info(Json *p, Json *o, Chimney *out);
void chimney_list(Scene *s);
void chimney_model(Scene *s);
void stack_holes(Scene *s, Json **floor0, Json **ceiling);
Json *masonry_cuts(Scene *s, Json *wall);
Json *stack_roof_cuts(Scene *s, Json *roof, Json *cuts);
bool item_mesh(Scene *s, Json *o, double base);
Bounds room_bounds(const Room *r);
V room_dimensions(const Room *room);
void span_axis(const Room *room, V axis, double *lo, double *hi);
V rise_axis(const Room *r, Json *c, const Faces *f, bool vault);
bool overlaps_room(const Room *room, const V *q, int n);
double room_floor_offset(Json *tag);
double room_offset(Json *p, Json *level, const Faces *faces, V pos);
double room_low_ceiling(const Faces *f, int index, double fallback);
typedef struct {
    double from, to, start, stop;
    int edge, room;
    bool left;
} WallFinishSpan;
int wall_face_spans(Json *walls, Json *wall, const Faces *faces, WallFinishSpan **out);
double room_wall_height(const Faces *f, int index, double fallback);
double ceiling_base(const Faces *f, int index, double fallback);
const char *room_kind(Library lib, Json *p, Json *tag);
const char *room_function(Library lib, Json *p, Json *tag);
void normalize_room_tags(Json *p);
const char *room_name(Library lib, Json *p, Json *tag);
bool room_counts(Library lib, Json *p, Json *tag, bool conditioned);
bool living_room_area(const Faces *f, int index, Json *level);
bool room_living(Json *p, const Faces *f, int index, Json *level);
void ceiling_corners(Json *plane, V q[4]);
Json *definition(Library lib, Json *obj);
uint32_t material(Library lib, const char *name, uint32_t fallback);
uint32_t color(const char *hex, uint32_t fallback);
bool valid_color(const char *hex);
typedef struct {
    V *points;
    int count;
    double top, step;
    bool ramp, landing;
    V front[2], back[2];
    double start, end;
    int index, flight;
    bool first_step, last_step, last;
} Tread;
typedef void (*TreadVisitor)(void *context, const Tread *step);
typedef struct {
    Bounds box, local;
    double base, rise, landing_area, ramp_area;
    int flights[2];
    int risers, treads;
    V label, bottom[2], top[2], break_a, break_b;
    Json *upper, *bottom_landing, *top_landing;
    double tread, riser, floor, floor_height, run_lock, path, break_at;
    int break_index, break_flight;
    bool down, reaches_above, has_break, high_riser, short_tread;
} StairLayout;
double spiral_well_half(Json *o);
double down_drop(Json *p, Json *level);
void fit_stair_run(Json *p, Json *o, double run0, bool minimum);
V stair_center(Json *p, Json *o);
bool reverse_stair(Json *p, Json *o);
bool convert_stair(Json *p, Json *o, const char *type);
Json *stair_seed(Json *p, Json *level, int kind);
Json *new_stair(Json *p, Json *level, int kind, V a, V b, bool down);
void normalize_stairs(Json *p, bool loading);
double stair_surface(Json *p, Json *o, V pos, double near_z);
bool walk_step(Json *p, int *floor_index, V start, V end, double *height);
typedef struct WalkSite WalkSite;
typedef struct WalkWorld WalkWorld;
WalkWorld *walk_world(Json *p, const WalkSite *site);
void free_walk_world(WalkWorld *w);
bool camera_crosses(V from, V to, V a, V b, double clearance);
bool camera_bump(const WalkWorld *w, V from, V to, double eye);
bool walking_step(const WalkWorld *world, int *floor_index, V start, V end, double *height, double eye,
                  bool bump);
WalkSite *walk_site(Json *p);
double walk_site_height(const WalkSite *site, V pos, double limit);
double walk_level_base(Json *p, Json *level, const WalkSite *site, V pos);
void walk_site_free(WalkSite *site);
double walk_base_at(Json *p, Json *level, V pos);
bool walk_step_on(Json *p, int *floor_index, V start, V end, double *height, const WalkSite *site);
extern const char *const stair_types[8];
StairLayout stair_layout(Json *plan, Json *stair, TreadVisitor visitor, void *context);
void landscape_model(Scene *s);
void site_normalize(Json *p, bool loading);
void terrain_forget(Document *d);
void terrain_rebuild(Document *d);
bool terrain_outdated(Document *d);
void terrain_reset(Document *d);
void terrain_commit(Document *d);
bool fit_terrain(Json *p);
Json *site_floor(Json *p);
Bounds site_bounds(Json *p);
Bounds site_building_bounds(Json *p);
Bounds site_perimeter_bounds(Json *p);
Json *site_footprints(Json *p);
Json *site_path(Json *o, bool closed);
const char *site_surface(Json *p, Json *o);
double site_run_length(Json *o);
double site_path_length(Json *pts, bool closed);
V site_path_at(Json *pts, bool closed, double s, V *dir);
double site_project(Json *pts, bool closed, V p, double *s, V *on, int *seg);
typedef struct TerrainField {
    Bounds box;
    int nx, ny;
    double dx, dy, datum, grade, low, high;
    double *z;
    Json *rings;
    V reference;
    int refs;
    Json *perimeter;
    struct ContourMap *contours;
    struct TerrainBand *bands;
    int band_samples;
} TerrainField;
TerrainField *terrain_field(Json *p);
TerrainField *terrain_compute(Json *p);
double terrain_value(TerrainField *field, V at0);
double site_height(TerrainField *field, V at0, double fallback);
#define TERRAIN_DROP .6
double landscape_height(TerrainField *field, V at0, double grade);
double terrain_bottom(TerrainField *field, Json *terrain);
double paving_height(TerrainField *field, Json *paved, V pos, double grade);
bool terrain_inside(TerrainField *field, V at0);
void terrain_free(TerrainField *field);
typedef void (*GroundTriangle)(void *ctx, V a, V b, V c);
void terrain_triangles(TerrainField *field, Json *rings, GroundTriangle visit, void *context);
void terrain_skirt(Scene *s);
typedef void (*Contour)(void *context, V a, V b, double z, bool primary);
typedef void (*ContourPath)(void *context, const V *path, int n, double z, bool primary);
void free_contours(struct ContourMap *map);
double contour_interval(Json *terrain, Units u);
void contour_label(char out[64], Json *terrain, Units u, double z);
int terrain_contours(TerrainField *field, Json *terrain, Units u, ContourPath visit, void *context);
void terrain_mesh(Json *p, Scene *scene, Contour contour, void *context);
void footprint(V p, double angle, double w, double d, V corners[4]);
void model_symbol(Json *w, Json *o, Json *def, V *center, double *rot, double *sx, double *sy);
#endif
