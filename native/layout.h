#ifndef OPEN_ARCHITECT_LAYOUT_H
#define OPEN_ARCHITECT_LAYOUT_H
#include "desktop.h"

/* Sheet viewports, plan images and CAD output temporarily use a different
   floor, zoom and layer set. The active editing view stays untouched. */
typedef struct {
    Faces faces;
    PlanPalette colors;
    V center;
    double zoom;
    int level, width, height;
    bool printing, ghost, above, monochrome;
    Json *active;
    char *value;
} PlanWindow;
PlanWindow begin_plan_output(int level, Json *options, V center, double zoom, int width, int height);
void end_plan_output(PlanWindow state);
typedef struct {
    int width, height, level, logical_width, logical_height;
    V center;
    double zoom;
} ImageLayout;
bool image_layout(Json *o, bool three, ImageLayout *out);
bool save_view_image(const wchar_t *path, Json *o, bool three);
bool export_plan_image(void);
bool capture_picture(const wchar_t *path, int w, int h, Json *options);
bool write_current_png(FILE *f);
bool camera_picture(Json *picture, Json *camera, int width, int height);
bool picture_jpeg(Json *picture, BYTE *pixels, int width, int height);
struct IWICImagingFactory;
bool svg_picture(struct IWICImagingFactory *factory, const wchar_t *path, int limit, uint32_t **pixels,
                 int *width, int *height);
Bounds measure_output(void);

#define MAX_SHEETS 128
#define SHEET_DPI 102
#define MAX_SHEET_ITEMS 2048
#define MAX_REVISIONS 2048
#define MAX_LAYOUT_IMAGES (12u * 1024u * 1024u)
#define MAX_LAYOUT_PICTURES 256
#define PAPER_CHOICES                                                                                          \
    "letter=Letter|legal=Legal|tabloid=Tabloid|arch-c=ARCH C|arch-d=ARCH D|arch-e=ARCH "                       \
    "E|a4=A4|a3=A3|a2=A2|a1=A1"
#define ORIENTATION_CHOICES "landscape=Landscape|portrait=Portrait"
#define SCALE_CHOICES                                                                                          \
    "1/16=1/16 in per foot|3/32=3/32 in per foot|1/8=1/8 in per foot|3/16=3/16 in per foot|1/4=1/4 in per "    \
    "foot|3/8=3/8 in per foot|1/2=1/2 in per foot|3/4=3/4 in per foot|1=1 in per foot|1:200|1:100|1:50|"       \
    "1:20|1-1/2=1-1/2 in per foot|3=3 in per foot|6=6 in per foot|12=12 in per foot (full size)|"              \
    "1:10|1:5|1:2|1:1=1:1 (full size)"
#define MASTER_ID "__master__"
#define SHEET_GRID 0.0625
typedef struct {
    const char *id;
    double w, h;
} PaperSize;
typedef struct {
    const char *name;
    double divisor;
} DrawingScale;
typedef struct {
    double w, h, m, right, bottom, pad;
} PaperFrame;
extern const PaperSize paper[10];
extern const DrawingScale scales[21];
int scale_index(Json *o);
PaperFrame sheet_frame(Json *layout, Json *s);
void fit_item(Json *layout, Json *s, Json *o);
Bounds sheet_plan_extent(Json *o);
void plan_title(Json *l, char buf[256]);
const char *elevation_title(const char *side);
void refit_box(Json *o);
void adjust_paper(Json *layout, Json *s);
void free_position(Json *layout, Json *s, Json *o);
bool sheet_space(Json *layout, Json *s, Json *skip, V dim, double gap, V *pos);
int schedule_split(Json *table, Json *o, V space);
int schedule_columns(Json *table, Json *o);
void number_all(Json *a);
int sheet_grips(Json *layout, Json *s, Json *o, V out[8]);
Json *add_plan(Json *layout, Json *sheet);
void renumber(Json *sheets);
Json *sheet_items(Json *layout, Json *s);
Json *layout_draft(Json *p);
bool apply_layout(Json *p, Json *layout);
Json *layout_page_zero(Json *layout);
Json *insert_sheet(Json *layout, int at0, Json *source, bool duplicate);
bool delete_sheet(Json *layout, int index);
bool exchange_sheet(Json *layout, int index, int destination);
int page_range(const char *text0, int pages, int out[MAX_SHEETS]);
int output_pages(Json *sheets, int page, Json *choice, int out[MAX_SHEETS]);
void pdf_name(wchar_t path[32768], Json *layout, Json *page, bool quick);
Json *sheet_view(Json *layout, Json *s, int cmd, Json *source, const char *side);
Json *send_sheet_view(Json *layout, Json *sheet, int cmd, Json *source, Json *options);
bool sheet_elevations(Json *layout, Json *sheet, int scale);
V sheet_placement(Json *layout, Json *sheet, Json *o, V center, bool snap);
void link_sheet_camera(Json *o, Json *source);
bool default_pages(Json *layout, bool replace);
const char *item_layer(Json *o);
bool sheet_hidden(Json *layout, Json *o);
bool two_point_item(Json *o);
const char *sheet_item_name(Json *o);
Bounds sheet_bounds(Json *layout, Json *s, Json *o);
int sheet_hit(Json *layout, Json *s, V pos, double tolerance);
V sheet_point(V pos, bool snap);
Json *draw_sheet_item(Json *layout, Json *s, int cmd, V from, V to);
void resize_sheet_item(Json *o, Json *original, int handle, V to, bool aspect);
void sheet_dimension(Json *layout, Json *s, Json *o, char out[64]);
Json *layout_table(Json *layout, Json *s, Json *o);
Json *drawing_setup(Json *p);
Json *quick_page(Json *p, Json *setup, bool fit);
Json *quick_sheets(Json *p, Json *setup);
bool scale_fits(Json *p, Json *setup);
bool layout_picture(Json *layout, Json *s, const wchar_t *path, V at0);
bool replace_layout_picture(Json *layout, Json *o, const wchar_t *path);
Json *copy_sheet_pictures(Json *layout, Json *items);
bool paste_sheet_pictures(Json *layout, Json *items, Json *pictures);
void page_macros(char out[4096], const char *s, Json *layout, Json *sheet);
double paper_text_width(const char *s, bool bold, bool upper);
int paper_advance(wchar_t c, bool bold);
void paper_line(HDC dc, RECT r, const wchar_t *w, int n, int align);
double sheet_text(HDC dc, Json *layout, Json *sheet, Json *o);
bool draw_page(HDC dc, Json *layout, Json *s, RECT area, Json *selection);
bool draw_layout_page(HDC dc, Json *layout, Json *s, RECT area);
typedef enum { PRINT_COLOR, PRINT_GRAY, PRINT_BW } PrintColor;
typedef struct {
    PrintColor color;
    bool fine;
} SheetStyle;
COLORREF output_color(SheetStyle style, COLORREF color0, bool fill);
bool output_records(HDC dc, HENHMETAFILE emf, RECT *area, SheetStyle style, ENHMFENUMPROC writer,
                    void *context);
bool draw_output(HDC dc, Json *layout, Json *s, RECT area, SheetStyle style);
bool write_styled_pdf(FILE *f, Json *layout, const int *order, int n, SheetStyle style);
bool write_layout_pdf(FILE *f, Json *layout, const int *order, int n);
bool print_pages(HWND owner, Json *layout, const int *order, int n, bool actual, SheetStyle style);
void sheet_output(HWND owner, Json *layout, int page, bool pdf, bool current);
bool setup_drawing_sheet(HWND owner);
void quick_output(HWND owner, int cmd);
Bounds plot_extent(Json *o);
bool draw_plot(HDC dc, RECT r, Json *o, double dpi, bool output);
bool plot_stale(Json *o);
bool refresh_plot(Json *o);
void clear_plots(int cmd);
bool update_plots(Json *layout, int cmd);
int plot_segments(Json *o, int style);
#endif
