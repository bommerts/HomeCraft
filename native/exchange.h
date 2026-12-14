#ifndef OPEN_ARCHITECT_EXCHANGE_H
#define OPEN_ARCHITECT_EXCHANGE_H
#include "desktop.h"

/* Source geometry is stored once in cadData. Visitors receive a transformed
   primitive, with its original DXF layer and current plan layer. */
typedef enum { IMPORT_PATH, IMPORT_CIRCLE, IMPORT_ARC, IMPORT_LABEL, IMPORT_POINT } ImportKind;
typedef struct {
    ImportKind kind;
    Json *source, *owner;
    const char *layer, *mapped, *dash;
    uint32_t color;
    double weight;
    V anchor, *points;
    int n;
    bool fill, hatch, closed;
    double radius, angle, sweep, spacing, height;
} ImportElement;
typedef bool (*ImportVisitor)(void *ctx, const ImportElement *element);
enum { IMPORT_DRAW_LIMIT = 40000, IMPORT_SNAP_LIMIT = 20000, IMPORT_LAYER_LIMIT = 4096 };
bool visit_import(Json *p, Json *imp, bool displayed, int *remaining, ImportVisitor visit, void *ctx);
Json *import_layers(Json *p);
typedef enum { CAD_MAP_PLACED, CAD_MAP_NEW, CAD_MAP_WALLS } CadLayerMode;
bool edit_import_layers(HWND owner, Json *layers, Json *shapes, Json *options, CadLayerMode mode);
void map_cad_layers(Json *options, Json *layers, const char *key);
bool cad_layer_hidden(Json *options, const char *name);
Json *place_import(Json *p, Json *data, const char *level, V pos, Json *mapping);
bool import_specification(Json *o);
bool resize_import(Json *o, int grip, V start, V dest, bool shift);
uint32_t cad_aci(int index);
int cad_nearest(uint32_t rgb0, bool fill);
uint32_t cad_paper_color(uint32_t rgb0, bool fill, bool mono);

/* Imported coordinates stay in source units with Y up until placement.
   This also preserves elevations and circular bulges for conversion. */
typedef struct {
    V pos;
    double z, bulge;
} DxfVertex;
typedef struct {
    ImportKind kind;
    int layer, weight;
    uint32_t rgb;
    const char *dash;
    DxfVertex *v;
    int n;
    V anchor;
    double radius, angle, sweep, spacing, height, z;
    char *label;
    int align, baseline;
    bool closed, fill, hatch, ellipse, skip, mesh;
} DxfItem;
typedef struct {
    Json *layers;
    DxfItem *items;
    int count, capacity, units, measurement, skipped;
    size_t points, text_bytes;
    Bounds extent;
    char version[48];
} DxfFile;
typedef struct {
    const char *id;
    int code;
    double scale;
} DxfUnit;
extern const DxfUnit dxf_units[6];
const DxfUnit *dxf_unit(const char *name);
const DxfUnit *dxf_guess(const DxfFile *file);
void free_dxf(DxfFile *file);
DxfFile *parse_dxf(const char *data, size_t size);
DxfFile *read_dxf(const wchar_t *path);
DxfFile *read_dwg(const wchar_t *exe, const wchar_t *path);
int import_drawing(const wchar_t *path, const wchar_t *exe);
Json *dxf_data(DxfFile *file, const char *key, const char *name, Json *options, V *origin);
void dxf_bounds(Bounds *out, const DxfItem *item);
bool dxf_bulge(V a, V b, double bulge, V *center, double *radius, double *start, double *sweep);

typedef struct {
    V a, b;
    double thickness;
} WallTrace;
typedef struct {
    bool pairs;
    double thickness, minimum, maximum, join, shortest, gap;
} TraceOptions;
int trace_cad_walls(const WallTrace *input, int n, TraceOptions options, WallTrace **out);
bool cad_walls_available(void);
bool convert_cad_walls(void);

/* Feed the same plan geometry to GDI and file output. Coordinates here are
   still in plan inches. Only the writer changes units and vertical axis. */
typedef struct DxfWriter DxfWriter;
DxfWriter *dxf_begin(Json *options);
bool dxf_finish(DxfWriter *w, FILE *out);
bool dxf_floor_plan(DxfWriter *w, int index, Json *options);
bool dxf_write(FILE *out, Json *options);
bool save_dxf(const wchar_t *path, Json *options);
bool save_dwg(const wchar_t *exe, const wchar_t *path, Json *options);
bool export_drawing(int command);
void dxf_layer(DxfWriter *w, const char *name, bool source);
void dxf_circle(DxfWriter *w, V c, double radius, double angle, double sweep, COLORREF ink, COLORREF fill,
                double width, int dash);
void schedule_dxf(DxfWriter *w, Json *t, Json *o, COLORREF ink);
void dxf_path(DxfWriter *w, const V *p, int n, bool closed, COLORREF stroke, COLORREF fill, double width,
              int dash);
void dxf_pattern(DxfWriter *w, const V *p, int n, COLORREF color0, double angle, double spacing, bool crossed);
void dxf_caption(DxfWriter *w, V p, const char *text0, double size, double angle, COLORREF ink, UINT align,
                 int baseline);
bool dxf_shape(DxfWriter *w, Json *o);
bool dxf_primitive(DxfWriter *w, const ImportElement *e);
bool dxf_face(DxfWriter *w, const V3 q[3], uint32_t color0);
bool dxf_ready(const DxfWriter *w);
bool dxf_centerlines(const DxfWriter *w);
FILE *scratch_stream(void);

typedef struct {
    V3 lo, hi;
    int triangles;
} ModelBounds;
Json *model_options(int command);
bool model_bounds(Json *options, ModelBounds *bounds);
bool save_model(const wchar_t *path, Json *options);
bool export_model(int command);
#endif
