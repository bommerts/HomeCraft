#ifndef DESKTOP_H
#define DESKTOP_H
#include "house.h"
#include <windows.h>
#include <windowsx.h>
#include <commctrl.h>
#include <commdlg.h>
#include <shellapi.h>
#include <gl/GL.h>
#include <gl/GLU.h>

enum Command {
    SELECT_TOOL = 100,
    EXTERIOR,
    INTERIOR,
    DIVIDER,
    HALF_WALL,
    FOUNDATION,
    ROOM,
    DOOR,
    WINDOW_TOOL,
    OPENING,
    STAIR,
    BEAM,
    LINE_TOOL,
    RECT_TOOL,
    CIRCLE_TOOL,
    ARC_TOOL,
    TEXT_TOOL,
    DIMENSION,
    ARROW,
    PLACE,
    PAINT_TOOL,
    PATIO,
    DRIVE,
    SIDEWALK,
    DECK,
    COLD,
    HOT,
    DRAIN,
    DUCT,
    WIRE,
    BREAK_TOOL,
    SITE_BOUNDARY,
    SITE_POINT,
    SITE_LINE,
    SITE_HILL,
    SITE_VALLEY,
    WALK_PATH,
    END_TOOLS,
    NEW_PLAN,
    OPEN_PLAN,
    SAVE_PLAN,
    SAVE_AS,
    PRINT_PLAN,
    EXIT_APP,
    UNDO,
    REDO,
    CUT,
    COPY_ITEM,
    PASTE,
    DELETE_ITEM,
    SPEC,
    DEFAULTS,
    ROTATE_ITEM,
    MIRROR,
    HINGE,
    SWING,
    GRID,
    FIT,
    ZOOM_IN,
    ZOOM_OUT,
    LIBRARY_PANEL,
    LAYERS_PANEL,
    UP_FLOOR,
    DOWN_FLOOR,
    NEW_FLOOR,
    BASEMENT,
    FLOOR_SPEC,
    ROOF,
    DELETE_ROOF,
    AUTO_DIM,
    AREA_LIST,
    CSV_FILE,
    OBJ_FILE,
    STL_FILE,
    DXF_FILE,
    DXF_ALL_FILE,
    DWG_FILE,
    DWG_ALL_FILE,
    DXF_OPEN,
    HELP_KEYS,
    ABOUT,
    RECOVER,
    TOGGLE_SIDE,
    PLAN_VIEW,
    ORBIT_VIEW,
    WALK_VIEW,
    FRAME_VIEW,
    FRONT_VIEW,
    SIDE_VIEW,
    ISO_VIEW,
    FLOOR_VIEW,
    INSERT_LEVEL,
    SWAP_UP,
    SWAP_DOWN,
    REMOVE_LEVEL,
    REVERSE_WALL,
    ROOM_BOUNDARY,
    SAVE_CAMERA,
    LOAD_CAMERA,
    CLAY,
    LINE_MODE,
    SHADED,
    SHOW_GHOST,
    SHEETS,
    PDF_FILE,
    PNG_FILE,
    GLB_FILE,
    GLTF_FILE,
    USDZ_FILE,
    DAE_FILE,
    STUDIO_FILE,
    DXF3D_FILE,
    ESTIMATE,
    ESTIMATE_FILE,
    SELECT_ALL,
    SITE_SETUP,
    SITE_CLEAR,
    SITE_BUILD,
    SITE_UNDO_POINT,
    CAD_WALLS,
    CAD_TERRAIN,
    IFC_OPEN,
    IFC_FILE,
    BINARY_PLAN_OPEN,
    TRACE_FILE,
    PANORAMA_FILE,
    WALK_FILE,
    ORBIT_FILE,
    PATH_FROM_CAD,
    SUN_SPEC,
    SUN_ANGLE,
    CHECK_UPDATES,
    STAIR_KIND = 400,
    TREE = 500,
    SEARCH,
    FLOORS,
    TABS,
    PANELS,
    TOOLBAR,
    TOOLS,
    TEMPLATES = 1000,
    STYLES = 1100,
    UNITS_MENU = 1280,
    ROOM_TYPES = 1300,
    WALL_TYPES = 2000,
    LAYER_SETS = 3000,
    RECENT_PLAN = 4000,
    CLEAR_RECENT = 4010,
    AUTO_ARCHIVES,
    FILE_DETAILS,
    FRAME_ORTHO,
    IMPORT_PROFILE,
    VIEW_SWAP = 4100,
    VIEW_NEXT,
    VIEW_PREVIOUS,
    VIEW_TABS,
    VIEW_HORIZONTAL,
    VIEW_VERTICAL,
    VIEW_MORE,
    VIEW_CLOSE,
    VIEW_CLOSE_3D,
    VIEW_CLOSE_ALL,
    VIEW_CLOSE_OTHERS,
    VIEW_RENAME,
    VIEW_PROJECT,
    VIEW_TAB_PICKER,
    VIEW_FIRST = 4200,
    VIEW_LIMIT = 4232,
    DOCK_FIRST = 4300,
    DOCK_RESTORE = 4350,
    REPLACE_LIBRARY,
    BAR_RESET = 4400,
    BAR_PALETTE,
    BAR_DROPDOWN,
    BAR_CONFIG = 4410,
    BAR_SIZE = 4420,
    BAR_TOGGLE = 4500,
    PREFERENCES = 5000,
    USER_TEMPLATES,
    SAVE_TEMPLATE,
    SAVE_DEFAULTS,
    IMPORT_DEFAULTS,
    RESET_DEFAULTS,
    PLAN_INFO,
    ACTION_HISTORY,
    TOOL_SEARCH,
    TOGGLE_TOOLBARS,
    TOGGLE_STATUS,
    OBJECT_SNAPS,
    ANGLE_SNAPS,
    GRID_SNAPS,
    CROSSHAIRS,
    COLOR_MODE,
    SHOW_ABOVE,
    SPLIT_VIEW,
    ZOOM_BACK,
    ZOOM_SELECTION,
    PROJECT_PANEL,
    TOOLS_PANEL,
    REBUILD,
    WALL_DEFAULTS,
    GO_TO_LEVEL,
    DIM_DEFAULTS,
    ELECTRICAL_DEFAULTS,
    FRAMING_DEFAULTS,
    MATERIAL_PANEL,
    STYLE_LIBRARY,
    EDIT_SEARCH,
    DELETE_OBJECTS,
    SHOW_LINE_WEIGHTS,
    LY_SEND,
    LY_TEXT,
    LY_CALLOUT,
    LY_DIM,
    LY_LINE,
    LY_ARROW,
    LY_RECT,
    LY_CIRCLE,
    LY_CLOUD,
    LY_PAGES,
    LY_REVISIONS,
    LY_ZOOM_IN,
    LY_ZOOM_OUT,
    LY_FIT,
    LY_IMAGE,
    LY_OUTLINE,
    LY_NEW,
    LY_PLAN_PDF,
    LY_SHEET_PDF,
    LY_PREVIEW,
    LY_SETUP,
    LY_AFTER,
    LY_BEFORE,
    LY_COPY,
    LY_DELETE,
    LY_UP,
    LY_DOWN,
    LY_CHANGE,
    LY_RENUMBER,
    LY_DEFAULTS,
    LY_PAGE_INFO,
    LY_TITLE,
    LY_MASTER,
    LY_DISPLAY,
    LY_PLAN,
    LY_3D,
    LY_ELEVATION,
    LY_SCHEDULE,
    LY_UPDATE,
    LY_LIVE,
    LY_PLOTS,
    LY_REVISION,
    LY_PREV,
    LY_NEXT,
    SAMPLE_HOUSE,
    SCHEDULES,
    SCHED_DOOR,
    SCHED_WINDOW,
    SCHED_FINISH,
    SCHED_WALL,
    SCHED_NOTE,
    COST_FLOOR,
    COST_SELECTED,
    COST_ROOM,
    COST_MASTER,
    COST_MANAGE,
    COST_REPORT,
    COST_PULL,
    COST_PUSH,
    R_PBR,
    R_GLASS,
    R_TECH,
    R_WATER,
    R_HAND,
    R_DUO,
    R_NEXT,
    R_PREV,
    R_OPTIONS,
    R_REFLECT,
    R_DEPTH,
    R_SLICE,
    R_DENOISE,
    R_ROTATE,
    R_EDGES,
    R_AO,
    R_BLOOM,
    R_SKY,
    R_BACKDROP,
    R_IMPORT,
    R_EXPORT,
    R_TRACE,
    R_BAR,
    SUN_DATE,
    SUN_STUDY,
    SUN_IMAGES,
    SUN_NOW,
    SUN_ON,
    SUN_MOVE,
    MOON_MOVE,
    SUN_NIGHT,
    SUN_SHAPE,
    SUN_CLEAR,
    CAM_VR,
    WALK_RECORD,
    WALK_PAUSE,
    WALK_STOP_RECORD,
    WALK_FRAME,
    WALK_PLAY,
    WALK_STOP,
    WALK_KEY_DELETE,
    WALK_PREVIEW,
    WALK_KEY_ADD,
    NAV_ORBIT,
    NAV_PAN,
    NAV_DOLLY,
    NAV_TILT,
    NAV_CENTER,
    NAV_FOCUS,
    NAV_SELECTION,
    KEY_ORBIT,
    KEY_PAN,
    KEY_DOLLY,
    KEY_TILT,
    NAV_FORWARD,
    NAV_BACK,
    NAV_LEFT,
    NAV_RIGHT,
    NAV_UP,
    NAV_DOWN,
    NAV_IN,
    NAV_OUT,
    NAV_ORBIT_UP,
    NAV_ORBIT_DOWN,
    NAV_ORBIT_LEFT,
    NAV_ORBIT_RIGHT,
    NAV_TILT_UP,
    NAV_TILT_DOWN,
    NAV_TURN_LEFT,
    NAV_TURN_RIGHT,
    NAV_SPIN,
    NAV_SHADOW,
    NAV_HIDE,
    NAV_CAPTURE,
    AXES_FLOAT,
    AXES_FIXED,
    AXES_ORIGIN,
    CAM_PLACE,
    CAM_SECTION,
    CAM_BACK_CLIP,
    CAM_WALL,
    CAM_OPEN,
    CAM_ORTHO,
    CAM_ORTHO_FLOOR,
    CAM_BACK,
    CAM_LEFT,
    CAM_ALL,
    CAM_EDIT,
    CAM_SAVE,
    CAM_RESET,
    CAM_POSITION,
    CAM_BAR,
    CAM_DEFAULTS,
    CAM_PATH,
    DIM_AUTO_INSIDE,
    DIM_DELETE_AUTO,
    DIM_DELETE_SHOWN,
    DIM_TEMP,
    DIM_EXTENSIONS,
    DIM_TEXT,
    DIM_MARK,
    DIM_AUTO_ROOM,
    DIM_END,
    DIM_POINTS,
    DIM_INTERIOR,
    DIM_BASELINE,
    DIM_RUNNING,
    DIM_CENTERLINE,
    DIM_ANGLE,
    DIM_TAPE,
    NOTE_TYPES,
    NOTE_FIND,
    NOTE_MACROS,
    NOTE_RICH,
    NOTE_LEADER,
    NOTE_CALLOUT,
    NOTE_MARK,
    NOTE_POINT,
    NOTE_FLAG,
    NOTE_LIST,
    NOTE_LABEL,
    NOTE_NORTH,
    NOTE_CLOUD,
    NOTE_INLINE,
    NOTE_DEFAULTS,
    NOTE_STYLES,
    NOTE_ADD_LEADER,
    NOTE_CLEAR_LEADERS,
    CAD_CLEAR_POINTS,
    CAD_INPUT_POINT,
    CAD_INPUT_LINE,
    CAD_INPUT_ARC,
    CAD_ARC_FREE,
    CAD_ARC_CENTER,
    CAD_ARC_THIRD,
    CAD_ARC_TANGENT,
    CAD_ARC_ABOUT,
    CAD_BLOCKS,
    CAD_ARROW,
    CAD_POLY,
    CAD_GUIDE,
    CAD_SPLINE,
    CAD_BOX,
    CAD_OVAL,
    CAD_ELLIPSE,
    CAD_CIRCLE_RAD,
    CAD_POINT,
    CAD_STRETCH,
    CAD_INSERT_BLOCK,
    CAD_PICK,
    CAD_MAKE_BLOCK,
    CAD_EXPLODE,
    CAD_BREAK,
    CAD_JOIN,
    CAD_FILLET,
    CAD_CHAMFER,
    CAD_SET_RADIUS,
    CAD_TRIM,
    CAD_EXTEND,
    CAD_LINE_ARC,
    CAD_CLOSE,
    CAD_SIMPLIFY,
    CAD_CONVERT,
    CAD_OFFSET,
    CAD_JOIN_CHAINS,
    CAD_DEFAULTS,
    CAD_SPLIT_LINES,
    PLANT_CHOOSE,
    PLANT_LIBRARY,
    PLANT_IMAGE,
    PLANT_GROW,
    PLANT_ZONES,
    PLANT_SCHEDULE,
    PLANT_DEFAULTS,
    SITE_CONTOURS,
    SITE_DELETE,
    SITE_BEARINGS,
    SITE_IMPORT,
    SITE_SPLINE,
    SITE_ELEVATION,
    SITE_BREAK,
    SITE_FLAT,
    SITE_RAISED,
    SITE_LOWERED,
    SITE_HOLE,
    SITE_PROPERTY,
    SITE_DRIVE_CURVE,
    SITE_DRIVE_LINE,
    SITE_WALK_CURVE,
    SITE_WALK_LINE,
    SITE_PATH,
    SITE_ROUND,
    SITE_KIDNEY,
    SITE_BED,
    SITE_BED_ROUND,
    SITE_BED_KIDNEY,
    SITE_GRASS,
    SITE_GRASS_ROUND,
    SITE_POND,
    SITE_POND_ROUND,
    SITE_POND_KIDNEY,
    SITE_STEP,
    SITE_STEP_ROUND,
    SITE_FENCE,
    SITE_WALL,
    SITE_WALL_CURVE,
    SITE_RETAIN,
    SITE_RETAIN_CURVE,
    SITE_CURB,
    SITE_CURB_CURVE,
    SITE_SET_REF,
    SITE_DEL_REF,
    SITE_CUT_HOUSE,
    PIPE_VENT,
    PIPE_GAS,
    DUCT_RETURN,
    DUCT_FLEX,
    PIPE_CONNECT,
    DUCT_CONNECT,
    MEP_REMOVE,
    MEP_DEFAULTS,
    PIPE_SCHEDULE,
    DUCT_SCHEDULE,
    PIPE_SHOW,
    DUCT_SHOW,
    MEP_XRAY,
    EL_MASTER,
    EL_AUTO_OUTLET,
    EL_FLOOR_OUTLETS,
    EL_AUTO_LIGHT,
    EL_ON,
    EL_OFF,
    EL_DELETE,
    EL_SCHEDULE,
    EL_ADJUST,
    EL_OUTLET,
    EL_GFCI,
    EL_220,
    EL_SWITCH,
    EL_LIGHT,
    EL_ADD_LIGHT,
    EL_TO_GFCI,
    EL_TO_110,
    EL_BRIGHTNESS,
    EL_LIGHT_SET,
    EL_SET_DEFAULT,
    EL_RESET_BOW,
    EL_SELECTION_ON,
    EL_SELECTION_OFF,
    TRIM_BOARDS,
    TRIM_QUOINS,
    MOLD_DEFAULTS,
    MOLD_ROOMS,
    MOLD_RESET,
    MOLD_REPORT,
    MOLD_LINE,
    MOLD_PATH,
    TRIM_BOARD,
    TRIM_QUOIN,
    MOLD_REPLACE,
    MOLD_ROOM_PATH,
    MOLD_COVERINGS,
    FX_APPLIANCES,
    FX_PLUMBING,
    FX_FIREPLACES,
    FX_REPORT,
    FX_LAND,
    CAB_DEFAULTS,
    CAB_SCHEDULE,
    CAB_LIBRARY,
    COUNTER_DRAW,
    COUNTER_HOLE,
    SPLASH_DRAW,
    CAB_BASE,
    CAB_WALL,
    CAB_TALL,
    CAB_ISLAND,
    CAB_VANITY,
    CAB_FILLER,
    CAB_WALL_FILLER,
    CAB_TALL_FILLER,
    CAB_SHELF,
    CAB_PARTITION,
    CAB_GENERATE,
    CAB_OPEN_DOORS,
    CAB_CLOSE_DOORS,
    CAB_OPEN_DRAWERS,
    CAB_CLOSE_DRAWERS,
    CAB_SET_DEFAULT,
    CAB_FRONTS,
    CAB_RESET,
    MAT_PLAN,
    MAT_NEW,
    MAT_EDIT,
    MAT_IMPORT,
    MAT_COMPONENT,
    MAT_OBJECT,
    MAT_ROOM,
    MAT_FLOOR,
    MAT_WHOLE,
    MAT_MATCH,
    MAT_BLEND,
    MAT_LIBRARY,
    MAT_REPLACE,
    MAT_PURGE,
    PAINT_PICK,
    PAINT_EDIT,
    MAT_OPTIONS,
    MAT_DUPLICATE,
    MAT_RESTORE,
    MAT_CATALOG,
    MAT_KEEP,
    SHOW_FRAME,
    FRAME_ALL,
    FRAME_PLAN,
    FRAME_JOIST,
    FRAME_RAFTER,
    FRAME_BEAM,
    FRAME_BLOCK,
    FRAME_GENERAL,
    FRAME_BEARING,
    FRAME_DIRECTION,
    FRAME_TRUSS,
    FRAME_FLOOR_TRUSS,
    FRAME_GIRDER,
    FRAME_REF,
    FRAME_SELECTED,
    FRAME_PARENT,
    FRAME_KEEP,
    FRAME_HEADERS,
    FRAME_LEVEL,
    DECK_RAIL,
    DRAW_PORCH,
    SITE_POLYGON,
    DECK_DETAILS,
    DRAW_RAILING,
    MAKE_WELL,
    ADD_STAIR_BREAK,
    REMOVE_STAIR_BREAK,
    STAIR_DEFAULTS,
    STAIR_DOWN,
    STRUCT_COLUMN,
    STRUCT_SOFFIT,
    REBUILD_ROOF,
    AUTO_ROOF,
    EDIT_ROOFS,
    ROOF_PLANE,
    GABLE_LINE,
    ROOF_JOIN_TOOL,
    SKY_LIGHT,
    ROOF_HOLE,
    DORMER,
    FLOAT_DORMER,
    GABLE_WINDOW,
    REMOVE_GABLE,
    JOIN_ROOFS,
    GABLE_WALLS,
    HIP_WALLS,
    FOUNDATION_DEFAULTS,
    FOUNDATION_AUTO,
    FOUNDATION_SELECT,
    FOUNDATION_REMOVE,
    SLAB_DRAW,
    SLAB_EDGE,
    SLAB_CUT,
    ROUND_PIER,
    SQUARE_PAD,
    ROOM_DEFINITIONS,
    AUTO_ROOM_NAMES,
    CEILING_MENU,
    FLAT_CEILING,
    VAULT_CEILING,
    CATHEDRAL,
    TRAY_CEILING,
    COFFER_CEILING,
    NO_CEILING,
    CEILING_PLANE,
    DELETE_CEILINGS,
    MAKE_UNIT,
    EXPLODE_UNIT,
    OPEN_2D,
    CLOSE_2D,
    OPEN_3D,
    CLOSE_3D,
    SLIDING_DOOR,
    GARAGE_DOOR,
    BAY_WINDOW,
    BOW_WINDOW,
    OPENING_DEFAULTS,
    POLYGON_ROOM,
    FIX_WALLS,
    WALL_TYPES_EDIT,
    WALL_HATCH,
    WALL_REGION,
    SLAB_FOOTING,
    PONY_WALL,
    GLASS_WALL,
    GLASS_PONY,
    CURVE_EXT,
    CURVE_INT,
    CURVE_FOUND,
    CURVE_HALF,
    CURVE_PONY,
    KEY_EDITOR,
    PASTE_HOLD,
    COPY_IN_PLACE,
    DUPLICATE_ITEM,
    COPY_POSITION,
    POSITION_PASTE,
    NEXT_HIT,
    TRANSFORM,
    MULTIPLE_COPY,
    PARALLEL_ITEM,
    POINT_MOVE,
    CENTER_ITEM,
    REFLECT_ITEM,
    ADD_BREAK,
    ENTITY_LAYER,
    ALIGN_ITEMS,
    LAYER_PAINT,
    LAYER_PICK,
    MANAGE_LAYERS,
    NEW_LAYER,
    LAYER_PRESETS,
    ZOOM_REGION,
    PAN_TOOL,
    NEW_WALL_OPTIONS,
    RESET_WALL_OPTIONS,
    NEW_OPENING_OPTIONS,
    RESET_OPENING_OPTIONS,
    NEW_BEAM_OPTIONS,
    RESET_BEAM_OPTIONS,
    NEW_DECK_OPTIONS,
    RESET_DECK_OPTIONS,
    DECK_TO_ROOM,
    NEW_STAIR_OPTIONS,
    RESET_STAIR_OPTIONS,
    NEW_ROOF_OPTIONS,
    RESET_ROOF_OPTIONS,
    NEW_SITE_OPTIONS,
    RESET_SITE_OPTIONS,
    DORMER_DEFAULTS,
    IMAGE_PLAN,
    IMAGE_3D,
    MODEL_EXPORT,
    WALK_SELECTED_FILE,
    NEW_SHAPED_STAIR,
    FIT_BUILDING,
    FIT_MODEL,
    EXIT_CAMERA,
    CAM_ISO_PREV,
    CAM_ISO_NEXT,
    CAM_LOWER,
    LIBRARY_ITEM = 12000
};
typedef struct {
    double width, height;
    int kind;
    char style[32];
} WallPreset;
typedef struct {
    double width, depth, top;
    int plies;
    bool drywall, fixed;
} BeamPreset;
typedef struct {
    char material[256], edges[16], style[32];
    double height, rail;
    bool fixed, steps;
} DeckPreset;
typedef struct {
    double width[8], tread, rotation[9];
    char rails[8], style[32];
} StairPreset;
typedef struct {
    V3 lo, hi;
    bool valid, has_frame;
} ViewBox;
typedef struct {
    V *points, delta;
    Bounds box;
    int n, capacity;
    bool limited, placed;
} PasteOutline;
typedef struct {
    HWND main, canvas, gl, tab, view_list, status;
    HINSTANCE instance;
    HFONT font;
    int dpi;
    HGLRC rc;
    HDC dc;
    GLuint list;
    GLuint outline_list, feature_list, pane_list;
    bool feature_limited;
    uint64_t outline_selection;
    struct MirrorBook *mirrors;
    V image_eye;
    bool turning_plants;
    Json *lens;
    double focus_length;
    bool camera_moved, alternate_camera;
    ViewBox fit_box;
    double fit_aspect;
    uint64_t fit_revision;
    int mouse_nav, key_nav, click_nav, drag_nav;
    double spin, drag_speed;
    ULONGLONG nav_time, drag_time;
    HWND camera_bar, camera_title;
    GLuint *texture_names;
    int texture_count;
    struct RoomCard *room_cards;
    int card_count;
    Document doc;
    Library lib;
    Faces faces;
    Json *room_refs;
    Json *preview_member;
    Json *preview_hosts;
    bool thin_lines, spec_edit;
    Json *sel, *item, *clipboard, *style, *wire, *draft_path;
    Json *structure_items[2];
    double structure_angles[2];
    PasteOutline paste;
    V last_walk_click;
    bool walk_click_valid;
    int picked_frame;
    Json *wire_first, *wire_press;
    bool wire_chained, wire_star;
    Json *prefs, *templates, *catalog;
    wchar_t catalog_path[1024], roaming[640];
    wchar_t preferences_path[1024], templates_path[1024];
    char action[128];
    bool tiled, above, hide_above, crosshairs, snap_active;
    char reference_level[512];
    int snap_kind;
    V snapped;
    int edit_mode, edit_step, marquee, copy_mode;
    bool resume_tool;
    bool drag_copy, drag_ctrl, drag_shift;
    bool context_selection, chorded, press_moved, deselected, have_click, double_wall, dim_extensions;
    bool chain_press, chain_next, chain_placed, press_alt, suppress_double;
    UINT press_button;
    WPARAM press_keys;
    V press_pixel, last_click, chain_start;
    int variant, lights_mode;
    WallPreset wall_preset[12];
    BeamPreset beam_preset;
    DeckPreset deck_preset[3];
    StairPreset stair_preset;
    struct {
        char style[32], material[6][64];
        double height;
    } site_preset;
    struct {
        double pitch, overhang, ceiling_pitch;
        bool pitch_set, overhang_set, shaft, ceiling_pitch_set;
        char shape[12];
        char lock[16];
    } roof_preset;
    Json *render_tabs, *render_preview;
    HWND render_bar;
    bool stair_down, stair_lock_top;
    Json *tool_options, *sketch;
    Json *cad_points, *arc_track;
    bool sketch_closed;
    void (*sketch_done)(Json *points);
    bool bending;
    V bend_a, bend_b;
    char picked_layer[512];
    V edit_start;
    struct {
        V center;
        double scale;
    } zoom_history[50];
    int zoom_count;
    ULONGLONG wheel_tick;
    Json *others[4095];
    int others_count;
    int stair_kind;
    int level, tool, view, mode, width, height, drag, handle, tiled_view;
    uint64_t recovery_revision, recovery_time;
    double zoom, yaw, pitch, distance, eye, fov, placement_angle, walk_base;
    V center, start, end, mouse, last, target;
    V model_pixel, picked_normal;
    Json *picked_owner;
    bool model_hover, corner_hover;
    struct {
        Json *wall;
        V a, b, normal;
        double base;
    } region_drag;
    bool mep_xray, grid, ghost, side, rebuild, chain, sync, printing, monochrome;
    bool image_output, image_failed;
    char typed[96];
    wchar_t path[32768], recovery[1024];
} App;
extern App app;

// Store control sizes in 96 dpi units. Canvas, monitor and input coordinates
// are device pixels. Drawing coordinates and printed page sizes stay in inches.
static inline int ui_dpi(void) {
    return app.dpi >= 96 && app.dpi <= 768 ? app.dpi : 96;
}
// Input tolerances, annotation sizes and tool handles are measured in
// logical pixels. Exports supply an independent page transform.
static inline double tool_zoom(void) {
    return app.printing ? app.zoom : app.zoom * (96.0 / ui_dpi());
}
static inline int ui_px(int units0) {
    return MulDiv(units0, ui_dpi(), 96);
}
static inline int ui_units(int pixels) {
    return MulDiv(pixels, 96, ui_dpi());
}
static inline int ui_metric(int id0) {
    return GetSystemMetricsForDpi(id0, (UINT)ui_dpi());
}
static inline int window_dpi(HWND h) {
    UINT dpi = GetDpiForWindow(h);
    return dpi >= 96 && dpi <= 768 ? (int)dpi : ui_dpi();
}

static inline void select_one(Json *o) {
    app.context_selection = false;
    if (!o || app.sel != o) {
        app.dim_extensions = false;
        app.picked_frame = -1;
    }
    if (!o)
        app.copy_mode = 0;
    app.sel = o;
    app.others_count = 0;
}
static inline int selection_count(void) {
    return app.sel ? app.others_count + 1 : 0;
}
static inline Json *selected_at(int i) {
    return i ? app.others[i - 1] : app.sel;
}
bool selected(Json *o);
bool toggle_selection(Json *o);
Json *drawing_entity(Json *p, const char *identifier);
bool open_edit_path(Json *o);
Json *editable_ring(Json *o);
enum {
    GRIP_MOVE = 3,
    GRIP_ROTATE,
    GRIP_SWING,
    GRIP_JAMB_A,
    GRIP_JAMB_B,
    GRIP_CURVE_A,
    GRIP_CURVE_B,
    GRIP_CONNECT,
    GRIP_SITE_REFERENCE,
    GRIP_SITE_RADIUS,
    GRIP_SITE_GATE,
    GRIP_NOTE_TIP,
    GRIP_NOTE_WIDTH,
    GRIP_CORNER,
    GRIP_EDGE = GRIP_CORNER + 4,
    GRIP_END = GRIP_EDGE + 4
};
enum { SNAP_END, SNAP_MID, SNAP_CENTER, SNAP_QUAD, SNAP_CROSS, SNAP_PERP, SNAP_NEAR };
typedef struct {
    V center, at[12];
    int code[12], n;
    Bounds box;
    Json *fence, *leaders;
} PlanGrips;
PlanGrips plan_grips(void);
int grip_hit(const PlanGrips *g, V q);
LPCWSTR grip_cursor(const PlanGrips *g, int code);
double grip_angle(V center, V start, V dest, bool ctrl, bool shift);
double snap_rotation(double angle, bool ctrl, bool shift);
bool drag_shape(Json *o, int grip, V dest, bool ctrl, bool shift);
int ring_grip(Json *pts, V q);
bool edit_ring_vertex(Json *o, int handle, V dest);
bool translate(Json *o, V delta, int handle, V dest);
void erase_selection(void);
Json *selection_clip(bool cutting);
bool can_copy_items(int command);
bool can_rotate_items(void);
bool copy_selection(bool cutting);
void clear_clipboard(void);
void trace_clipboard(PasteOutline *outline);
void hover_paste(V point0, bool ctrl, bool suspend);
void clip_appearance(Json *clip, const char *group, Json *source, Json *target);
void copy_room_walls(Json *clip);
bool paste_selection(V delta);
bool paste_copy(V delta);
Bounds selection_bounds(void);
void translate_body(Json *o, V delta);
bool apply_transform(V delta, double angle, int copies);
bool transform_selection(V delta, double angle, V center, bool reflect);
typedef struct {
    V delta, center;
    double angle;
    bool reflect;
} Transform;
void follow_room_walls(Transform t);
V mapped(V p, Transform t);
void transform_item(Json *o, Transform t);
void transform_roof_children(Json *o, Transform t);
bool roof_edge(Json *wall, double offset, V *outside);
bool gable_openings(bool remove);
Json *editable_roof(bool deleting);
V gable_target(V a, V b, bool freehand);
bool plane_snap(V q, bool ceiling, V *out);
typedef void (*WallPreview)(void *ctx, Json *wall, V a, V b, bool moving);
bool transform_walls(Json *p, Json **items, int count0, Transform t, WallPreview preview, void *ctx);
bool stretch_wall(Json *p, Json *w, V a, V b, bool merge, WallPreview preview, void *ctx);
bool shift_walls(Transform t, WallPreview preview, void *ctx);
void merge_pasted_walls(void);
V wall_joint_target(Json *w, int end, V target, bool ctrl);
V wall_move_delta(Json *w, V raw, bool ctrl, bool alt, bool shift);
double wall_grip_angle(Json *w, V start, V end, bool ctrl, bool shift);
int near_corner(Json **hit, V pos);
bool align_items(int how);
bool selection_command(int cmd);
typedef struct {
    Json *definition;
    int cmd, band;
    bool enabled, checked;
} EditAction;
enum { EDIT_CAP = 128, EDIT_BASE = 10000, EDIT_ALIGN = 10200 };
int edit_actions(EditAction *out, int capacity);
int edit_arrange(int width, int bottom);
void edit_context(HMENU m);
HWND edit_toolbar(void);
bool edit_click(V p);
void edit_mode(int mode);
const wchar_t *edit_hint(void);
const char *default_layer(Json *o);
const char *group_layer(const char *group, Json *o);
const char *layer_display_name(const char *key);
void layer_choices(Json *items, bool grouped);
const char *opening_label_layer(Json *o);
Json *protected_hosts(void);
bool living_area(V *pos, double *area);
void assign_layer(Json *o, const char *layer);
bool remove_layer(const char *key);
Json *pick_next(V pos, Json *previous);
void marquee_select(V a, V b, int mode);
void select_region(V a, V b);
enum FieldKind {
    DISTANCE,
    REAL_VALUE,
    LABEL,
    POSITIVE,
    CHECK_BOX,
    CHOICE,
    INTEGER,
    DEGREES,
    ANGLE_VALUE,
    ROOF_PITCH,
    PITCH_ANGLE,
    HEX_COLOR,
    READ_FIELD,
    ACTION_FIELD,
    PAPER_LENGTH,
    PAPER_HEIGHT
};
typedef struct {
    Json *o;
    const char *key;
    const wchar_t *label;
    int type;
    double value;
    bool edited;
} Field;
typedef struct {
    Field fields[8];
    int n;
    const wchar_t *title;
    HWND owner;
} Form;

void field(Form *f, Json *o, const char *key, const wchar_t *label, int type);
bool ask(Form *f);
typedef struct {
    const wchar_t *page;
    const char *path;
    const wchar_t *label;
    int type;
    double initial, min, max;
    const char *options;
    Json *items;
} Setting;
typedef struct {
    const wchar_t *title;
    Json *target;
    const Setting *fields;
    int count;
    HWND owner;
    const wchar_t *initial_page;
    Json *defaults;
    Json *mixed;
    bool material;
    Json *image;
    void (*diagram)(HDC dc, RECT rect, Json *draft, void *context);
    void *context;
    void (*on_edit)(HWND dialog, Json *changes, void *context);
    const wchar_t *validation_error;
    Json *preview_fields;
    const wchar_t *help;
} Inspector;
void refresh_inspector_field(HWND h, const char *path);
Json *inspector_draft(Json *initial, Json *changes);
void sync_inspector_field(HWND h, Json *initial, Json *changes, Json *next, const char *key);
void enable_inspector_field(HWND h, const char *path, bool enabled);
bool inspect_settings(Inspector *inspector);
typedef struct {
    COLORREF background, line, fill, handle, secondary, selected_edge, grid, grid_major, snap, extension,
        crosshair, reference;
    bool dark;
    int handle_size;
    double fill_alpha;
} PlanPalette;
typedef struct {
    COLORREF chrome, raised, border, text, muted, hover, pressed, accent, active, inactive, field, menu;
    bool dark;
} InterfacePalette;
extern InterfacePalette ui_palette;
bool dark_theme(const char *mode, bool system_dark);
void theme_update(void);
void theme_apply(HWND h);
LRESULT sash_default(HWND h, UINT msg, WPARAM wp, LPARAM lp, bool width);
void theme_control(HWND h);
void theme_fill(HDC dc, const RECT *r, COLORREF color0);
void draw_action_icon(HDC dc, int x, int y, const char *key);
void control_tip(HWND tips, HWND parent, HWND h, const wchar_t *label);
void theme_dispose(void);
INT_PTR native_dialog(HINSTANCE instance, LPCWSTR resource, HWND owner, DLGPROC proc, LPARAM arg);
int native_prompt(HWND owner, const wchar_t *message, const wchar_t *title, UINT flags);
typedef struct {
    int width, height, dpi_x, dpi_y, paper_width, paper_height, offset_x, offset_y;
} PrintArea;
// Prepare all pages before submitting a job. Zero cancels, a negative count signals an error.
typedef int (*PreparePrint)(const PrintArea *area, void *state);
typedef bool (*PrintPage)(HDC dc, int index, void *state);
bool native_print(HWND owner, const wchar_t *name, PreparePrint prepare, PrintPage draw, void *state);
int native_popup(HMENU menu, UINT flags, int x, int y, HWND owner);
INT_PTR native_modal(HINSTANCE instance, LPCWSTR resource, HWND owner, DLGPROC proc, LPARAM arg);
HWND native_modeless(HINSTANCE instance, LPCWSTR resource, HWND owner, DLGPROC proc, LPARAM arg);
HWND native_drop_target(POINT point);
void reset_dialog_memory(void);
enum { GROW_X = 1, GROW_Y = 2, MOVE_X = 4, MOVE_Y = 8 };
typedef struct {
    int id, flags;
} DialogAnchor;
typedef struct {
    SIZE size;
    const DialogAnchor *anchors;
    int count, dpi;
    RECT base[32];
} DialogLayout;
void init_dialog_layout(HWND h, DialogLayout *layout, const DialogAnchor *anchors, int count0);
bool size_dialog(HWND h, DialogLayout *layout, UINT msg, WPARAM wp, LPARAM lp);
void fit_report_columns(HWND grid, const wchar_t *const *titles, const int *weights, int n);
int report_row(HWND grid, const wchar_t *const *cells, int n);
HWND report_editor(HWND list, int row, int col, bool combo);
Json *dialog_entry(const wchar_t *title, bool create);
Json *dialog_details(const wchar_t *title, bool create);
PlanPalette drawing_colors(Json *prefs);
void drawing_preset(Json *prefs, bool dark);
COLORREF blend_color(COLORREF a, COLORREF b, double opacity);
COLORREF plan_ink(COLORREF base, const PlanPalette *palette);
COLORREF grayscale(COLORREF c);
bool marquee_match(Bounds region, Bounds item, const char *mode);
int handle_radius(void);
bool field_choice(const Setting *f, int index, char *value, size_t capacity, wchar_t title[256]);
void single_properties(int command);
Json *selection_fields(void);
bool apply_selection_fields(Json *changes);
void inspect_selection(void);
bool visiting_specs(void);
bool visit_fields(Inspector *options);
bool spec_result(bool ok);
Json *spec_model(Json *fields, Json *changes);
typedef struct {
    bool valid, below, above;
    char type[24];
    double base, floor, floor_finish, slab, ceiling, finish, depth, peak, upper, platform, drop;
} RoomSection;
typedef struct {
    Json *plan, *hosts;
    Bounds flat, ground;
    double low, high, yaw, pitch, scale;
    V pan;
    int technique;
    bool monochrome, weights, frame;
    RoomSection room;
} SpecPreview;
void preview_reset(SpecPreview *p);
bool preview_model(SpecPreview *p, Json *model);
bool preview_scene(SpecPreview *p, Json *model, Json *hosts);
bool preview_paint(SpecPreview *p, HDC dc, RECT r);
void preview_dispose(SpecPreview *p);
bool sample_preview(SpecPreview *p, HDC dc, RECT r, MaterialMap *map, Json *image);
typedef struct MaterialPane MaterialPane;
MaterialPane *attach_sample(HWND h, int x, int y, int width, int height);
bool sample_command(HWND h, MaterialPane *pane, WPARAM wp);
void show_sample(MaterialPane *pane, Json *material, Json *image);
void dispose_sample(MaterialPane *pane);
int merge_finishes(Json *p, Json *sources, Json *keep);
Json *used_materials(Json *p);
void show_materials(bool user);
void catalog_item_action(const char *id0, bool remove);
void change_finish(Json *work, const char *key, Json *value);
enum { MAX_TEXTURE_FIELDS = 24 };
int texture_fields(Json *work, Setting *fields);
int generator_seed(const char *key);
bool read_field_number(const char *s, int type, Units u, double *out);
bool read_angle_degrees(const char *s, double *angle);
void format_dms(char out[64], double angle);
bool parse_setting(const Setting *field0, const char *input, Units units0, Json **result);
bool no_change_text(const wchar_t *value);
Json *list_row(Json *rows, const char *label, const char *hint);
typedef void (*FilterRows)(Json *rows, const wchar_t *query);
int choose_filtered(HWND owner, const wchar_t *title, Json *rows, int initial, const wchar_t *button,
                    FilterRows filter);
int choose_item(HWND owner, const wchar_t *title, Json *rows, int initial, const wchar_t *button);
void preferences_init(const wchar_t *dir);
Json *read_earlier_profile(const wchar_t *source, bool *partial);
void import_profile(void);
bool save_bounded_json(const wchar_t *path, Json *data, size_t limit);
void migrate_templates(void);
void sync_plan_display(void);
bool metric_plan(Json *p);
void template_preferences_begin(void);
bool template_preferences_end(bool accept);
void template_preferences_edit(HWND h, Json *changes, Json *lists[2]);
Json *toolbar_sizes(void);
bool save_defaults(Json *p);
bool reset_plan_settings(Json *p, bool mine);
bool import_settings(Json *p, Json *src, bool config, bool walls, bool layers);
void template_command(int cmd);
bool preferences_save(void);
void preferences_apply(void);
void preferences_recent(const wchar_t *path);
Json *sample_plan(void);
Json *default_plan(void);
Json *plan_from_template(Json *t, bool use_mine);
void plan_defaults(const wchar_t *page);
void default_settings(const char *first);
void category_defaults(const char *first);
void default_editor(const char *key);
bool visit_defaults(const char *key, Json *fields, Json *changes);
Json *default_fields_for(const char *key);
bool visit_placement(int cmd, Json *fields, Json *changes);
const char *mep_tool_kind(int cmd);
void opening_defaults_named(const char *type);
void cabinet_defaults_for(int family);
void mep_defaults_for(const char *kind);
void camera_default_page(const wchar_t *page);
void annotation_default_page(const wchar_t *page);
void molding_default_page(const wchar_t *page);
void estimate_defaults(void);
void apply_defaults(Json *p, Json *defaults);
int reset_defaults(Json *p, const char *level, bool heights, bool directives, bool walls, bool dimensions);
Json *template_copy(Json *source, bool defaults_only);
Json *template_file(Json *t, bool defaults);
bool template_insert(Json *p, const char *name, const char *description, bool defaults_only);
bool settings_action(int cmd);
int command_id(const char *name);
Json *action_keys(Json *action);
enum { TOOL_MATCH_LIMIT = 14 };
int tool_matches(const wchar_t *query, Json **out, int limit);
Json *toolbar_order(const char *config, const char *view, Json *prefs);
bool paint_icon_sheet(int count0, int px, bool dark, BYTE *icons);
HBITMAP action_bitmap(const char *key, int pixels, bool dark);
void escape_menu(wchar_t *out, int size, const wchar_t *name);
HMENU main_menu(void);
bool main_menu_popup(HMENU menu, int view);
bool menu_help(HMENU menu, int cmd, int view);
void dispose_menu_icons(void);
void tools_init(void);
void tools_dispose(void);
int tools_arrange(int width);
void tools_refresh(void);
void tools_menu(HMENU menu);
bool tools_command(int cmd);
bool tools_notify(NMHDR *info);
bool tools_input(MSG *msg);
bool tools_focus_search(void);
HWND toolbar_control(const char *name);
int toolbar_child_info(const char *key, wchar_t label[512], bool hotkey, bool *active);
void toolbar_defaults(Json *family, const char *child);
#define BAR_REARRANGE (WM_APP + 80)
const char *action_name(int cmd);
int search_action(bool edit);
int shortcut_command(int key, bool ctrl, bool shift, bool alt);
int shortcut_context(void);
int shortcut_token(int view, const char *token);
int shortcut_for_view(int view, int key, bool ctrl, bool shift, bool alt);
bool gesture_key(int key, bool ctrl, bool alt);
bool hotkey_repeat(int cmd);
bool alt_graph(void);
const char *hotkey_text(Json *a);
bool normalize_key(const char *input, char out[64]);
void shortcut_editor(void);
void start_sketch(int base, int cmd, bool closed, void (*done)(Json *points), Json *options);
bool sketch_key(int key);
void sketch_point(V p);
void reset_variant(void);
void start_variant(int base, int cmd, Json *options);
bool opening_command(int cmd);
typedef struct {
    Json *wall, *existing, *draft;
    bool fit;
} OpeningPlacement;
bool opening_tool(void);
Json *opening_preset(void);
OpeningPlacement opening_candidate(Json *host0, V pos, const V *toward);
bool move_opening(Json *o, V target, bool paste);
bool place_candidate(OpeningPlacement c);
bool swing_grip(Json *o, Json *w, V *pos);
bool swing_drag(Json *o, Json *w, V pos);
Json *add_opening(Json *w, double offset, int tool, int variant, Json *style);
bool opening_specification(Json *o);
void opening_defaults_for(int cmd);
Json *mull_selected(void);
void flip_opening(Json *o, const char *key, bool doors_only);
bool operable(Json *o, bool three);
bool can_mull(void);
bool explode_selected(void);
bool room_command(int cmd);
bool plane_pending(void);
bool place_ceiling_plane(V at0);
bool room_specification(Json *tag, int index);
Json *room_at_point(V pos);
Json *room_reference(int index);
Json *stored_room(int index);
int room_index(Json *tag);
void clear_room_references(void);
bool room_label_hit(Json *tag, V pos);
void move_room_label(Json *tag, Json *target, V delta);
bool room_selected(int index);
typedef struct {
    char name[1024], measure[160], area[64];
    const char *lines[12];
    int n, names;
    V anchor;
    double height;
} RoomCaption;
void room_caption_lines(const Room *r, bool three, RoomCaption *out);
void format_room_size(char out[160], V size, Units u);
Json *material_list(void);
Json *finish_choices(const char *label, const char *value);
void release_finish_choices(Json *list);
bool inspect_finishes(Inspector *ui, Json *owner);
double wall_layer_hatch(const char *material0);
Json *room_types(void);
bool change_room_types(Json *types, Json *changes, bool duplicate);
void assign_room_type(Json *tag, const char *key);
const char *infer_room(Faces *faces, int index, const char *level);
int selected_ceiling(void);
bool can_delete_ceilings(void);
bool set_room_ceiling(Faces *faces, int index, const char *type, double height);
Json *room_summary(void);
void show_area_summary(void);
bool level_command(int cmd);
Json *reference_floor(void);
bool foundation_switch_allowed(Json *p, Json *next);
void delete_foundation(bool erase_selected);
bool foundation_command(int cmd);
bool foundation_specification(Json *o);
bool foundation_click(V pos);

bool roof_command(int cmd);
bool roof_draw(V a, V b);
#define DORMER_CHOICES "gable=Gable|hip=Hip|shed=Shed|gambrel=Gambrel|mansard=Mansard|barrel=Barrel"
#define SKY_CHOICES "rect=Rectangular|circle=Circular|oval=Oval"
bool roof_placement(void);
typedef struct {
    V center, axis;
    double half_width, half_height;
    bool wall;
} FrameLabelBox;
bool note_overlap(FrameLabelBox a, FrameLabelBox b);
V frame_note_position(const FrameNote *note, const FrameLabelBox *obstacles, int count0, double zoom,
                      int *budget, FrameLabelBox boxes[2]);
Json *roof_draft(V a, V b, Json **plane);
double dormer_pitch(Json *o);
void update_dormer_pitch(Json *o, double old_default, double old_pitch);
double plane_pitch(void);
double plane_overhang(void);
bool roof_click(V p);
bool roof_specification(Json *o);
bool structure_command(int cmd);
bool structure_spec(Json *o);
void beam_settings(Json *o, V a, V b);
void beam_stock(Json *draft, const char *stock);

Json *new_item(Json *p, Json *level, Json *item, V pos, double angle);
Json *preview_item(Json *p, Json *level, Json *item, V pos, double angle);
V item_placement(Json *it, V pos, Json *w, double *angle);
bool rotate_placement(bool backwards);
void choose_placement_item(Json *item);
bool stair_command(int cmd);
bool rotate_stair_tool(bool back);
Json *stair_draft(V a, V b, bool freehand, bool down);
void stair_summary(Json *o, char summary[256]);
void draw_stair_example(HDC dc, RECT r, Json *p, Json *o, StairLayout layout);
void draw_roof_example(HDC dc, RECT r, Json *p, const char *level);
bool stair_draw(V a, V b);
Json *railing_options(void);
void edit_railing_preset(bool reset);
bool stair_specification(Json *o);
bool create_stairwell(Json *p, Json *o);
bool needs_stairwell(Json *p, Json *o, StairLayout l);
Json *draw_railing(Json *p, Json *level, V a, V b, bool deck);
bool deck_command(int cmd);
bool deck_draw(V a, V b);
bool deck_specification(Json *o);
Json *deck_preset(int command);
Json *convert_deck_room(Json *p, Json *deck);
typedef struct {
    Json *defaults;
    double height, angle, base, grade, auto_height, auto_angle;
    bool follow, align, porch, slab;
    const char *kind;
} PlatformEdit;
void finish_platform_settings(PlatformEdit *state, Json *original, Json *draft);
void platform_changed(HWND h, Json *edits, void *context);
int platform_settings(Setting *fields, int cap, PlatformEdit *state, Json *defaults, const Deck *deck);
Json *draw_member(Json *p, Json *l, int kind, V a, V b);
bool frame_command(int cmd);
bool configure_framing(Json *p, Json *changes, Json *once);
bool frame_draw(V a, V b);
bool frame_click(V p);
const char *framing_line_layer(Json *line);
void joist_line_label(Json *line, char label[88]);
const char *frame_line_kind(int cmd);
static inline bool frame_tool(void) {
    return app.variant >= FRAME_JOIST && app.variant <= FRAME_REF;
}
bool frame_specification(Json *o);
bool timber_matches(const Timber *a, const Timber *b);
Json *pick_frame_member(V pos, Json *fallback);
Json *timber_pick(const Timber *member);
void change_member_axis(Timber *m);
bool resolve_frame_edit(void);
void frame_overlay(bool enable);
bool frame_plan_member(const Timber *m);
bool frame_visible(Json *p, const Timber *m, bool plan_view);
void frame_set_ends(Json *o, V a, V b);
Json *retain_timber(Json *p, const Timber *m);
void auto_frame(HouseFrame *f, Json *p, Json *level, const Faces *faces, int index, unsigned mask);
void manual_frame(HouseFrame *f, Json *p, Json *level);
void drawn_timber(Json *p, Timber *m, Json *o);
Json *paint_current(void);
void paint_activate(Json *mat);
bool material_command(int cmd);
void edit_paint_material(void);
Json *catalog_material(Json *p, const char *name);
Json *save_material(Json *p, Json *draft);
Json *material_draft(Json *source, bool keep_id);
bool catalog_save(void);
bool catalog_take(Json *p, Json *material, const char *folder);
bool catalog_install(Json *p, Json *material);
int discard_textures(Json *p, bool erase0);
Json *transfer_texture(Json *dest, Json *source, bool external);
Json *transfer_finish(Json *dest, Json *draft, bool external);
Json *blend_material(Json *p, Json *base, Json *paint);
bool define_material(Json *draft);
bool import_picture(const wchar_t *path, Json *picture, int limit, uint32_t *average);
bool decode_picture(Json *picture, int limit, uint32_t **pixels, int *width, int *height);
bool set_picture_bytes(Json *picture, const BYTE *data, DWORD bytes, bool jpeg);
bool draw_plan_picture(HDC dc, Json *picture, V a, V b, V d, bool mono);
void clear_plan_pictures(void);
const wchar_t *picture_filter(void);
uint32_t rgb_times(uint32_t rgb, uint32_t tint);
void material_properties(MaterialMap *map, Json *p, Json *def);
void free_material_book(MaterialBook *book);
Json *material_pattern(Json *m);
double pattern_distance(Json *pat, V pos);
V texture_uv(const MaterialMap *map, V3 p, V3 normal);
V card_uv(V3 p, V3 normal, V3 a, V3 b, V3 c);
bool material_pixels(MaterialMap *map, Json *p, int pixels, bool linework);
typedef struct {
    double along, across, edge;
    int board;
} Plank;
Plank herringbone(double x, double y, int rows, int ratio);
double hash3(int x, int y, unsigned seed);
bool generate_texture(MaterialMap *map, int pixels);
double texture_height(const MaterialMap *map, V uv);
uint32_t texture_color(const MaterialMap *map, V uv);
void free_material_map(MaterialMap *map);
void release_texture_names(void);
bool prepare_map(MaterialBook *book, int index, Json *p, int pixels, bool linework);
typedef struct {
    Json *owner, *level;
    V at;
    int room;
    char slot[128];
    V3 normal;
    double elevation, distance;
    int molding;
    Json *source;
} PaintHit;
typedef struct {
    PaintHit *items;
    int n, capacity;
    bool limited;
} PaintSet;
void clear_paint_hover(void);
void paint_motion(V pos, V pixel);
const PaintSet *paint_preview(void);
bool paint_contains(const PaintSet *set, const PaintHit *hit);
const char *paint_readout_text(void);
bool paint_at(V pos, PaintHit *hit);
int paint_outside(Json *p, PaintHit hit, const char *scope);
bool view_surface(int x, int y, PaintHit *picked);
bool model_selection(int x, int y, bool extend);
bool camera_placement(int tool);
bool model_place(V pixel, bool preview);
V model_nudge(int key, bool further);
bool view_ray(V pixel, V3 *position, V3 *direction);
bool molding_hit(PaintHit hit);
Json *room_card_hit(int x, int y);
bool paint_click(V pos);
bool paint_hit(PaintHit hit);
MaterialBook surface_index(Json *p, Json *only_level);
bool paint_model_hit(int x, int y);
bool painter_command(int cmd);
bool paint_target(Json *p, Json *level, const Faces *faces, V pos, Json *picked, PaintHit *hit);
int paint_apply(Json *p, PaintHit hit, const char *scope, bool match, Json *material, bool blend);
Json *shown_material(Json *p, PaintHit hit);
int replace_material(Json *p, const char *from, Json *to);
void material_set_scope(const char *scope);
enum { CAB_BACK, CAB_SIDE, CAB_FRONT, CAB_CUT };
typedef struct {
    V pt[16];
    int edge[16], n;
} Footprint;
typedef struct {
    Json *owner, *kind, *props;
    const char *family, *type, *defaults;
    V center, u, d;
    double width, depth, height, z, toe, recess, seat, thick, overhang;
    bool top, wall, island, vanity, filler;
} Cabinet;
typedef struct {
    const char *kind, *style;
    V a, b;
    double bottom, top;
    int row;
    bool left, low_pull, outside;
} CabinetFace;
typedef struct {
    V center, faucet;
    double w, d, r, depth;
    bool oval, show_faucet, vessel, apron, cooktop;
} Basin;
typedef struct {
    Json *owner, *other;
    V pts[4];
    double width, depth;
} Filler;
typedef struct {
    V a, b, n;
    double bottom, top, thickness;
    Json *owner;
    const char *material;
} Splash;
typedef struct {
    Json *owner;
    V normal[16];
    double plane[16];
    int n;
} CounterCell;
typedef struct {
    Json *owner, *outline, *holes, *members;
    double bottom, thickness, area;
    const char *material, *edge;
    bool *waterfall;
    CounterCell *cells;
    int ncells;
} Counter;
typedef struct {
    Counter *tops;
    Splash *splash;
    Filler *fill;
    int n, ns, nf;
    bool limited;
    CounterCell *cells;
    int ncells;
} Kitchen;
bool cabinet_has_fronts(Json *o);
Json *cabinet_setting(Json *p, Json *o, const char *key);
Cabinet cabinet(Json *p, Json *o);
V cabinet_xy(Cabinet c, double x, double y);
typedef struct {
    bool left, right;
} CabinetEnds;
CabinetEnds exposed_ends(Json *p, Cabinet c);
bool filler_box(Cabinet c);
Footprint cabinet_outline(Cabinet c, bool counter);
int cabinet_basins(Cabinet c, Basin out[2]);
Json *basin_outline(Cabinet c, Basin b, double grow);
void cabinet_size(Json *p, Json *o);
void cabinet_label(Json *p, Json *o, char label[128]);
const char *cabinet_material(Json *p, Json *o, const char *key);
Json *cabinet_rows(Json *p, Json *o);
int cabinet_faces(Json *p, Cabinet c, CabinetFace *out, int cap);
CabinetFace *all_cabinet_faces(Json *p, Cabinet c, int *n);
V blind_widths(Json *p, Cabinet c);
bool cabinet_fit(Json *p, Json *o, V cursor, double tolerance, bool adjust_width);
Json *cabinet_preview(Json *item, V cursor, bool *ok);
bool is_appliance(Json *item);
bool kitchen_item(Json *o);
bool drag_kitchen_item(Json *draft, V delta, bool ctrl, bool shift);
bool cabinet_command(int cmd);
bool cabinet_draw(V a, V b);
bool cabinet_specification(Json *o);
bool set_cabinet_defaults(Json *p, Json *o);
Json *cabinet_schedule(Json *p, const char *level);
Kitchen counter_runs(Json *p, Json *level);
void free_kitchen(Kitchen *kit);
Json *add_counter(Json *p, Json *level, Json *ring, bool hole);
Json *add_splash(Json *p, Json *level, V a, V b);
bool custom_counter_spec(Json *o);
int counter_from_selection(void);
bool custom_counter_draw(V a, V b);
bool change_counter_finish(Json *p, Json *o, const char *slot, const char *name);
void cabinet_takeoff(Json *p, Json *rows, const char *level);
void solid_loop(Scene *s, Json *pts, double lo, double hi, uint32_t rgb, Json *holes);
void bar_model(Scene *s, V a, V b, double width, double lo, double hi, uint32_t rgb);
void cylinder_model(Scene *s, V3 a, V3 b, double ra, double rb, int sides, uint32_t rgb);
void model_quad(Scene *s, V3 a, V3 b, V3 c, V3 d, uint32_t rgb);
void model_block(Scene *s, V corners[4], double bottom, double top, uint32_t rgb);
bool masonry_in_wall(Json *p, Json *o);
bool hearth_mesh(Scene *s, Json *o, double base);
void change_table_seating(Json *o, bool on);
bool fixture_command(int cmd);
bool fixture_specification(Json *o);
Json *support_at(Json *p, Json *o, V pos, double *height);
void attach_object(Json *p, Json *o, Json *parent, double delta);
bool follow_support(Json *p, Json *o, Json *parent);
void land_object(Json *p, Json *o, V pos);
bool fixture_replacement(Json *p, Json *o, Json *item);
bool inserted_item(Json *o);
Json *counter_cutout(Json *o);
Json *fixture_schedule(Json *p, const char *level);
bool masonry_wall(Json *p, Json *o, bool inset);
Json *placement_preview(V pos, bool *fits);
Json *place_item(V pos);
bool molding_command(int cmd);
bool can_trim_rooms(void);
bool apply_room_moldings(Json *choices);
bool edit_molding_list(Json *list, bool covering);
double molding_depth(Json *path);
void migrate_molding_lists(Json *p);
bool molding_click(V pos);
Json *pick_molding(V pos);
bool molding_draw(V a, V b);
bool trim_specification(Json *o);
Json *molding_report(Json *p);
Json *molding_table(Json *p);
Json *molding_room_path(Json *p, Json *l, const Faces *faces, int index, double height, int item);
int replace_moldings(Json *p, Json *o, int index, Json *profile, bool all);
bool corner_specification(Json *o);
int place_corner_trims(Json *p, Json *level, const Faces *faces, bool quoin, V *pos, Json **last);
bool corner_outline(Json *p, Json *o, const Faces *f, V q[6]);
static inline bool corner_tool(void) {
    return (app.variant == TRIM_BOARD || app.variant == TRIM_QUOIN) && app.view == PLAN_VIEW && !app.edit_mode;
}
bool corner_preview(V pos, V q[6]);
bool electrical_command(int cmd);
bool electrical_click(V q);
bool electrical_specification(Json *o);
bool electrical_place(V pos);
void sync_device_placement(void);
Json *electrical_surface(Json *p, const PaintHit *hit, int cmd);
bool device_3d(int x, int y, bool walk_switch);
Json *device_meta(Json *o);
bool device_connectable(Json *o);
Json *connect_wire(Json *p, Json *a, Json *b);
int wire_curve(Json *p, Json *o, V q[25], bool trim);
double wire_length(Json *p, Json *o);
bool wire_bend(Json *p, Json *o, V q);
V device_anchor(Json *o);
Json *switch_labels(Json *p, const char *level);
bool flip_switch(Json *p, Json *o);
int circuit_targets(Json *p, Json *o, Json ***targets);
void wire_click(V q, bool star);
enum { DRAG_CONNECTION = 6, DRAG_RUN, DRAG_SITE, DRAG_CAD, DRAG_NOTE };
void reset_wiring(void);
bool wiring_available(void);
Json *wire_target(V q);
void wire_release(V q, bool star, bool grip);
void wire_points(V a, V b, double bow, V q[25]);
bool drag_device(Json *o, V pos);
double wire_radius(Json *o);
Json *electrical_schedule(Json *p, const char *level);
void attach_device(Json *o, Json *w, double side, double x);
Json *electrical_slot(Json *p, const char *key);
bool device_fits_slot(Json *item, const char *slot);
bool select_device_default(Json *cfg, const char *key, Json *item, Json *props);
const char *device_slot(Json *o, bool exterior);
bool convertible_outlet(Json *o, bool to_gfci);
void device_defaults(Json *p, Json *o, const char *key);
bool electrical_set_default(Json *p, Json *o, bool exterior);
int auto_devices(Json *p, Json *level, const Faces *faces, int room, bool lights, bool exterior);
Json *device_at(Json *p, Json *level, const Faces *faces, V q, int cmd, Json *item, bool preview);
bool lighting_command(int cmd);
typedef struct {
    Json *item;
    Setting *fields;
    char output[128];
} LightPanel;
void append_light_fields(Inspector *ui, Setting *fields, LightPanel *panel, Json *o);
void apply_source_data(Json *o, Json *values);
void apply_light_fields(Json *o, Json *values);
bool light_device_defaults(HWND owner, Json *device);
bool interior_lights(Json *p, int view);
void light_gl(V3 eye);
int light_limit(Json *p);
int light_positions(Json *p, V3 *out, int size);
void draw_light_positions(void);
Json *light_sources(Json *o);
double fixture_lumens(Json *o);
bool has_lights(Json *o);
void clip_devices(Json *clip, Json *p, bool cutting);
void paste_light_states(Json *p, Json *clip, Json *ids);
void set_light_state(Json *p, Json *o, int on, double percent);
void set_light_power(Json *o, double lumens, double kelvin);
Json *create_light_set(Json *p, const char *name, Json *from, bool selection);
typedef struct {
    V3 point, dir, rgb;
    double gain, range, cosine, dropoff;
    bool spot, shadows;
} Lamp;
#define MAX_SCENE_LIGHTS 64
typedef struct {
    int count;
    Lamp lamps[MAX_SCENE_LIGHTS];
} Lamps;
void collect_lamps(Json *p, V3 eye, Lamps *lamps, int cap);
uint32_t kelvin_rgb(double kelvin);
double light_gain(double lumens, bool spot, double half_angle);
bool can_remove_runs(void);
bool mep_command(int cmd);
bool mep_specification(Json *o);
Json *new_run(Json *p, const char *level, const char *kind, Json *pts, bool automatic);
Json *run_info(Json *o);
Json *run_material(Json *o);
void run_label(Json *o, char out[160]);
void run_size(Json *o, bool metric, char out[80]);
void mep_capacity(Json *row, Json *object, Json *item);
int run_elbows(Json *o);
int run_tees(Json *p, Json *o);
unsigned char *run_junctions(Json *p, const char *level);
static inline int tee_count(unsigned char mask) {
    return (mask & 1) + ((mask >> 1) & 1);
}
double run_height(Json *p, Json *o);
void run_offsets(const V *q, int n, double half, V *left, V *right);
double run_length(Json *p, Json *o);
double run_width(Json *o);
void run_move_end(Json *o, bool start, V q);
bool edit_run_handle(Json *o, int handle, V from, V to, bool free_move);
bool run_snap(Json *p, const char *level, const char *kind, V *q, double tol, char key[256], Json *except);
bool run_drawing(void);
void run_motion(V raw, WPARAM keys);
void run_click(V raw, WPARAM keys);
bool run_key(int key);
Json *run_preview(void);
void run_point(V p, bool shift, bool ctrl);
Json *mep_schedule(Json *p, const char *level, bool hvac);
bool connect_system(Json *p, const char *level, bool hvac, Json *opts);
void follow_systems(Json *p, bool migration);
Json *mep_ports(Json *p, Json *o);
void connect_dialog(bool hvac);
void draw_run_example(HDC dc, RECT r, Json *runs);
bool read_bearing(const char *s, double *angle);
bool survey_distance(const char *s, bool metric, double *length0);
V survey_leg(double bearing, double distance, double north);
void format_bearing(V d, double north, char out[64]);
Json *survey_points(FILE *file, Json *options, Json *summary);
void show_site(void);
bool survey_command(int cmd);
bool survey_click(V p);
void parcel_area(char out[64], double area, Units u);
void survey_parcel(Json *o);
Json *terrain_edit(void);
Json *site_perimeter(Json *t);
double site_default_elevation(V q);
void site_last_elevation(double z);
bool site_command(int cmd);
bool site_placement(int cmd);
bool site_click(V p);
bool site_draw(V a, V b);
bool site_shape_tool(int cmd);
bool site_spline(int cmd);
bool site_sketch(void);
bool site_closes(void);
void site_motion(V raw, WPARAM keys);
void site_vertex(V raw, WPARAM keys);
bool site_key(int key);
Json *site_preview(Json *pts);
V gate_position(Json *fence, int i);
bool drag_gate(Json *fence, V start, V end);
int gate_hit(Json *fence, V q);
bool site_specification(Json *o);
bool terrain_settings(void);

Json *site_create(Json *p, int cmd, Json *pts);
Json *site_shape(int cmd, V a, V b);
Json *site_polygon(Json *o);
Json *site_offset(Json *path, double width, bool closed);
bool site_is_open(Json *o);
bool site_is_path(Json *o);
Json *site_prefs(Json *p);
extern const char fence_styles[];

typedef struct {
    V p, dir;
    double s;
    bool end, gate;
} FencePost;
typedef struct {
    FencePost *post;
    double length;
    int n;
    bool closed, limited;
} FenceLayout;
FenceLayout fence_layout(Json *o);
void free_fence(FenceLayout *f);
double terrain_wall(Scene *scene, TerrainField *field, Json *o, double grade);
bool plant_command(int cmd);
void plant_icon(HDC dc, RECT r, Json *o, Json *sp);
void reset_plant_search(void);
bool plant_specification(Json *o);
bool plant_matches(Json *species, Json *filter);
Json *plant_schedule(Json *p, const char *level, bool estimate);
void format_plant_size(char out[64], double inches, Units u);
const char *stock_label(const Lumber *stock);
double plant_price(Json *sp);
void plant_grow(Json *o, Json *sp, double years);
void plant_initial(Json *p, Json *o, Json *sp);
bool cad_command(int cmd);
bool cad_draw(V a, V b);
bool cad_click(V point0);
bool cad_specification(Json *o);
bool cad_edit_command(int cmd);
bool cad_edit_click(V p);
bool cad_picking(void);
Json *cad_target(V p);
void cad_edit_motion(V p, WPARAM keys);
bool cad_block_command(int cmd);
bool cad_block_click(V p);
bool cad_block_spec(Json *o);
bool cad_block_outline(Json *b, V q[4]);
void cad_motion(V p);
bool cad_key(int key);
bool cad_drawing(void);
bool cad_drag_shape(Json *o, int handle, V start, V end);
enum { CAD_DEFAULT_FIELDS = 12 };
Json *cad_layer_choices(const char *current);
int cad_default_fields(Setting *out, Json *layers);
bool cad_length_entry(void);
void cad_hover(V q, WPARAM keys);
void cad_press(V q, WPARAM keys);
void cad_release(V q, WPARAM keys, bool moved);
bool cad_finish(void);
Json *cad_draft(void);
const wchar_t *cad_hint(void);
int cad_arc_mode(void);
Json *cad_create(Json *p, const char *level, const char *kind, Json *points, bool closed);
Json *cad_box(int cmd, V a, V b);
Json *cad_arc_points(int mode, V a, V b, V c, double sweep);
Json *cad_preview(V q);
void cad_add_point(V q);
bool cad_edit(Json *left, V pick1, Json *right, V pick2, int op, double amount);
bool cad_split(Json *src, V pick0);
bool cad_trim(Json *o, V pick0, Json *boundaries, bool extend);
Json *cad_offset(Json *src, double amount);
Json *cad_join_selection(void);
bool cad_convert(Json *src, const char *target, int detail);
bool cad_stretch(V lo, V hi, V delta);
Json *cad_stretch_preview(Json *o);
void cad_stretch_start(V q);
void cad_stretch_release(V start, V end);
Json *cad_make_block(void);
bool cad_explode(Json *b);
Json *cad_place_shape(Json *b, Json *s);
V block_point(Json *b, V p);
bool stretched_curve(Json *b, Json *s);
Json *cad_place_text(Json *b, Json *s);
Json *cad_block_members(Json *plan0, Json *b);
Json *placed_member(Json *def, Json *b, int index);
Json *cad_insert(Json *p, Json *def, const char *level, V q);
bool cad_selected(Json *o);
int cad_line_hits(Json *boundary, V a, V b, bool ray, V *hits, int cap);
enum { NOTE_MAX_TEXT = 32767, NOTE_MAX_LINES = 4096 };
typedef struct {
    wchar_t *content, **lines;
    int n;
    double size, width, height, left, angle;
    V at;
    bool bold, italic, underline;
    const char *ink, *fill;
} NoteBox;
Json *note_styles(Json *p);
Json *note_types(Json *p);
Json *note_style(Json *p, Json *o);
const char *note_layer(Json *o);
Json *note_numbers(Json *p);
Json *note_rows(Json *p, Json *schedule, Json *numbers);
bool valid_macro(const char *name);
char *expand_with_macros(Json *p, const char *level, const char *s, Json *macros);
bool rename_macro(Json *annotations, Json *macros, const char *old_name, const char *new_name);
char *expand_text(Json *p, const char *level, const char *text0);
typedef struct {
    Json *item;
    const char *group, *field, *value;
    int occurrences;
} PlanTextMatch;
typedef struct {
    PlanTextMatch entries[200];
    int fields;
} PlanTextResults;
int find_plan_text(Json *p, Json *params, const char *level, PlanTextResults *results);
int replace_text(Json *p, Json *params, const char *level, bool replace, bool select_hits);
NoteBox note_box(Json *p, Json *o);
void free_note_box(NoteBox *box);
V note_location(NoteBox *box, double x, double y);
V note_leader(NoteBox *box, V q);
Json *label_target(Json *p, Json *o);
V label_tip(Json *p, Json *o);
char *note_text(Json *p, Json *o);
Json *new_annotation(int cmd, V a, V b, Json *pts, Json *target);
bool note_command(int cmd);
bool note_click(V q);
bool note_draw(V a, V b);
bool note_spec(Json *o);
bool note_inline(Json *o);
bool note_body(int cmd);
Json *note_example(int cmd, V a, V b, Json *pts, Json *target);
bool note_sketch(void);
void note_motion(V raw, WPARAM keys);
void note_press(V raw, WPARAM keys);
void note_release(V raw, WPARAM keys, bool moved);
Json *note_preview(void);
enum { LEADER_GRIP = 1000000 };
bool movable_note(Json *o);
bool move_note(Json *o, int grip, V start, V end, bool shift, bool preview);
bool edit_note_text(HWND owner, Json *o, bool in_place);
enum { DIM_MAX_POINTS = 2048 };
typedef struct {
    V p, foot, start, end, dir;
    double s;
    int index;
    bool extension, center;
} DimFoot;
typedef struct {
    V center, home, a, b, line_start, line_end;
    double angle, value, raw;
    int from, to, seg;
    bool secondary, leader;
    char value_text[512];
} DimText;
typedef struct {
    DimFoot *feet;
    DimText *texts;
    int n, labels;
    V u, normal, center;
    double total, angle, radius, start, sweep, size, mark;
    Json *style;
    bool angular, running;
} DimLayout;
int dim_count(Json *d);
void dim_set_point(Json *d, int i, V p);
void dim_set_option(Json *d, const char *key, int i, Json *owned);
Json *dim_extension(Json *d, int i);
V dim_axis(Json *d);
void dim_fix_axis(Json *d);
int dim_insert(Json *d, V q, Json *anchor);
bool dim_remove(Json *d, int index);
const char *dim_layer(Json *p, Json *d);
void dim_number(Json *p, Json *fmt, double value, char out[64]);
double dim_step(Json *p, Json *fmt);
Json *dim_defaults(Json *p);
DimLayout dim_layout(Json *p, Json *d);
void free_dim_layout(DimLayout *layout);
typedef struct {
    V p;
    Json *anchor;
    bool center;
    double along, away;
    int order;
} DimHit;
typedef struct {
    DimHit *hits;
    int n, cap;
    bool limited;
} DimHits;
Json *dim_wall_end(Json *wall, int end, int side);
Json *dim_wall_face(Json *wall, V q, int side);
Json *dim_open(Json *o, int side, int mark, double allowance);
Json *dim_object(Json *o, double lx, double ly);
Json *dim_cad(Json *o, int index);
bool dim_resolve(Json *p, const char *level, Json *anchor, const V *previous, V *result);
Json *dim_snap(Json *p, const char *level, V at0, double radius, V *q);
int dim_exterior(Stretch edge);
int dim_outside(Faces *f, Json *wall, V q);
void dim_hit(DimHits *list, V q, Json *owned, bool center);
void free_dim_hits(DimHits *list);
void dim_sort(DimHits *list, V start, V axis);
void dim_sort_auto(DimHits *list, V start, V axis);
Json *dim_from_hits(const char *level, DimHit *hits, int n, V axis, V line, const char *tool, bool centers,
                    bool widths);
DimHits locate_dims(Json *p, const char *level, Faces *faces, V a, V b, Json *options, double reach);
Json *dim_end_to_end(Json *p, Faces *faces, Json *w, V q);
Json *level_footprints(Json *p, Faces *faces);
Json *room_span_dim(const char *level, Faces *faces, int room, V q, V u);
int auto_dimensions(Json *p, const char *level, bool rooms, Json *where);
void refresh_dimensions(Json *p);
enum { MAX_CLEARANCES = 8 };
typedef struct {
    V a, b, shift;
    double value;
    char label[64];
} Clearance;
int clearances(Json *p, Json *o, double zoom, Clearance out[MAX_CLEARANCES]);
bool move_clearance(Json *o, V u, double current, double target);
bool resize_dimension(Json *p, Json *d, double target, bool apply);
bool measure_click(V q);
void position_measure(void);
bool finish_measure(bool apply, bool retry);
bool measure_input(MSG *m);
bool dim_tool(int cmd);
bool dim_command(int cmd);
bool dim_draw(V a, V b);
bool dim_click(V q);
V dim_motion(V raw, WPARAM keys);
bool dim_key(int key);
const wchar_t *dim_hint(void);
Json *dim_preview(V p);
Json *drawn_dimensions(int cmd, V a, V b);
bool can_remove_dimensions(bool automatic);
int remove_dimensions(Json *p, const char *level, bool automatic);
enum {
    DIM_GRIP = 16384,
    DIM_LABEL_GRIP = DIM_GRIP + DIM_MAX_POINTS,
    DIM_ROTATE_GRIP = DIM_LABEL_GRIP + DIM_MAX_POINTS,
    DIM_GAP_GRIP = DIM_ROTATE_GRIP + DIM_MAX_POINTS,
    DIM_OVER_GRIP = DIM_GAP_GRIP + DIM_MAX_POINTS,
    DIM_EXTEND_LOW = DIM_OVER_GRIP + DIM_MAX_POINTS,
    DIM_EXTEND_HIGH,
    DIM_ADD_GRIP
};
void dim_handles(Json *d, void (*visit)(void *, int, V), void *data);
int dim_grip(Json *d, V q);
bool dim_drag(Json *d, int handle, V delta, V dest, bool preview);
bool dim_specification(Json *d);
bool dim_edit_command(int cmd);
void dim_detach_auto(Json *d);
Json *camera_defaults(Json *p);
V camera_xz(Json *o, const char *key);
void camera_point(Json *o, const char *key, V q, double height);
Bounds model_box(Json *p, double *lo, double *hi);
void fit_section(Json *p, Json *cam, double aspect);
void reshape_section(Json *cam, V mid, V axis, double width, double aspect, bool preview);
int isometric_corner(Json *cam);
const char *camera_type_name(Json *cam);
bool camera_all_floors(Json *cam);
void camera_look(Json *p, Json *cam);
Json *new_camera(Json *p, Json *level, int cmd, V a, V b, const Faces *faces, double aspect);
Json *auto_elevation(Json *p, int side, double aspect);
void camera_paste(Json *p, Json *o, Json *src);
void name_camera_copy(Json *p, Json *camera);
bool camera_on_floor(Json *cam);
double camera_scale(void);
Json *camera_preview(int cmd, V a, V b, V edge[2]);
bool camera_drag(Json *o, int handle, V start, V dest, bool shift, bool preview);
bool camera_command(int cmd);
void camera_checks(HMENU menu);
bool open_overview(int kind, bool ortho);
bool camera_draw(V a, V b);
bool camera_specification(Json *o);
bool open_camera(Json *cam);
bool orthographic_view(void);
int camera_view_kind(Json *camera);
void clear_camera(void);
Json *current_camera(void);
void slice_model(Scene *s, Json *camera, void (*draw)(Scene *));
void build_view(Scene *s, Json *camera);
bool draw_ground(Scene *s, Json *camera, int level, bool walk);
double near_plane(bool walk, double distance, Json *camera);
typedef struct {
    V3 n;
    double k;
} CutPlane;
int section_planes(Json *p, Json *camera, CutPlane planes[6]);
int camera_cuts(Json *p, Json *camera, CutPlane planes[9]);
int cut_triangle(const CutPlane *planes, int n, V3 a, V3 b, V3 c, V3 out[10]);
Json *orbital_path(Json *p, Json *cam);
bool camera_edit_fields(Json *cam, Json *edits);
void fit_active(void);
void nav_drag(int drag, V diff);
void nav_press(UINT msg);
void nav_release(void);
void nav_reset(void);
void nav_tick(ULONGLONG now);
bool walker_key(int key, bool pressed, ULONGLONG now);
bool walker_lock(void);
bool walker_locked(void);
void walker_stop(void);
void clear_walk_world(void);
void walker_mouse(const RAWINPUT *data, UINT size);
void walker_tick(ULONGLONG now);
void invalidate_walk_map(void);
bool nav_click(int x, int y);
bool nav_command(int cmd);
bool nav_escape(void);
void nav_orbit(double yaw, double pitch, bool tilt);
void nav_to(V q, double y);
bool nav_focus(void);
HGLOBAL capture_dib(int w, int h);
enum { EYE, PITCH, HEADING };
typedef struct {
    double distance, arrival, departure, value[3], speed;
    Json *point;
} Key;
typedef struct {
    V *pts;
    double *cum, *feet;
    Key *keys;
    int n, controls;
    double length, yaw, duration;
    bool closed, started;
} Route;
void release_route(Route *r);
bool path_curve(Json *walk, Route *r);
V route_position(Route *r, double distance0, V *tangent);
void route_heights(Json *p, Json *walk, Route *r);
void route_pose(Json *p, Json *walk, Route *r, double time, double dt, V3 *position, V3 *target);
void route_seek(Json *p, Json *walk, Route *r, double time, int fps, V3 *position, V3 *target);
Json *walk_camera(Json *walk, Route *r, double time);
bool save_walk_camera(Json *frame);
Json *walk_panel_path(void);
Json *walk_panel_camera(void);
bool walk_frame_editor(HWND owner, Json *walk, Route *route, int index);
int nearest_walk_key(const Route *route, double time);
double adjacent_walk_key(const Route *route, double time, bool previous);
bool walk_command(int cmd);
bool walk_key_click(V q);
bool walk_key_preview(const Route *r, V *hit);
bool path_spec(HWND owner, Json *walk);
bool walk_specification(Json *o);
bool walk_play(Json *walk, bool loop, double speed);
void walk_tick(ULONGLONG now);
void walk_stop(void);
bool walk_playing(void);
int walk_key_at(Json *walk, V pos, bool erase0, Json *values, double tolerance);
bool recording_start(const wchar_t *path, int width, int height, int fps, ULONGLONG now);
bool recording_frame(const uint32_t *data, int width, int height, bool gl_order, ULONGLONG now);
bool recording_end(bool save);
void recording_pause(ULONGLONG now);
void recording_draw(void);
void recording_clock(ULONGLONG now);
int recording_count(void);
bool recording_paused(void);
bool recording_active(void);
void recording_finish(void);
bool record_command(int cmd);
void section_mark_reset(void);
void section_vertex(V3 p);
void section_overlay(void);
void overlay_pixels(uint32_t *pixels, int w, int h, int left, int bottom);
bool section_pointer(UINT msg, WPARAM keys, V pixel);
bool section_command(int cmd);
bool section_selected(void);
bool section_escape(void);
int section_tool(void);
void section_reset(void);
V section_local(V pixel);
V section_pixel(V q);
Json *section_hit(Json *cam, V q, double tolerance);
Json *section_note(Json *cam, int tool, V a, V b, const char *label);
typedef struct {
    V3 eye, forward, up;
    double left, right, down, top;
    int width, height;
} HeadView;
typedef struct {
    V3 base;
    double yaw;
} HeadOrigin;
void render_head(const HeadView *head);
HeadView head_pose(HeadOrigin origin, V3 metres, const float rotation[4]);
void head_turn(HeadOrigin *origin, V3 headMetres, double angle);
void head_teleport(HeadOrigin *origin, V3 headMetres, V3 floor);
bool walk_surface(V3 start, V3 direction, V3 *hit);
bool vr_command(int cmd);
bool vr_stop(void);
void vr_tick(void);
bool vr_active(void);
typedef struct {
    double rise, set, noon;
    int polar;
} SolarDay;
SolarDay solar_day(Json *s, Json *sun);
V solar_at(Json *s, Json *sun);
V3 sun_vector(V angles, double north);
Json *new_sun_angle(Json *p, Json *l, V pos);
bool solar_command(int cmd);
bool solar_specification(Json *o);
Json *solar_source(Json *o);
bool solar_selection(bool shadows);
const char *solar_level(Json *p, Json *l);
V solar_head(Json *o);
void solar_move(Json *o, V a, V b, int handle);
bool solar_click(V pos);
bool solar_stop(void);
void solar_tick(ULONGLONG now);
bool solar_begin(Json *sun, bool year, double speed, bool loop, ULONGLONG now);
bool study_images(const wchar_t *base, Json *sun, int w, int h);
bool study_sheet(const wchar_t *path, Json *sun, int w, int h, bool labels);
Json *study_time(void);
int solar_hours(Json *s, Json *sun, int times[24]);
void solar_date(Json *s, Json *sun, FILETIME utc);
bool solar_date_valid(const char *date);
bool solar_year_day(Json *sun, int index);
bool sun_interact(int cmd, V move, bool commit0);
bool solar_drag(int cmd);
double degrees360(double value);
V sky_angles(Json *options, int cmd);
void place_sky_body(V pixel);
bool study_running(void);
int solar_arrange(RECT view);
Json *shadow_loops(Json *p, Json *angle);
int shadow_set(Json *p, Json *angle, bool enabled);
typedef struct {
    V origin, offset;
    double grade, cell;
    int width, height;
    float *height_map;
} SunMap;
bool sun_map(Json *p, Json *camera, V3 direction, bool plan_only, SunMap *out);
void sun_map_drop(SunMap *map);
double sun_visibility(const SunMap *map, V3 point);
Json *render_options(Json *p, Json *camera);
void render_change(Json *patch);
void render_specification(Json *camera, Json *draft, Json *changes);
bool inspect_render(Inspector *ui);
void render_copy_camera(Json *p, Json *dest, Json *source);
void render_reset(void);
int render_mode(Json *settings0);
bool render_command(int cmd);
void render_checks(HMENU menu);
bool render_image(const wchar_t *path, int width, int height);
int render_sun(Json *options, Json *p, V3 forward, V3 *dir, V3 *tint);
bool render_import(Json *p, const wchar_t *path, Json *o);
void render_slices(Json *options, Json *camera);
void display_slices(Json *options, Json *camera);
void render_sanitize(Json *o);
typedef struct {
    int w, h;
    uint32_t *pixels;
    void *image;
    V3 sun, moon, key, tint;
    V3 zenith, horizon;
    double intensity;
    double rotation, clouds, day;
    uint32_t background;
    bool sphere, sky, night, casts, hdr;
} Sky;
void clear_backdrop(void);
void backdrop_image(Sky *s, Json *asset);
bool read_hdr(const BYTE *data, size_t length0, uint32_t **pixels, int *width, int *height);
bool import_hdr(const wchar_t *path, Json *img);
bool remove_backdrop(Json *p, const char *key);
void sky_build(Sky *sky, Json *p, Json *o, Json *cam, V3 forward, bool picture);
void sky_free(Sky *sky);
V3 sky_color(const Sky *sky, V3 ray, double u, double v);
void effects_reset(void);
void show_pixels(const uint32_t *pixels, int width, int height, double sx, double sy);
typedef struct {
    bool hand;
    uint32_t ink;
    double alpha, width;
} DrawingEdges;
DrawingEdges drawing_edges(int mode, Json *options);
void render_effects(Json *options, Json *camera, Sky *sky, bool rebuilt);
double film_curve(double x, int tone);
int film_type(Json *o);
bool mirror_surface(MaterialMap *map);
void mirrors_reset(void);
void mirror_face(V3 a, V3 b, V3 c);
void draw_reflections(V3 eye);
void preview_stop(void);
void preview_timer(void);
bool preview_trace(Json *o, Json *camera, ULONGLONG now);
bool tracing_view(void);
double trace_exposure(double *values, int count0, double *limit);
bool save_live_preview(const wchar_t *path, Json *options);
int trace_samples(void);
int trace_progress(void);
void cost_checks(HMENU m);
bool costs_command(int cmd);
Json *list_source(int cmd);
Json *materials_list(Json *p, Json *source, bool sum);
bool selected_room_walls(Json *scope, const Faces *faces, int room);
Json *materials_view(Json *raw, Json *spec, const char *query, const char *sort, bool reverse);
void list_summary(Json *report, double tax);
void cost_ref(Json *line, Json *o);
void line_amounts(Json *r);
Json *store_list(Json *p, Json *src, Json *report, const char *name);
int transfer_costs(Json *p, Json *master, Json *rows, bool to_master);
bool write_price_list(FILE *f, Json *prices);
Json *read_price_list(FILE *f, int *skipped);
bool write_materials(FILE *f, Json *report, Json *spec, const char *title, const char *format);
Json *quantity(Json *rows, const char *category, const char *code, const char *name, const char *unit,
               double q);
Json *opening_details(Json *o);
bool opening_rooms(const Faces *f, Json *w, Json *o, int sides[2]);
void opening_costs(Json *rows, Json *w, Json *o, const Faces *f);
void electrical_costs(Json *p, const char *level, Json *report);
void corner_costs(Json *p, Json *level, const Faces *f, Json *rows, Json *scope);
Json *molding_totals(Json *p, const char *level, Json *scope);
typedef struct {
    FILE *file;
    int count, column, row;
    bool excel, html, tab, failed;
} TableWriter;
void start_table(TableWriter *t, FILE *f, const char *format, const char *title, int n, const char **labels,
                 int *widths);
void table_text(TableWriter *t, const char *value);
void table_number(TableWriter *t, double value, bool money, const char *formula);
void table_end_row(TableWriter *t);
void table_heading(TableWriter *t, const char *title);
bool end_table(TableWriter *t, const char *note);
bool print_table(HWND owner, const wchar_t *name, Json *headers, Json *lines);
Json *schedule_data(Json *p, const char *key, bool *limited);
Json *bay_components(Json *o);
Json *opening_marks(Json *p);
void opening_size(Json *p, Json *o, char size[80]);
Json *schedule_definition(const char *key);
bool schedule_command(int cmd);
bool schedule_specification(Json *o);
Json *schedule_table(Json *p, const char *key, Json *spec, bool sum);
Json *schedule_build(Json *p, Json *def, Json *rows, Json *spec, bool sum);
bool schedule_csv(FILE *f, Json *table);
bool copy_text(HWND owner, const char *s);
bool native_clipboard(HWND owner, UINT format, HGLOBAL mem);
bool native_folder(HWND owner, const wchar_t *path);
Json *report_table(const char *title, const char *const *headers, int n, int numeric);
typedef struct {
    char *data;
    size_t size, capacity;
    bool failed;
} ReportText;
void append_report_row(ReportText *out, const char *const *cells, int n);
char *report_tsv(Json *t);
void show_report(Json *t);
void object_report(const char *key);
Json *plan_schedule(Json *p, const char *level, const char *key, bool sum);
Bounds schedule_bounds(Json *p, Json *o);
Bounds drawing_bounds(Json *p, const char *level);
Json *schedule_content(Json *p, Json *o);
V schedule_dimensions(Json *table, Json *o, bool paper);
void schedule_draw(HDC dc, RECT r, Json *table, Json *o, COLORREF ink, bool paper);
bool schedule_options(HWND h, Json *item, const char *key, bool *sum);
bool schedule_on_sheets(Json *layout, int index, const char *key, bool sum);
const char *choose_schedule(HWND h, bool *sum);
bool layout_command(int cmd);
void layout_checks(HMENU menu);
int layout_shortcut(int key, bool ctrl, bool shift, bool alt);
void sheet_outline(HDC dc);
bool drawing_outline(Json *p, const char *level, Bounds *paper, Bounds *printable, char label[128]);
void open_sheets(int cmd);
bool title_block_dialog(HWND owner, Json *block);
void dispose_plots(void);
Bounds item_bounds(Json *o);
const char *object_group_name(int index);
void erase_group_item(const char *group, Json *o);
enum DeleteScope { SCOPE_ROOMS, SCOPE_FLOOR, SCOPE_PLAN };
Json *layer_inventory(void);
Json *plan_layer_styles(Json *room_uses);
Json *floor_room_layers(void);
HWND create_layer_panel(HWND host);
void refresh_layer_panel(HWND h);
bool layer_panel_key(HWND h, MSG *m);
Json *sheet_layer_items(int *selected0);
bool choose_sheet_layer(int index, const char *set_id);
#define LAYER_MODE (WM_APP + 55)
Json *delete_categories(int scope);
int delete_categories_apply(int scope, Json *keys);
int find_layer_objects(const char *key);
void layer_properties(const char *key);
void edit_saved_plan_view(const char *key, bool remove);
bool layer_command(int cmd);
void set_layer_locked(const char *key, bool on);
bool layer_locked(const char *key);
bool item_locked(Json *o);
void clear_locked_selection(void);
typedef struct {
    struct FeatureFace *faces;
    int n, cap;
    uint32_t hash;
    bool limited;
} FeatureMesh;
typedef void (*EdgeFn)(void *context, V3 a, V3 b);
typedef struct {
    double extend, amplitude, frequency;
    uint32_t seed;
    EdgeFn draw;
    void *context;
} EdgeSketch;
void edge_triangle(FeatureMesh *mesh, V3 a, V3 b, V3 c, uint32_t group);
int feature_edges(FeatureMesh *mesh, EdgeFn draw, void *context);
void sketch_edge(void *context, V3 a, V3 b);
bool extra_command(int cmd);
bool extra_draw(V a, V b);
bool extra_click(V p);
bool wall_command(int cmd);
bool wall_draw(V a, V b);
bool wall_click(V p);
bool wall_specification(Json *w);
void select_curve(Json *w);
int arc_points(V a, V b, V through, double facet, V points[361], V *center);
bool build_curve(V a, V b, V through, double facet, int variant);
bool build_polygon(V center, int sides, const char *by, double size);
int repair_connections(Json *p, const char *level, double tolerance);
Json *draw_wall(V a, V b, int tool, int variant);
typedef struct {
    Json *parts[360];
    V points[361], center;
    bool reverse[360];
    int count;
    double radius, sweep;
} CurveChain;
bool curve_chain(Json *p, Json *w, CurveChain *chain);
bool revise_curve(Json *w, double radius, double facet);
double drawing_width(int tool, int variant);
double drawing_height(int tool, int variant);
WallPreset *wall_preset(int tool, int variant);
int drawing_kind(int tool, int variant);
bool wall_covered(V a, V b, bool divider);
V trim_wall_end(V a, V b, double width);
bool wall_coordinates(void);
bool enter_location(int cmd, V *start, V *end);
double screen_angle(V a, V b);
Json *region_wall_at(V p);
Json *region_draft(Json *w, V a, V b, bool full);
Json *wall_region(Json *w, V a, V b, bool full, const char *material_id);
int region_rectangle(Json *w, V normal, V start, V end, const char *material_id);
bool region_pointer(UINT msg, V pixel);
void region_preview(void);
bool install_plan(Json *p, const wchar_t *path, bool recovered);
void arrange_windows(void);
void change_floor(int index);
enum PanelKind {
    P_BROWSER,
    P_MATERIALS,
    P_LAYERS,
    P_PROJECT,
    P_PALETTE,
    P_PROPERTIES,
    P_HISTORY,
    P_WALK,
    P_CAMERAS,
    P_ESTIMATE,
    P_LIBRARY,
    P_OPENINGS,
    PANEL_COUNT
};
enum DockTarget { DOCK_TAB, DOCK_ABOVE, DOCK_BELOW, DOCK_END };
typedef struct {
    int side, group, index;
} DockPos;
const char *panel_id(int index);
const wchar_t *panel_title(int index);
Json *dock_layout(Json *raw);
DockPos dock_find(Json *layout, const char *key);
bool dock_visible(Json *layout, int index);
bool dock_show(Json *layout, int index, bool show);
bool dock_move(Json *layout, int index, int side, int group, int target);
void dock_width(Json *layout, int side, int width);
bool dock_command(int cmd);
void dock_check(HMENU menu);
void dock_init(void);
void dock_dispose(void);
RECT dock_arrange(RECT area);
void dock_refresh(bool model);
bool dock_input(MSG *m);
void panel(int index);
void panel_close(int index);
void panel_width(int index, int width);
void palette_family(Json *family);
void panel_reveal(int index, const char *folder);
bool panel_visible(int index);
void panel_toolbar(int command);
enum AssetSource { LIB_OBJECT, LIB_STYLE, LIB_MATERIAL, LIB_CUSTOM, LIB_USER };
bool library_path(Json *item, int source, char path[1024]);
bool library_match(Json *item, int source, const char *path, const wchar_t *query);
int replace_from_library(Json *item, int source);
bool preview_asset(SpecPreview *preview, Json *item, int source);
bool open_schedule_key(const char *key);
bool show_layout_page(const char *page_id);
bool show_materials_list(const char *list_id);
void browser_init(int index, HWND parent);
void browser_position(int index, RECT r, bool show);
void browser_dispose(void);
void browser_refresh(int index, bool model);
bool browser_input(MSG *m);
void browser_reveal(int index, const char *key);
HWND browser_control(int index, int id);
static inline Json *plan(void) {
    return app.doc.plan;
}
static inline Json *floor_data(void) {
    return at(get(plan(), "levels"), app.level);
}
static inline const char *level_id(void) {
    return id(floor_data());
}
static inline Json *living_label(void) {
    return get(get(plan(), "livingAreaLabels"), level_id());
}
static inline bool here(Json *o) {
    return is(o, "levelId", level_id());
}
static inline V screen(V q) {
    return add(mul(sub(q, app.center), app.zoom), v(app.width * .5, app.height * .5));
}
static inline V world(V q) {
    return add(mul(sub(q, v(app.width * .5, app.height * .5)), 1 / app.zoom), app.center);
}
static inline bool keydown(int key) {
    return (GetKeyState(key) & 0x8000) != 0;
}
static inline void redraw(void) {
    if (visiting_specs())
        return;
    if (app.tiled && app.canvas && app.gl) {
        InvalidateRect(app.canvas, NULL, FALSE);
        InvalidateRect(app.gl, NULL, FALSE);
        return;
    }
    HWND window = app.view == PLAN_VIEW ? app.canvas : app.gl;
    if (window)
        InvalidateRect(window, NULL, FALSE);
}
static inline void wide(wchar_t *out, int size, const char *s) {
    if (size > 0 && !MultiByteToWideChar(CP_UTF8, 0, s, -1, out, size))
        out[0] = 0;
}
void wide_label(wchar_t *out, int size, const char *s);
void render_plan(HDC dc);
Bounds measure_plan(void);
Json *pick(V pos);
Json *nearest_wall(V pos, double tolerance, Json *skip);
void frame_view(void);
void fit_overview(void);
void resize_overview(void);
bool init_gl(HDC dc, bool bitmap);
void render_gl(void);
void paint_gl(void);
void release_gl(void);
void move_camera(int key);
void capture_camera(Json *camera);
bool apply_camera(Json *camera);
bool draw_camera(HDC dest, RECT r, Json *camera);
HBITMAP camera_bitmap(int w, int h, Json *camera, BYTE **pixels, bool output);
Json *recent_camera_pose(void);
void fit_plan(void);
void fit_building(void);
bool previous_zoom(void);
void zoom_to_selection(void);
void remember_zoom(void);
void show_view(int view);
#define MAX_OPEN_VIEWS (VIEW_LIMIT - VIEW_FIRST)
typedef struct {
    int n, order[MAX_OPEN_VIEWS], recent[MAX_OPEN_VIEWS];
} TabOrder;
bool tab_touch(TabOrder *tabs, int slot);
bool tab_forget(TabOrder *tabs, int slot);
int tab_cycle(const TabOrder *tabs, int step);
bool tab_reorder(TabOrder *tabs, int slot, int before);
RECT tile_cell(RECT area, int n, int index, bool horizontal);
void views_init(void);
void views_finish(void);
void views_dispose(void);
bool view_open(int kind, Json *cam, bool separate);
void view_isometric(int step);
bool view_command(int cmd);
bool camera_usable(Json *cam);
bool view_has_3d(void);
int view_live(void);
bool walker_view(void);
int view_slot(Json *camera);
int saved_camera_slot(const char *key);
void close_saved_camera(const char *key);
#define WORKSPACE_REFRESH (WM_APP + 50)
#define WORKSPACE_ACTION (WM_APP + 51)
#define WORKSPACE_CLOSE (WM_APP + 52)
#define WORKSPACE_KEY (WM_APP + 53)
HWND workspace_find(int kind);
HWND workspace_active(void);
bool workspace_input(MSG *msg);
void workspace_focus(HWND field);
bool workspace_show(int kind);
bool workspace_open(int kind, int resource, DLGPROC dlg, void *data, void (*dispose)(void *));
void workspace_close(HWND editor);
bool workspace_command(int cmd);
void workspace_label(HWND editor, const char *name);
int view_count(void);
int view_active(void);
void view_select(int index);
void view_sync(void);
bool view_tip(NMHDR *n);
void draw_view_tab(DRAWITEMSTRUCT *d);
void view_tabs_arrange(int x, int y, int width);
void view_arrange(RECT r);
void view_menu(HMENU menu, int first);
void view_canvas(HWND h);
void view_refresh(void);
void view_title(wchar_t title[1024]);
bool view_shortcut(int key, bool ctrl, bool shift, bool alt);
enum { PATH_CHARS = 32768 };
Library embedded_library(void);
wchar_t *file_buffer(void);
wchar_t *select_path(bool save, const wchar_t *extension, const wchar_t *filter);
bool native_file(wchar_t *path, bool save, const wchar_t *ext, const wchar_t *filter);
bool select_file(wchar_t *path, bool save, const wchar_t *extension, const wchar_t *filter);
bool export_file(int command);
bool write_export(const wchar_t *path, int command);
bool import_dxf(const wchar_t *path);
bool find_converter(wchar_t exe[MAX_PATH]);

Json *read_ifc(const wchar_t *path, int *skipped);
Json *read_ifc_details(const wchar_t *path, int *skipped, wchar_t summary[2048]);
void prepare_ifc_copies(Json *copies, Json *move_into);
bool write_ifc(FILE *f);
bool save_ifc(const wchar_t *path, Json *options, wchar_t summary[512]);
bool export_ifc(void);
typedef struct {
    unsigned version;
    int skipped, fitted, rebuilt_roofs, rebuilt_stairs, passages;
    int walls, custom_types, unknown_types, cabinets, fixtures, electrical, unresolved, rooms, flights,
        landings;
    int omitted[24], blocked;
    bool shifted, molding_varies;
    wchar_t product[128], build[64];
    const wchar_t *error;
} PlanImportReport;
void binary_plan_summary(const PlanImportReport *report, Json *p, wchar_t summary[2048]);
Json *parse_binary_plan(const unsigned char *bytes, size_t size, PlanImportReport *report);
Json *read_binary_plan(const wchar_t *path, PlanImportReport *report);
bool write_pixels(FILE *f, BYTE *pixels, int width, int height);
bool encode_pixels(FILE *f, BYTE *pixels, int width, int height, Json *options);
bool write_webp(FILE *f, const BYTE *pixels, int width, int height, int quality);
/* Image rows are top-down, packed BGRX. A provider owns its buffer and
   returns at most one strip at a time. WebP reads each strip twice. */
typedef const BYTE *(*PixelRows)(void *source, int row, int count0);
static inline int image_strip(int w, int h) {
    int lines = 2097152 / w;
    return lines < h ? lines : h;
}
bool webp_rows(FILE *f, int w, int h, int quality, PixelRows read_rows, void *source);
bool save_image_rows(const wchar_t *path, int w, int h, Json *options, PixelRows read_rows, void *source,
                     const volatile LONG *cancel);
bool choose_picture_path(wchar_t path[32768], Json *o, const char *title, const char *suffix);
bool save_picture(const wchar_t *path, BYTE *pixels, int width, int height, Json *options);
FILE *saving(const wchar_t *path, wchar_t temp[32768]);
bool saving_name(const wchar_t *path, wchar_t temp[32768]);
// Keep target valid until end_output. Only a successful write replaces it.
typedef struct {
    const wchar_t *target;
    wchar_t *temp;
    FILE *stream;
} FileOutput;
FILE *begin_output(FileOutput *out, const wchar_t *target);
bool close_output(FILE *stream, bool written);
bool end_output(FileOutput *out, bool written);
V solar_angles(Json *settings);
void media_command(int command);
Json *selected_path(void);
void walk_click(V q);
bool walk_draft_key(int key);
double walk_curve(Json *walk, V **points, int *n);
bool render_media(const wchar_t *path, int command, Json *options, Json *walk);
typedef struct Movie Movie;
typedef struct WebM WebM;
struct IMFByteStream;
struct IMFMediaType;
struct IMFSample;
#define MAX_VIDEO (512ull * 1024 * 1024)
bool webm_available(void);
WebM *webm_begin(struct IMFByteStream *file, struct IMFMediaType *in, struct IMFMediaType *out, int w, int h,
                 int fps);
bool webm_push(WebM *m, struct IMFSample *sample);
bool webm_end(WebM *m, bool save);
uint32_t video_bitrate(int w, int h, int fps, const char *quality);
bool video_dimensions(Json *opts, int view_width, int view_height);
void video_filename(wchar_t name[32768], const char *title, bool webm);
void media_filename(wchar_t name[32768], const char *title, const wchar_t *extension);
void export_filename(wchar_t name[32768], const char *title, const char *suffix, const wchar_t *extension);
bool picture_size(Json *o, int width, int height);
bool picture_options(Json *o, bool traced);
bool export_picture(const wchar_t *path, Json *o, bool traced);
bool video_options(Json *opt, int cmd);
void video_title(char *title, int capacity, bool orbit);
bool video_path(wchar_t path[32768], Json *opt, const char *title);
Movie *movie_begin(const wchar_t *path, int width, int height, int fps, const char *quality);
bool movie_frame(Movie *m, const uint32_t *pixels);
bool movie_end(Movie *m, bool save);
int walls_from_cad(bool pairs, double thickness, double min_width, double max_width, double join,
                   double min_length, double gap);
bool save_bytes(const wchar_t *path, const char *text);
typedef enum { SAVE_ERROR, SAVE_COMPLETE, SAVE_NO_ARCHIVE, SAVE_ARCHIVE_FULL } PlanSave;
bool plan_target(const wchar_t *path);
bool archive_paths(const wchar_t *path, const SYSTEMTIME *stamp, wchar_t dir[1024], wchar_t file[1024]);
PlanSave save_with_archive(const wchar_t *path, const char *data, const SYSTEMTIME *stamp);
void recovery_init(const wchar_t *local, const wchar_t *roaming);
const wchar_t *archive_root(void);
bool recovery_due(uint64_t now, bool blur);
bool recovery_update(uint64_t now, bool blur);
void recovery_close(bool discard);
Json *recovery_list(void);
bool recovery_dialog(bool startup);
void manage_archives(void);
bool plan_argument(int argc, wchar_t **argv, wchar_t path[32768]);
bool dropped_drawing(HDROP files, wchar_t path[32768]);
bool desktop_init(HINSTANCE instance, const wchar_t *window_class, const wchar_t *local,
                  const wchar_t *roaming);
void desktop_start(const wchar_t *path);
void desktop_requests(void);
bool desktop_input(MSG *m);
void desktop_dispose(void);
HWND running_editor(void);
bool forward_drawing(HWND peer, const wchar_t *path);
bool request_drawing(HWND sender, const COPYDATASTRUCT *request);
wchar_t *next_drawing(void); // Caller frees the returned path.
enum { MIN_DESKTOP_WIDTH = 990, MIN_DESKTOP_HEIGHT = 580 };
bool window_placement(Json *entry, const RECT *monitors, int n, RECT *out);
RECT desktop_bounds(RECT saved, int old_dpi, int dpi, RECT work);
Json *read_plan(const wchar_t *path);
void printing(void);
void sheet_editor(void);
void reset_sheet_selection(void);
Json *new_sheet(Json *layout, bool with_plan);
bool write_drawing(FILE *f, bool pdf);
void csv_cell(FILE *f, const char *s);
Json *estimate(Json *p, const char *level);
Json *catalog_estimate(Json *p);
const char *cost_category(int index);
bool materials_input(MSG *msg);
void finish_cost_edit(void);
bool estimate_csv(FILE *f);

void update_ui(void);
void notice(const wchar_t *message);
void set_tool(int command);
void activate_tool(int base);
void reset_tool_history(void);
bool tool_escape(bool forward);
void changed(bool ok);
void refresh(void);
void edit_command(int command);
void process_pointer(UINT msg, WPARAM keys, LPARAM pos);
void abort_pointer(void);
void pointer_modifiers(void);
Json *pick_plan(V pos, bool walls_only, bool foreground);
V snap_position(V p, bool drawing, bool ctrl, bool suspend, bool shift);
void status(void);
void finish_line(V a, V b);
void pointer_motion(V raw, WPARAM keys);
void place_at(V pos);
void typed_length(void);
void cancel_drag(void);
void dispatch(int cmd);
#endif
