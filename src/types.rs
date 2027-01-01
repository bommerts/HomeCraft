use crate::*;
pub const SELECT_TOOL: i32 = 100;
pub const EXTERIOR: i32 = 101;
pub const INTERIOR: i32 = 102;
pub const DIVIDER: i32 = 103;
pub const HALF_WALL: i32 = 104;
pub const FOUNDATION: i32 = 105;
pub const ROOM: i32 = 106;
pub const DOOR: i32 = 107;
pub const WINDOW_TOOL: i32 = 108;
pub const OPENING: i32 = 109;
pub const STAIR: i32 = 110;
pub const BEAM: i32 = 111;
pub const LINE_TOOL: i32 = 112;
pub const RECT_TOOL: i32 = 113;
pub const CIRCLE_TOOL: i32 = 114;
pub const ARC_TOOL: i32 = 115;
pub const TEXT_TOOL: i32 = 116;
pub const DIMENSION: i32 = 117;
pub const ARROW: i32 = 118;
pub const PLACE: i32 = 119;
pub const PAINT_TOOL: i32 = 120;
pub const PATIO: i32 = 121;
pub const DRIVE: i32 = 122;
pub const SIDEWALK: i32 = 123;
pub const DECK: i32 = 124;
pub const COLD: i32 = 125;
pub const HOT: i32 = 126;
pub const DRAIN: i32 = 127;
pub const DUCT: i32 = 128;
pub const WIRE: i32 = 129;
pub const BREAK_TOOL: i32 = 130;
pub const SITE_BOUNDARY: i32 = 131;
pub const SITE_POINT: i32 = 132;
pub const SITE_LINE: i32 = 133;
pub const SITE_HILL: i32 = 134;
pub const SITE_VALLEY: i32 = 135;
pub const WALK_PATH: i32 = 136;
pub const END_TOOLS: i32 = 137;
pub const NEW_PLAN: i32 = 138;
pub const OPEN_PLAN: i32 = 139;
pub const SAVE_PLAN: i32 = 140;
pub const SAVE_AS: i32 = 141;
pub const PRINT_PLAN: i32 = 142;
pub const EXIT_APP: i32 = 143;
pub const UNDO: i32 = 144;
pub const REDO: i32 = 145;
pub const CUT: i32 = 146;
pub const COPY_ITEM: i32 = 147;
pub const PASTE: i32 = 148;
pub const DELETE_ITEM: i32 = 149;
pub const SPEC: i32 = 150;
pub const DEFAULTS: i32 = 151;
pub const ROTATE_ITEM: i32 = 152;
pub const MIRROR: i32 = 153;
pub const HINGE: i32 = 154;
pub const SWING: i32 = 155;
pub const GRID: i32 = 156;
pub const FIT: i32 = 157;
pub const ZOOM_IN: i32 = 158;
pub const ZOOM_OUT: i32 = 159;
pub const LIBRARY_PANEL: i32 = 160;
pub const LAYERS_PANEL: i32 = 161;
pub const UP_FLOOR: i32 = 162;
pub const DOWN_FLOOR: i32 = 163;
pub const NEW_FLOOR: i32 = 164;
pub const BASEMENT: i32 = 165;
pub const FLOOR_SPEC: i32 = 166;
pub const ROOF: i32 = 167;
pub const DELETE_ROOF: i32 = 168;
pub const AUTO_DIM: i32 = 169;
pub const AREA_LIST: i32 = 170;
pub const CSV_FILE: i32 = 171;
pub const OBJ_FILE: i32 = 172;
pub const STL_FILE: i32 = 173;
pub const DXF_FILE: i32 = 174;
pub const DXF_ALL_FILE: i32 = 175;
pub const DWG_FILE: i32 = 176;
pub const DWG_ALL_FILE: i32 = 177;
pub const DXF_OPEN: i32 = 178;
pub const HELP_KEYS: i32 = 179;
pub const ABOUT: i32 = 180;
pub const RECOVER: i32 = 181;
pub const TOGGLE_SIDE: i32 = 182;
pub const PLAN_VIEW: i32 = 183;
pub const ORBIT_VIEW: i32 = 184;
pub const WALK_VIEW: i32 = 185;
pub const FRAME_VIEW: i32 = 186;
pub const FRONT_VIEW: i32 = 187;
pub const SIDE_VIEW: i32 = 188;
pub const ISO_VIEW: i32 = 189;
pub const FLOOR_VIEW: i32 = 190;
pub const INSERT_LEVEL: i32 = 191;
pub const SWAP_UP: i32 = 192;
pub const SWAP_DOWN: i32 = 193;
pub const REMOVE_LEVEL: i32 = 194;
pub const REVERSE_WALL: i32 = 195;
pub const ROOM_BOUNDARY: i32 = 196;
pub const SAVE_CAMERA: i32 = 197;
pub const LOAD_CAMERA: i32 = 198;
pub const CLAY: i32 = 199;
pub const LINE_MODE: i32 = 200;
pub const SHADED: i32 = 201;
pub const SHOW_GHOST: i32 = 202;
pub const SHEETS: i32 = 203;
pub const PDF_FILE: i32 = 204;
pub const PNG_FILE: i32 = 205;
pub const GLB_FILE: i32 = 206;
pub const GLTF_FILE: i32 = 207;
pub const USDZ_FILE: i32 = 208;
pub const DAE_FILE: i32 = 209;
pub const STUDIO_FILE: i32 = 210;
pub const DXF3D_FILE: i32 = 211;
pub const ESTIMATE: i32 = 212;
pub const ESTIMATE_FILE: i32 = 213;
pub const SELECT_ALL: i32 = 214;
pub const SITE_SETUP: i32 = 215;
pub const SITE_CLEAR: i32 = 216;
pub const SITE_BUILD: i32 = 217;
pub const SITE_UNDO_POINT: i32 = 218;
pub const CAD_WALLS: i32 = 219;
pub const CAD_TERRAIN: i32 = 220;
pub const IFC_OPEN: i32 = 221;
pub const IFC_FILE: i32 = 222;
pub const BINARY_PLAN_OPEN: i32 = 223;
pub const TRACE_FILE: i32 = 224;
pub const PANORAMA_FILE: i32 = 225;
pub const WALK_FILE: i32 = 226;
pub const ORBIT_FILE: i32 = 227;
pub const PATH_FROM_CAD: i32 = 228;
pub const SUN_SPEC: i32 = 229;
pub const SUN_ANGLE: i32 = 230;
pub const CHECK_UPDATES: i32 = 231;
pub const STAIR_KIND: i32 = 400;
pub const TREE: i32 = 500;
pub const SEARCH: i32 = 501;
pub const FLOORS: i32 = 502;
pub const TABS: i32 = 503;
pub const PANELS: i32 = 504;
pub const TOOLBAR: i32 = 505;
pub const TOOLS: i32 = 506;
pub const TEMPLATES: i32 = 1000;
pub const STYLES: i32 = 1100;
pub const UNITS_MENU: i32 = 1280;
pub const ROOM_TYPES: i32 = 1300;
pub const WALL_TYPES: i32 = 2000;
pub const LAYER_SETS: i32 = 3000;
pub const RECENT_PLAN: i32 = 4000;
pub const CLEAR_RECENT: i32 = 4010;
pub const AUTO_ARCHIVES: i32 = 4011;
pub const FILE_DETAILS: i32 = 4012;
pub const FRAME_ORTHO: i32 = 4013;
pub const IMPORT_PROFILE: i32 = 4014;
pub const VIEW_SWAP: i32 = 4100;
pub const VIEW_NEXT: i32 = 4101;
pub const VIEW_PREVIOUS: i32 = 4102;
pub const VIEW_TABS: i32 = 4103;
pub const VIEW_HORIZONTAL: i32 = 4104;
pub const VIEW_VERTICAL: i32 = 4105;
pub const VIEW_MORE: i32 = 4106;
pub const VIEW_CLOSE: i32 = 4107;
pub const VIEW_CLOSE_3D: i32 = 4108;
pub const VIEW_CLOSE_ALL: i32 = 4109;
pub const VIEW_CLOSE_OTHERS: i32 = 4110;
pub const VIEW_RENAME: i32 = 4111;
pub const VIEW_PROJECT: i32 = 4112;
pub const VIEW_TAB_PICKER: i32 = 4113;
pub const VIEW_FIRST: i32 = 4200;
pub const VIEW_LIMIT: i32 = 4232;
pub const DOCK_FIRST: i32 = 4300;
pub const DOCK_RESTORE: i32 = 4350;
pub const REPLACE_LIBRARY: i32 = 4351;
pub const BAR_RESET: i32 = 4400;
pub const BAR_PALETTE: i32 = 4401;
pub const BAR_DROPDOWN: i32 = 4402;
pub const BAR_CONFIG: i32 = 4410;
pub const BAR_SIZE: i32 = 4420;
pub const BAR_TOGGLE: i32 = 4500;
pub const PREFERENCES: i32 = 5000;
pub const USER_TEMPLATES: i32 = 5001;
pub const SAVE_TEMPLATE: i32 = 5002;
pub const SAVE_DEFAULTS: i32 = 5003;
pub const IMPORT_DEFAULTS: i32 = 5004;
pub const RESET_DEFAULTS: i32 = 5005;
pub const PLAN_INFO: i32 = 5006;
pub const ACTION_HISTORY: i32 = 5007;
pub const TOOL_SEARCH: i32 = 5008;
pub const TOGGLE_TOOLBARS: i32 = 5009;
pub const TOGGLE_STATUS: i32 = 5010;
pub const OBJECT_SNAPS: i32 = 5011;
pub const ANGLE_SNAPS: i32 = 5012;
pub const GRID_SNAPS: i32 = 5013;
pub const CROSSHAIRS: i32 = 5014;
pub const COLOR_MODE: i32 = 5015;
pub const SHOW_ABOVE: i32 = 5016;
pub const SPLIT_VIEW: i32 = 5017;
pub const ZOOM_BACK: i32 = 5018;
pub const ZOOM_SELECTION: i32 = 5019;
pub const PROJECT_PANEL: i32 = 5020;
pub const TOOLS_PANEL: i32 = 5021;
pub const REBUILD: i32 = 5022;
pub const WALL_DEFAULTS: i32 = 5023;
pub const GO_TO_LEVEL: i32 = 5024;
pub const DIM_DEFAULTS: i32 = 5025;
pub const ELECTRICAL_DEFAULTS: i32 = 5026;
pub const FRAMING_DEFAULTS: i32 = 5027;
pub const MATERIAL_PANEL: i32 = 5028;
pub const STYLE_LIBRARY: i32 = 5029;
pub const EDIT_SEARCH: i32 = 5030;
pub const DELETE_OBJECTS: i32 = 5031;
pub const SHOW_LINE_WEIGHTS: i32 = 5032;
pub const LY_SEND: i32 = 5033;
pub const LY_TEXT: i32 = 5034;
pub const LY_CALLOUT: i32 = 5035;
pub const LY_DIM: i32 = 5036;
pub const LY_LINE: i32 = 5037;
pub const LY_ARROW: i32 = 5038;
pub const LY_RECT: i32 = 5039;
pub const LY_CIRCLE: i32 = 5040;
pub const LY_CLOUD: i32 = 5041;
pub const LY_PAGES: i32 = 5042;
pub const LY_REVISIONS: i32 = 5043;
pub const LY_ZOOM_IN: i32 = 5044;
pub const LY_ZOOM_OUT: i32 = 5045;
pub const LY_FIT: i32 = 5046;
pub const LY_IMAGE: i32 = 5047;
pub const LY_OUTLINE: i32 = 5048;
pub const LY_NEW: i32 = 5049;
pub const LY_PLAN_PDF: i32 = 5050;
pub const LY_SHEET_PDF: i32 = 5051;
pub const LY_PREVIEW: i32 = 5052;
pub const LY_SETUP: i32 = 5053;
pub const LY_AFTER: i32 = 5054;
pub const LY_BEFORE: i32 = 5055;
pub const LY_COPY: i32 = 5056;
pub const LY_DELETE: i32 = 5057;
pub const LY_UP: i32 = 5058;
pub const LY_DOWN: i32 = 5059;
pub const LY_CHANGE: i32 = 5060;
pub const LY_RENUMBER: i32 = 5061;
pub const LY_DEFAULTS: i32 = 5062;
pub const LY_PAGE_INFO: i32 = 5063;
pub const LY_TITLE: i32 = 5064;
pub const LY_MASTER: i32 = 5065;
pub const LY_DISPLAY: i32 = 5066;
pub const LY_PLAN: i32 = 5067;
pub const LY_3D: i32 = 5068;
pub const LY_ELEVATION: i32 = 5069;
pub const LY_SCHEDULE: i32 = 5070;
pub const LY_UPDATE: i32 = 5071;
pub const LY_LIVE: i32 = 5072;
pub const LY_PLOTS: i32 = 5073;
pub const LY_REVISION: i32 = 5074;
pub const LY_PREV: i32 = 5075;
pub const LY_NEXT: i32 = 5076;
pub const SAMPLE_HOUSE: i32 = 5077;
pub const SCHEDULES: i32 = 5078;
pub const SCHED_DOOR: i32 = 5079;
pub const SCHED_WINDOW: i32 = 5080;
pub const SCHED_FINISH: i32 = 5081;
pub const SCHED_WALL: i32 = 5082;
pub const SCHED_NOTE: i32 = 5083;
pub const COST_FLOOR: i32 = 5084;
pub const COST_SELECTED: i32 = 5085;
pub const COST_ROOM: i32 = 5086;
pub const COST_MASTER: i32 = 5087;
pub const COST_MANAGE: i32 = 5088;
pub const COST_REPORT: i32 = 5089;
pub const COST_PULL: i32 = 5090;
pub const COST_PUSH: i32 = 5091;
pub const R_PBR: i32 = 5092;
pub const R_GLASS: i32 = 5093;
pub const R_TECH: i32 = 5094;
pub const R_WATER: i32 = 5095;
pub const R_HAND: i32 = 5096;
pub const R_DUO: i32 = 5097;
pub const R_NEXT: i32 = 5098;
pub const R_PREV: i32 = 5099;
pub const R_OPTIONS: i32 = 5100;
pub const R_REFLECT: i32 = 5101;
pub const R_DEPTH: i32 = 5102;
pub const R_SLICE: i32 = 5103;
pub const R_DENOISE: i32 = 5104;
pub const R_ROTATE: i32 = 5105;
pub const R_EDGES: i32 = 5106;
pub const R_AO: i32 = 5107;
pub const R_BLOOM: i32 = 5108;
pub const R_SKY: i32 = 5109;
pub const R_BACKDROP: i32 = 5110;
pub const R_IMPORT: i32 = 5111;
pub const R_EXPORT: i32 = 5112;
pub const R_TRACE: i32 = 5113;
pub const R_BAR: i32 = 5114;
pub const SUN_DATE: i32 = 5115;
pub const SUN_STUDY: i32 = 5116;
pub const SUN_IMAGES: i32 = 5117;
pub const SUN_NOW: i32 = 5118;
pub const SUN_ON: i32 = 5119;
pub const SUN_MOVE: i32 = 5120;
pub const MOON_MOVE: i32 = 5121;
pub const SUN_NIGHT: i32 = 5122;
pub const SUN_SHAPE: i32 = 5123;
pub const SUN_CLEAR: i32 = 5124;
pub const CAM_VR: i32 = 5125;
pub const WALK_RECORD: i32 = 5126;
pub const WALK_PAUSE: i32 = 5127;
pub const WALK_STOP_RECORD: i32 = 5128;
pub const WALK_FRAME: i32 = 5129;
pub const WALK_PLAY: i32 = 5130;
pub const WALK_STOP: i32 = 5131;
pub const WALK_KEY_DELETE: i32 = 5132;
pub const WALK_PREVIEW: i32 = 5133;
pub const WALK_KEY_ADD: i32 = 5134;
pub const NAV_ORBIT: i32 = 5135;
pub const NAV_PAN: i32 = 5136;
pub const NAV_DOLLY: i32 = 5137;
pub const NAV_TILT: i32 = 5138;
pub const NAV_CENTER: i32 = 5139;
pub const NAV_FOCUS: i32 = 5140;
pub const NAV_SELECTION: i32 = 5141;
pub const KEY_ORBIT: i32 = 5142;
pub const KEY_PAN: i32 = 5143;
pub const KEY_DOLLY: i32 = 5144;
pub const KEY_TILT: i32 = 5145;
pub const NAV_FORWARD: i32 = 5146;
pub const NAV_BACK: i32 = 5147;
pub const NAV_LEFT: i32 = 5148;
pub const NAV_RIGHT: i32 = 5149;
pub const NAV_UP: i32 = 5150;
pub const NAV_DOWN: i32 = 5151;
pub const NAV_IN: i32 = 5152;
pub const NAV_OUT: i32 = 5153;
pub const NAV_ORBIT_UP: i32 = 5154;
pub const NAV_ORBIT_DOWN: i32 = 5155;
pub const NAV_ORBIT_LEFT: i32 = 5156;
pub const NAV_ORBIT_RIGHT: i32 = 5157;
pub const NAV_TILT_UP: i32 = 5158;
pub const NAV_TILT_DOWN: i32 = 5159;
pub const NAV_TURN_LEFT: i32 = 5160;
pub const NAV_TURN_RIGHT: i32 = 5161;
pub const NAV_SPIN: i32 = 5162;
pub const NAV_SHADOW: i32 = 5163;
pub const NAV_HIDE: i32 = 5164;
pub const NAV_CAPTURE: i32 = 5165;
pub const AXES_FLOAT: i32 = 5166;
pub const AXES_FIXED: i32 = 5167;
pub const AXES_ORIGIN: i32 = 5168;
pub const CAM_PLACE: i32 = 5169;
pub const CAM_SECTION: i32 = 5170;
pub const CAM_BACK_CLIP: i32 = 5171;
pub const CAM_WALL: i32 = 5172;
pub const CAM_OPEN: i32 = 5173;
pub const CAM_ORTHO: i32 = 5174;
pub const CAM_ORTHO_FLOOR: i32 = 5175;
pub const CAM_BACK: i32 = 5176;
pub const CAM_LEFT: i32 = 5177;
pub const CAM_ALL: i32 = 5178;
pub const CAM_EDIT: i32 = 5179;
pub const CAM_SAVE: i32 = 5180;
pub const CAM_RESET: i32 = 5181;
pub const CAM_POSITION: i32 = 5182;
pub const CAM_BAR: i32 = 5183;
pub const CAM_DEFAULTS: i32 = 5184;
pub const CAM_PATH: i32 = 5185;
pub const DIM_AUTO_INSIDE: i32 = 5186;
pub const DIM_DELETE_AUTO: i32 = 5187;
pub const DIM_DELETE_SHOWN: i32 = 5188;
pub const DIM_TEMP: i32 = 5189;
pub const DIM_EXTENSIONS: i32 = 5190;
pub const DIM_TEXT: i32 = 5191;
pub const DIM_MARK: i32 = 5192;
pub const DIM_AUTO_ROOM: i32 = 5193;
pub const DIM_END: i32 = 5194;
pub const DIM_POINTS: i32 = 5195;
pub const DIM_INTERIOR: i32 = 5196;
pub const DIM_BASELINE: i32 = 5197;
pub const DIM_RUNNING: i32 = 5198;
pub const DIM_CENTERLINE: i32 = 5199;
pub const DIM_ANGLE: i32 = 5200;
pub const DIM_TAPE: i32 = 5201;
pub const NOTE_TYPES: i32 = 5202;
pub const NOTE_FIND: i32 = 5203;
pub const NOTE_MACROS: i32 = 5204;
pub const NOTE_RICH: i32 = 5205;
pub const NOTE_LEADER: i32 = 5206;
pub const NOTE_CALLOUT: i32 = 5207;
pub const NOTE_MARK: i32 = 5208;
pub const NOTE_POINT: i32 = 5209;
pub const NOTE_FLAG: i32 = 5210;
pub const NOTE_LIST: i32 = 5211;
pub const NOTE_LABEL: i32 = 5212;
pub const NOTE_NORTH: i32 = 5213;
pub const NOTE_CLOUD: i32 = 5214;
pub const NOTE_INLINE: i32 = 5215;
pub const NOTE_DEFAULTS: i32 = 5216;
pub const NOTE_STYLES: i32 = 5217;
pub const NOTE_ADD_LEADER: i32 = 5218;
pub const NOTE_CLEAR_LEADERS: i32 = 5219;
pub const CAD_CLEAR_POINTS: i32 = 5220;
pub const CAD_INPUT_POINT: i32 = 5221;
pub const CAD_INPUT_LINE: i32 = 5222;
pub const CAD_INPUT_ARC: i32 = 5223;
pub const CAD_ARC_FREE: i32 = 5224;
pub const CAD_ARC_CENTER: i32 = 5225;
pub const CAD_ARC_THIRD: i32 = 5226;
pub const CAD_ARC_TANGENT: i32 = 5227;
pub const CAD_ARC_ABOUT: i32 = 5228;
pub const CAD_BLOCKS: i32 = 5229;
pub const CAD_ARROW: i32 = 5230;
pub const CAD_POLY: i32 = 5231;
pub const CAD_GUIDE: i32 = 5232;
pub const CAD_SPLINE: i32 = 5233;
pub const CAD_BOX: i32 = 5234;
pub const CAD_OVAL: i32 = 5235;
pub const CAD_ELLIPSE: i32 = 5236;
pub const CAD_CIRCLE_RAD: i32 = 5237;
pub const CAD_POINT: i32 = 5238;
pub const CAD_STRETCH: i32 = 5239;
pub const CAD_INSERT_BLOCK: i32 = 5240;
pub const CAD_PICK: i32 = 5241;
pub const CAD_MAKE_BLOCK: i32 = 5242;
pub const CAD_EXPLODE: i32 = 5243;
pub const CAD_BREAK: i32 = 5244;
pub const CAD_JOIN: i32 = 5245;
pub const CAD_FILLET: i32 = 5246;
pub const CAD_CHAMFER: i32 = 5247;
pub const CAD_SET_RADIUS: i32 = 5248;
pub const CAD_TRIM: i32 = 5249;
pub const CAD_EXTEND: i32 = 5250;
pub const CAD_LINE_ARC: i32 = 5251;
pub const CAD_CLOSE: i32 = 5252;
pub const CAD_SIMPLIFY: i32 = 5253;
pub const CAD_CONVERT: i32 = 5254;
pub const CAD_OFFSET: i32 = 5255;
pub const CAD_JOIN_CHAINS: i32 = 5256;
pub const CAD_DEFAULTS: i32 = 5257;
pub const CAD_SPLIT_LINES: i32 = 5258;
pub const PLANT_CHOOSE: i32 = 5259;
pub const PLANT_LIBRARY: i32 = 5260;
pub const PLANT_IMAGE: i32 = 5261;
pub const PLANT_GROW: i32 = 5262;
pub const PLANT_ZONES: i32 = 5263;
pub const PLANT_SCHEDULE: i32 = 5264;
pub const PLANT_DEFAULTS: i32 = 5265;
pub const SITE_CONTOURS: i32 = 5266;
pub const SITE_DELETE: i32 = 5267;
pub const SITE_BEARINGS: i32 = 5268;
pub const SITE_IMPORT: i32 = 5269;
pub const SITE_SPLINE: i32 = 5270;
pub const SITE_ELEVATION: i32 = 5271;
pub const SITE_BREAK: i32 = 5272;
pub const SITE_FLAT: i32 = 5273;
pub const SITE_RAISED: i32 = 5274;
pub const SITE_LOWERED: i32 = 5275;
pub const SITE_HOLE: i32 = 5276;
pub const SITE_PROPERTY: i32 = 5277;
pub const SITE_DRIVE_CURVE: i32 = 5278;
pub const SITE_DRIVE_LINE: i32 = 5279;
pub const SITE_WALK_CURVE: i32 = 5280;
pub const SITE_WALK_LINE: i32 = 5281;
pub const SITE_PATH: i32 = 5282;
pub const SITE_ROUND: i32 = 5283;
pub const SITE_KIDNEY: i32 = 5284;
pub const SITE_BED: i32 = 5285;
pub const SITE_BED_ROUND: i32 = 5286;
pub const SITE_BED_KIDNEY: i32 = 5287;
pub const SITE_GRASS: i32 = 5288;
pub const SITE_GRASS_ROUND: i32 = 5289;
pub const SITE_POND: i32 = 5290;
pub const SITE_POND_ROUND: i32 = 5291;
pub const SITE_POND_KIDNEY: i32 = 5292;
pub const SITE_STEP: i32 = 5293;
pub const SITE_STEP_ROUND: i32 = 5294;
pub const SITE_FENCE: i32 = 5295;
pub const SITE_WALL: i32 = 5296;
pub const SITE_WALL_CURVE: i32 = 5297;
pub const SITE_RETAIN: i32 = 5298;
pub const SITE_RETAIN_CURVE: i32 = 5299;
pub const SITE_CURB: i32 = 5300;
pub const SITE_CURB_CURVE: i32 = 5301;
pub const SITE_SET_REF: i32 = 5302;
pub const SITE_DEL_REF: i32 = 5303;
pub const SITE_CUT_HOUSE: i32 = 5304;
pub const PIPE_VENT: i32 = 5305;
pub const PIPE_GAS: i32 = 5306;
pub const DUCT_RETURN: i32 = 5307;
pub const DUCT_FLEX: i32 = 5308;
pub const PIPE_CONNECT: i32 = 5309;
pub const DUCT_CONNECT: i32 = 5310;
pub const MEP_REMOVE: i32 = 5311;
pub const MEP_DEFAULTS: i32 = 5312;
pub const PIPE_SCHEDULE: i32 = 5313;
pub const DUCT_SCHEDULE: i32 = 5314;
pub const PIPE_SHOW: i32 = 5315;
pub const DUCT_SHOW: i32 = 5316;
pub const MEP_XRAY: i32 = 5317;
pub const EL_MASTER: i32 = 5318;
pub const EL_AUTO_OUTLET: i32 = 5319;
pub const EL_FLOOR_OUTLETS: i32 = 5320;
pub const EL_AUTO_LIGHT: i32 = 5321;
pub const EL_ON: i32 = 5322;
pub const EL_OFF: i32 = 5323;
pub const EL_DELETE: i32 = 5324;
pub const EL_SCHEDULE: i32 = 5325;
pub const EL_ADJUST: i32 = 5326;
pub const EL_OUTLET: i32 = 5327;
pub const EL_GFCI: i32 = 5328;
pub const EL_220: i32 = 5329;
pub const EL_SWITCH: i32 = 5330;
pub const EL_LIGHT: i32 = 5331;
pub const EL_ADD_LIGHT: i32 = 5332;
pub const EL_TO_GFCI: i32 = 5333;
pub const EL_TO_110: i32 = 5334;
pub const EL_BRIGHTNESS: i32 = 5335;
pub const EL_LIGHT_SET: i32 = 5336;
pub const EL_SET_DEFAULT: i32 = 5337;
pub const EL_RESET_BOW: i32 = 5338;
pub const EL_SELECTION_ON: i32 = 5339;
pub const EL_SELECTION_OFF: i32 = 5340;
pub const TRIM_BOARDS: i32 = 5341;
pub const TRIM_QUOINS: i32 = 5342;
pub const MOLD_DEFAULTS: i32 = 5343;
pub const MOLD_ROOMS: i32 = 5344;
pub const MOLD_RESET: i32 = 5345;
pub const MOLD_REPORT: i32 = 5346;
pub const MOLD_LINE: i32 = 5347;
pub const MOLD_PATH: i32 = 5348;
pub const TRIM_BOARD: i32 = 5349;
pub const TRIM_QUOIN: i32 = 5350;
pub const MOLD_REPLACE: i32 = 5351;
pub const MOLD_ROOM_PATH: i32 = 5352;
pub const MOLD_COVERINGS: i32 = 5353;
pub const FX_APPLIANCES: i32 = 5354;
pub const FX_PLUMBING: i32 = 5355;
pub const FX_FIREPLACES: i32 = 5356;
pub const FX_REPORT: i32 = 5357;
pub const FX_LAND: i32 = 5358;
pub const CAB_DEFAULTS: i32 = 5359;
pub const CAB_SCHEDULE: i32 = 5360;
pub const CAB_LIBRARY: i32 = 5361;
pub const COUNTER_DRAW: i32 = 5362;
pub const COUNTER_HOLE: i32 = 5363;
pub const SPLASH_DRAW: i32 = 5364;
pub const CAB_BASE: i32 = 5365;
pub const CAB_WALL: i32 = 5366;
pub const CAB_TALL: i32 = 5367;
pub const CAB_ISLAND: i32 = 5368;
pub const CAB_VANITY: i32 = 5369;
pub const CAB_FILLER: i32 = 5370;
pub const CAB_WALL_FILLER: i32 = 5371;
pub const CAB_TALL_FILLER: i32 = 5372;
pub const CAB_SHELF: i32 = 5373;
pub const CAB_PARTITION: i32 = 5374;
pub const CAB_GENERATE: i32 = 5375;
pub const CAB_OPEN_DOORS: i32 = 5376;
pub const CAB_CLOSE_DOORS: i32 = 5377;
pub const CAB_OPEN_DRAWERS: i32 = 5378;
pub const CAB_CLOSE_DRAWERS: i32 = 5379;
pub const CAB_SET_DEFAULT: i32 = 5380;
pub const CAB_FRONTS: i32 = 5381;
pub const CAB_RESET: i32 = 5382;
pub const MAT_PLAN: i32 = 5383;
pub const MAT_NEW: i32 = 5384;
pub const MAT_EDIT: i32 = 5385;
pub const MAT_IMPORT: i32 = 5386;
pub const MAT_COMPONENT: i32 = 5387;
pub const MAT_OBJECT: i32 = 5388;
pub const MAT_ROOM: i32 = 5389;
pub const MAT_FLOOR: i32 = 5390;
pub const MAT_WHOLE: i32 = 5391;
pub const MAT_MATCH: i32 = 5392;
pub const MAT_BLEND: i32 = 5393;
pub const MAT_LIBRARY: i32 = 5394;
pub const MAT_REPLACE: i32 = 5395;
pub const MAT_PURGE: i32 = 5396;
pub const PAINT_PICK: i32 = 5397;
pub const PAINT_EDIT: i32 = 5398;
pub const MAT_OPTIONS: i32 = 5399;
pub const MAT_DUPLICATE: i32 = 5400;
pub const MAT_RESTORE: i32 = 5401;
pub const MAT_CATALOG: i32 = 5402;
pub const MAT_KEEP: i32 = 5403;
pub const SHOW_FRAME: i32 = 5404;
pub const FRAME_ALL: i32 = 5405;
pub const FRAME_PLAN: i32 = 5406;
pub const FRAME_JOIST: i32 = 5407;
pub const FRAME_RAFTER: i32 = 5408;
pub const FRAME_BEAM: i32 = 5409;
pub const FRAME_BLOCK: i32 = 5410;
pub const FRAME_GENERAL: i32 = 5411;
pub const FRAME_BEARING: i32 = 5412;
pub const FRAME_DIRECTION: i32 = 5413;
pub const FRAME_TRUSS: i32 = 5414;
pub const FRAME_FLOOR_TRUSS: i32 = 5415;
pub const FRAME_GIRDER: i32 = 5416;
pub const FRAME_REF: i32 = 5417;
pub const FRAME_SELECTED: i32 = 5418;
pub const FRAME_PARENT: i32 = 5419;
pub const FRAME_KEEP: i32 = 5420;
pub const FRAME_HEADERS: i32 = 5421;
pub const FRAME_LEVEL: i32 = 5422;
pub const DECK_RAIL: i32 = 5423;
pub const DRAW_PORCH: i32 = 5424;
pub const SITE_POLYGON: i32 = 5425;
pub const DECK_DETAILS: i32 = 5426;
pub const DRAW_RAILING: i32 = 5427;
pub const MAKE_WELL: i32 = 5428;
pub const ADD_STAIR_BREAK: i32 = 5429;
pub const REMOVE_STAIR_BREAK: i32 = 5430;
pub const STAIR_DEFAULTS: i32 = 5431;
pub const STAIR_DOWN: i32 = 5432;
pub const STRUCT_COLUMN: i32 = 5433;
pub const STRUCT_SOFFIT: i32 = 5434;
pub const REBUILD_ROOF: i32 = 5435;
pub const AUTO_ROOF: i32 = 5436;
pub const EDIT_ROOFS: i32 = 5437;
pub const ROOF_PLANE: i32 = 5438;
pub const GABLE_LINE: i32 = 5439;
pub const ROOF_JOIN_TOOL: i32 = 5440;
pub const SKY_LIGHT: i32 = 5441;
pub const ROOF_HOLE: i32 = 5442;
pub const DORMER: i32 = 5443;
pub const FLOAT_DORMER: i32 = 5444;
pub const GABLE_WINDOW: i32 = 5445;
pub const REMOVE_GABLE: i32 = 5446;
pub const JOIN_ROOFS: i32 = 5447;
pub const GABLE_WALLS: i32 = 5448;
pub const HIP_WALLS: i32 = 5449;
pub const FOUNDATION_DEFAULTS: i32 = 5450;
pub const FOUNDATION_AUTO: i32 = 5451;
pub const FOUNDATION_SELECT: i32 = 5452;
pub const FOUNDATION_REMOVE: i32 = 5453;
pub const SLAB_DRAW: i32 = 5454;
pub const SLAB_EDGE: i32 = 5455;
pub const SLAB_CUT: i32 = 5456;
pub const ROUND_PIER: i32 = 5457;
pub const SQUARE_PAD: i32 = 5458;
pub const ROOM_DEFINITIONS: i32 = 5459;
pub const AUTO_ROOM_NAMES: i32 = 5460;
pub const CEILING_MENU: i32 = 5461;
pub const FLAT_CEILING: i32 = 5462;
pub const VAULT_CEILING: i32 = 5463;
pub const CATHEDRAL: i32 = 5464;
pub const TRAY_CEILING: i32 = 5465;
pub const COFFER_CEILING: i32 = 5466;
pub const NO_CEILING: i32 = 5467;
pub const CEILING_PLANE: i32 = 5468;
pub const DELETE_CEILINGS: i32 = 5469;
pub const MAKE_UNIT: i32 = 5470;
pub const EXPLODE_UNIT: i32 = 5471;
pub const OPEN_2D: i32 = 5472;
pub const CLOSE_2D: i32 = 5473;
pub const OPEN_3D: i32 = 5474;
pub const CLOSE_3D: i32 = 5475;
pub const SLIDING_DOOR: i32 = 5476;
pub const GARAGE_DOOR: i32 = 5477;
pub const BAY_WINDOW: i32 = 5478;
pub const BOW_WINDOW: i32 = 5479;
pub const OPENING_DEFAULTS: i32 = 5480;
pub const POLYGON_ROOM: i32 = 5481;
pub const FIX_WALLS: i32 = 5482;
pub const WALL_TYPES_EDIT: i32 = 5483;
pub const WALL_HATCH: i32 = 5484;
pub const WALL_REGION: i32 = 5485;
pub const SLAB_FOOTING: i32 = 5486;
pub const PONY_WALL: i32 = 5487;
pub const GLASS_WALL: i32 = 5488;
pub const GLASS_PONY: i32 = 5489;
pub const CURVE_EXT: i32 = 5490;
pub const CURVE_INT: i32 = 5491;
pub const CURVE_FOUND: i32 = 5492;
pub const CURVE_HALF: i32 = 5493;
pub const CURVE_PONY: i32 = 5494;
pub const KEY_EDITOR: i32 = 5495;
pub const PASTE_HOLD: i32 = 5496;
pub const COPY_IN_PLACE: i32 = 5497;
pub const DUPLICATE_ITEM: i32 = 5498;
pub const COPY_POSITION: i32 = 5499;
pub const POSITION_PASTE: i32 = 5500;
pub const NEXT_HIT: i32 = 5501;
pub const TRANSFORM: i32 = 5502;
pub const MULTIPLE_COPY: i32 = 5503;
pub const PARALLEL_ITEM: i32 = 5504;
pub const POINT_MOVE: i32 = 5505;
pub const CENTER_ITEM: i32 = 5506;
pub const REFLECT_ITEM: i32 = 5507;
pub const ADD_BREAK: i32 = 5508;
pub const ENTITY_LAYER: i32 = 5509;
pub const ALIGN_ITEMS: i32 = 5510;
pub const LAYER_PAINT: i32 = 5511;
pub const LAYER_PICK: i32 = 5512;
pub const MANAGE_LAYERS: i32 = 5513;
pub const NEW_LAYER: i32 = 5514;
pub const LAYER_PRESETS: i32 = 5515;
pub const ZOOM_REGION: i32 = 5516;
pub const PAN_TOOL: i32 = 5517;
pub const NEW_WALL_OPTIONS: i32 = 5518;
pub const RESET_WALL_OPTIONS: i32 = 5519;
pub const NEW_OPENING_OPTIONS: i32 = 5520;
pub const RESET_OPENING_OPTIONS: i32 = 5521;
pub const NEW_BEAM_OPTIONS: i32 = 5522;
pub const RESET_BEAM_OPTIONS: i32 = 5523;
pub const NEW_DECK_OPTIONS: i32 = 5524;
pub const RESET_DECK_OPTIONS: i32 = 5525;
pub const DECK_TO_ROOM: i32 = 5526;
pub const NEW_STAIR_OPTIONS: i32 = 5527;
pub const RESET_STAIR_OPTIONS: i32 = 5528;
pub const NEW_ROOF_OPTIONS: i32 = 5529;
pub const RESET_ROOF_OPTIONS: i32 = 5530;
pub const NEW_SITE_OPTIONS: i32 = 5531;
pub const RESET_SITE_OPTIONS: i32 = 5532;
pub const DORMER_DEFAULTS: i32 = 5533;
pub const IMAGE_PLAN: i32 = 5534;
pub const IMAGE_3D: i32 = 5535;
pub const MODEL_EXPORT: i32 = 5536;
pub const WALK_SELECTED_FILE: i32 = 5537;
pub const NEW_SHAPED_STAIR: i32 = 5538;
pub const FIT_BUILDING: i32 = 5539;
pub const FIT_MODEL: i32 = 5540;
pub const EXIT_CAMERA: i32 = 5541;
pub const CAM_ISO_PREV: i32 = 5542;
pub const CAM_ISO_NEXT: i32 = 5543;
pub const CAM_LOWER: i32 = 5544;
pub const CAD_DETAILS: i32 = 5545;
pub const PROJECT_STANDARDS: i32 = 5546;
pub const STYLE_PALETTES: i32 = 5547;
pub const DETAIL_DESIGNATIONS: i32 = 5548;
pub const DETAIL_SHEET: i32 = 5549;
pub const X18_LIBRARY: i32 = 5550;
pub const WALL_BAND: i32 = 5551;
pub const CUSTOM_TOOLBARS: i32 = 5552;
pub const CUSTOM_WORKSPACES: i32 = 5553;
pub const DETAIL_BROWSER: i32 = 5554;
pub const IMPORT_DETAILS: i32 = 5555;
pub const EXPORT_DETAIL: i32 = 5556;
pub const LAYOUT_OPTIONS: i32 = 5557;
pub const TOOL_GUIDE: i32 = 5558;
pub const IMPORT_WORKSPACE: i32 = 5559;
pub const PERSONAL_LIBRARY: i32 = 5560;
pub const TRACE_PLAN: i32 = 5561;
pub const PROJECT_IMPORT: i32 = 5562;
pub const REDLINES: i32 = 5563;
pub const WALL_INSULATION: i32 = 5564;
pub const MATERIAL_GENERATOR: i32 = 5565;
pub const ASSISTANT_REVIEW: i32 = 5566;
pub const ESTIMATE_IMPORT: i32 = 5567;
pub const SMART_MACROS: i32 = 5568;
pub const OBJECT_PROPERTIES: i32 = 5569;
pub const VIEW_LABELS: i32 = 5570;
pub const ASSEMBLIES: i32 = 5571;
pub const DRAWING_INSPECTOR: i32 = 5572;
pub const OFFICE_STANDARDS: i32 = 5573;
pub const COMPARE_REVISIONS: i32 = 5574;
pub const RENOVATION: i32 = 5575;
pub const GENERATE_SET: i32 = 5576;
pub const COMPLETE_ESTIMATE: i32 = 5577;
pub const RESET_HOUSE: i32 = 5578;
pub const ORBIT_ABOVE_GROUND: i32 = 5579;
pub const ROOF_DRAINAGE: i32 = 5580;
pub const PORCH_EDGE: i32 = 5581;
// Keep all 16,384 possible catalog rows clear of the layout commands
// (8001+), main toolbar (8700+) and edit toolbar (10000+).
pub const LIBRARY_ITEM: i32 = 12000;
#[repr(C)]
#[derive(Copy, Clone, Default, PartialEq)]
pub struct WallPreset {
    pub width: f64,
    pub height: f64,
    pub kind: i32,
    pub style: [i8; 32],
}
#[repr(C)]
#[derive(Copy, Clone, Default, PartialEq)]
pub struct BeamPreset {
    pub width: f64,
    pub depth: f64,
    pub top: f64,
    pub plies: i32,
    pub drywall: bool,
    pub fixed: bool,
}
#[repr(C)]
#[derive(Copy, Clone, PartialEq)]
pub struct DeckPreset {
    pub material: [i8; 256],
    pub edges: [i8; 16],
    pub style: [i8; 32],
    pub height: f64,
    pub rail: f64,
    pub fixed: bool,
    pub steps: bool,
}
impl Default for DeckPreset {
    fn default() -> Self {
        Self {
            material: [0; 256],
            edges: [0; 16],
            style: [0; 32],
            height: 0.0,
            rail: 0.0,
            fixed: false,
            steps: false,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct StairPreset {
    pub width: [f64; 8],
    pub tread: f64,
    pub rotation: [f64; 9],
    pub rails: [i8; 8],
    pub style: [i8; 32],
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct ViewBox {
    pub lo: V3,
    pub hi: V3,
    pub valid: bool,
    pub has_frame: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct PasteOutline {
    pub points: *mut V,
    pub delta: V,
    pub box_: Bounds,
    pub n: i32,
    pub capacity: i32,
    pub limited: bool,
    pub placed: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct AppPart0 {
    pub style: [i8; 32],
    pub material: [[i8; 64]; 6],
    pub height: f64,
}
#[repr(C)]
#[derive(Copy, Clone, PartialEq)]
pub struct AppPart1 {
    pub pitch: f64,
    pub overhang: f64,
    pub ceiling_pitch: f64,
    pub pitch_set: bool,
    pub overhang_set: bool,
    pub shaft: bool,
    pub ceiling_pitch_set: bool,
    pub shape: [i8; 12],
    pub lock: [i8; 16],
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct AppPart2 {
    pub center: V,
    pub scale: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct AppPart3 {
    pub wall: *mut Json,
    pub a: V,
    pub b: V,
    pub normal: V,
    pub base: f64,
}
impl tagPOINT {
    /// Mouse messages carry signed 16-bit coordinates in the low two
    /// words, including negative positions on secondary monitors.
    pub(crate) fn from_message(value: i64) -> Self {
        Self {
            x: i32::from(value as i16),
            y: i32::from((value >> 16) as i16),
        }
    }

    pub(crate) fn message_bits(self) -> i64 {
        i64::from(self.x as u16) | (i64::from(self.y as u16) << 16)
    }
}

#[test]
fn window_mouse_messages_keep_both_signed_words() {
    for x in [-32768, -1250, -1, 0, 100, 32767] {
        for y in [-32768, -655, -1, 0, 123, 32767] {
            let point = tagPOINT { x, y };
            let result = tagPOINT::from_message(point.message_bits());
            assert_eq!((result.x, result.y), (x, y));
        }
    }
}

#[inline]
pub extern "C" fn ui_dpi() -> i32 {
    if !editor_available() {
        return 96;
    }
    let dpi = app().dpi.get();
    if (96..=768).contains(&dpi) {
        dpi
    } else {
        96
    }
}

#[inline]
pub extern "C" fn tool_zoom() -> f64 {
    if !editor_available() {
        return 1.0;
    }
    return if (app().printing.get() as i32) != 0 {
        app().zoom.get()
    } else {
        (app().zoom.get() * (96.0f64 / (ui_dpi() as f64)))
    };
}

#[inline]
pub extern "C" fn ui_px(units0: i32) -> i32 {
    return MulDiv(units0, ui_dpi(), 96);
}

#[inline]
pub extern "C" fn ui_units(pixels: i32) -> i32 {
    return MulDiv(pixels, 96, ui_dpi());
}

#[inline]
pub extern "C" fn ui_metric(id0: i32) -> i32 {
    return GetSystemMetricsForDpi(id0, ui_dpi() as u32);
}

#[inline]
pub unsafe extern "C" fn window_dpi(h: *mut c_void) -> i32 {
    let dpi: u32 = GetDpiForWindow(h);
    return (if dpi >= 96u32 && dpi <= 768u32 {
        (dpi as i32)
    } else {
        ui_dpi()
    });
}

#[inline]
pub unsafe extern "C" fn select_one(o: *mut Json) {
    let editor = app();
    if o.is_null() {
        editor.clear_selection();
        return;
    }
    editor.context_selection.set(false);
    if editor.sel.get() != o {
        editor.dim_extensions.set(false);
        editor.picked_frame.set(-1);
    }
    editor.sel.set(o);
    editor.others_count.set(0);
}

#[inline]
pub extern "C" fn selection_count() -> i32 {
    if !editor_available() {
        return 0;
    }
    app().selection_len() as i32
}

#[inline]
pub extern "C" fn selected_at(i: i32) -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    app().selection_at(i)
}

#[test]
fn selection_never_returns_a_stale_slot() {
    let editor = app();
    let primary = std::ptr::dangling_mut::<Json>();
    editor.sel.set(primary);
    editor.others.as_array_of_cells()[0].set(primary);
    editor.others_count.set(i32::MAX);
    assert_eq!(selection_count(), 4096);
    editor.others_count.set(1);
    assert_eq!(selected_at(1), primary);
    for i in [i32::MIN, -1, 2, i32::MAX] {
        assert!(selected_at(i).is_null());
    }
    editor.sel.set(null_mut());
    assert!(selected_at(1).is_null());
}

pub const GRIP_MOVE: i32 = 3;
pub const GRIP_ROTATE: i32 = 4;
pub const GRIP_SWING: i32 = 5;
pub const GRIP_JAMB_A: i32 = 6;
pub const GRIP_JAMB_B: i32 = 7;
pub const GRIP_CURVE_A: i32 = 8;
pub const GRIP_CURVE_B: i32 = 9;
pub const GRIP_CONNECT: i32 = 10;
pub const GRIP_SITE_REFERENCE: i32 = 11;
pub const GRIP_SITE_RADIUS: i32 = 12;
pub const GRIP_SITE_GATE: i32 = 13;
pub const GRIP_NOTE_TIP: i32 = 14;
pub const GRIP_NOTE_WIDTH: i32 = 15;
pub const GRIP_CORNER: i32 = 16;
pub const GRIP_EDGE: i32 = 20;
pub const GRIP_END: i32 = 24;
pub const SNAP_END: i32 = 0;
pub const SNAP_MID: i32 = 1;
pub const SNAP_CENTER: i32 = 2;
pub const SNAP_QUAD: i32 = 3;
pub const SNAP_CROSS: i32 = 4;
pub const SNAP_PERP: i32 = 5;
pub const SNAP_NEAR: i32 = 6;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct PlanGrips {
    pub center: V,
    pub at: [V; 12],
    pub code: [i32; 12],
    pub n: i32,
    pub box_: Bounds,
    pub fence: *mut Json,
    pub leaders: *mut Json,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Transform {
    pub delta: V,
    pub center: V,
    pub angle: f64,
    pub reflect: bool,
}
pub type SketchDone = unsafe extern "C" fn(*mut Json);
pub type InspectChange = unsafe extern "C" fn(*mut c_void, *mut Json, *mut c_void);
pub type InspectDiagram = unsafe extern "C" fn(*mut c_void, tagRECT, *mut Json, *mut c_void);
pub type DialogProc = unsafe extern "C" fn(*mut c_void, u32, u64, i64) -> i64;
pub type RecordWriter = unsafe extern "system" fn(
    *mut c_void,
    *mut tagHANDLETABLE,
    *mut tagENHMETARECORD,
    i32,
    i64,
) -> i32;
pub type WallPreview = unsafe extern "C" fn(*mut c_void, *mut Json, V, V, bool);
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct EditAction {
    pub definition: *mut Json,
    pub cmd: i32,
    pub band: i32,
    pub enabled: bool,
    pub checked: bool,
}
pub const EDIT_CAP: i32 = 128;
pub const EDIT_BASE: i32 = 10000;
pub const EDIT_ALIGN: i32 = 10200;
pub const DISTANCE: i32 = 0;
pub const REAL_VALUE: i32 = 1;
pub const LABEL: i32 = 2;
pub const POSITIVE: i32 = 3;
pub const CHECK_BOX: i32 = 4;
pub const CHOICE: i32 = 5;
pub const INTEGER: i32 = 6;
pub const DEGREES: i32 = 7;
pub const ANGLE_VALUE: i32 = 8;
pub const ROOF_PITCH: i32 = 9;
pub const PITCH_ANGLE: i32 = 10;
pub const HEX_COLOR: i32 = 11;
pub const READ_FIELD: i32 = 12;
pub const ACTION_FIELD: i32 = 13;
pub const PAPER_LENGTH: i32 = 14;
pub const PAPER_HEIGHT: i32 = 15;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Field {
    pub o: *mut Json,
    pub key: *mut i8,
    pub label: *mut u16,
    pub type_: i32,
    pub value: f64,
    pub edited: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Form {
    pub fields: [Field; 8],
    pub n: i32,
    pub title: *mut u16,
    pub owner: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Setting {
    pub page: *mut u16,
    pub path: *mut i8,
    pub label: *mut u16,
    pub type_: i32,
    pub initial: f64,
    pub min: f64,
    pub max: f64,
    pub options: *mut i8,
    pub items: *mut Json,
}
impl Setting {
    /// Empty fields for immutable inspector descriptions shared by all dialogs.
    pub(crate) const EMPTY: Self = Self {
        page: null_mut(),
        path: null_mut(),
        label: null_mut(),
        type_: 0,
        initial: 0.0,
        min: 0.0,
        max: 0.0,
        options: null_mut(),
        items: null_mut(),
    };
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Inspector {
    pub title: *mut u16,
    pub target: *mut Json,
    pub fields: *mut Setting,
    pub count: i32,
    pub owner: *mut c_void,
    pub initial_page: *mut u16,
    pub defaults: *mut Json,
    pub mixed: *mut Json,
    pub material: bool,
    pub image: *mut Json,
    pub diagram: Option<InspectDiagram>,
    pub context: *mut c_void,
    pub on_edit: Option<InspectChange>,
    pub validation_error: *mut u16,
    pub preview_fields: *mut Json,
    pub help: *mut u16,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct PlanPalette {
    pub background: u32,
    pub line: u32,
    pub fill: u32,
    pub handle: u32,
    pub secondary: u32,
    pub selected_edge: u32,
    pub grid: u32,
    pub grid_major: u32,
    pub snap: u32,
    pub extension: u32,
    pub crosshair: u32,
    pub reference: u32,
    pub dark: bool,
    pub handle_size: i32,
    pub fill_alpha: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct InterfacePalette {
    pub chrome: u32,
    pub raised: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub hover: u32,
    pub pressed: u32,
    pub accent: u32,
    pub active: u32,
    pub inactive: u32,
    pub field: u32,
    pub menu: u32,
    pub dark: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct PrintArea {
    pub width: i32,
    pub height: i32,
    pub dpi_x: i32,
    pub dpi_y: i32,
    pub paper_width: i32,
    pub paper_height: i32,
    pub offset_x: i32,
    pub offset_y: i32,
}
/// Space required by plan_argument and file_buffer, including the terminator.
pub const DRAWING_PATH_UNITS: usize = 32_768;

pub type PreparePrint = unsafe extern "C" fn(*mut PrintArea, *mut c_void) -> i32;
pub type PrintPage = unsafe extern "C" fn(*mut c_void, i32, *mut c_void) -> bool;
pub const GROW_X: i32 = 1;
pub const GROW_Y: i32 = 2;
pub const MOVE_X: i32 = 4;
pub const MOVE_Y: i32 = 8;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct DialogAnchor {
    pub id: i32,
    pub flags: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DialogLayout {
    pub size: tagSIZE,
    pub anchors: *const DialogAnchor,
    pub count: i32,
    pub dpi: i32,
    pub base: [tagRECT; 32],
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RoomSection {
    pub valid: bool,
    pub below: bool,
    pub above: bool,
    pub type_: [i8; 24],
    pub base: f64,
    pub floor: f64,
    pub floor_finish: f64,
    pub slab: f64,
    pub ceiling: f64,
    pub finish: f64,
    pub depth: f64,
    pub peak: f64,
    pub upper: f64,
    pub platform: f64,
    pub drop: f64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct SpecPreview {
    pub plan: *mut Json,
    pub hosts: *mut Json,
    pub flat: Bounds,
    pub ground: Bounds,
    pub low: f64,
    pub high: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub scale: f64,
    pub pan: V,
    pub technique: i32,
    pub monochrome: bool,
    pub weights: bool,
    pub frame: bool,
    pub room: RoomSection,
}
pub const MAX_TEXTURE_FIELDS: i32 = 24;
pub type FilterRows = unsafe extern "C" fn(*mut Json, *mut u16);
pub const TOOL_MATCH_LIMIT: i32 = 14;
#[repr(C)]
#[derive(Default)]
pub struct OpeningPlacement {
    pub wall: *mut Json,
    pub existing: *mut Json,
    pub draft: *mut Json,
    pub fit: bool,
}
/// Native output only. Its line pointers refer to this exact address.
#[repr(C)]
pub struct RoomCaption {
    pub name: [i8; 1024],
    pub measure: [i8; 160],
    pub area: [i8; 64],
    pub lines: [*mut i8; 12],
    pub n: i32,
    pub names: i32,
    pub anchor: V,
    pub height: f64,
}
impl Default for RoomCaption {
    fn default() -> Self {
        Self {
            name: [0; 1024],
            measure: [0; 160],
            area: [0; 64],
            lines: [null_mut(); 12],
            n: 0,
            names: 0,
            anchor: Default::default(),
            height: 0.0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct FrameLabelBox {
    pub center: V,
    pub axis: V,
    pub half_width: f64,
    pub half_height: f64,
    pub wall: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct PlatformEdit {
    pub defaults: *mut Json,
    pub height: f64,
    pub angle: f64,
    pub base: f64,
    pub grade: f64,
    pub auto_height: f64,
    pub auto_angle: f64,
    pub follow: bool,
    pub align: bool,
    pub porch: bool,
    pub slab: bool,
    pub kind: *mut i8,
}
#[inline]
pub extern "C" fn frame_tool() -> bool {
    if !editor_available() {
        return false;
    }
    return app().variant.get() >= FRAME_JOIST && app().variant.get() <= FRAME_REF;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Plank {
    pub along: f64,
    pub across: f64,
    pub edge: f64,
    pub board: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct PaintHit {
    pub owner: *mut Json,
    pub level: *mut Json,
    pub at: V,
    pub room: i32,
    pub slot: [i8; 128],
    pub normal: V3,
    pub elevation: f64,
    pub distance: f64,
    pub molding: i32,
    pub source: *mut Json,
}
impl Default for PaintHit {
    fn default() -> Self {
        Self {
            owner: Default::default(),
            level: Default::default(),
            at: Default::default(),
            room: Default::default(),
            slot: [Default::default(); 128],
            normal: Default::default(),
            elevation: Default::default(),
            distance: Default::default(),
            molding: Default::default(),
            source: Default::default(),
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct PaintSet {
    pub items: *mut PaintHit,
    pub n: i32,
    pub capacity: i32,
    pub limited: bool,
}
pub const CAB_BACK: i32 = 0;
pub const CAB_SIDE: i32 = 1;
pub const CAB_FRONT: i32 = 2;
pub const CAB_CUT: i32 = 3;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Footprint {
    pub pt: [V; 16],
    pub edge: [i32; 16],
    pub n: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Cabinet {
    pub owner: *mut Json,
    pub kind: *mut Json,
    pub props: *mut Json,
    pub family: *mut i8,
    pub type_: *mut i8,
    pub defaults: *mut i8,
    pub center: V,
    pub u: V,
    pub d: V,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub z: f64,
    pub toe: f64,
    pub recess: f64,
    pub seat: f64,
    pub thick: f64,
    pub overhang: f64,
    pub top: bool,
    pub wall: bool,
    pub island: bool,
    pub vanity: bool,
    pub filler: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct CabinetFace {
    pub kind: *mut i8,
    pub style: *mut i8,
    pub a: V,
    pub b: V,
    pub bottom: f64,
    pub top: f64,
    pub row: i32,
    pub left: bool,
    pub low_pull: bool,
    pub outside: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Basin {
    pub center: V,
    pub faucet: V,
    pub w: f64,
    pub d: f64,
    pub r: f64,
    pub depth: f64,
    pub oval: bool,
    pub show_faucet: bool,
    pub vessel: bool,
    pub apron: bool,
    pub cooktop: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Filler {
    pub owner: *mut Json,
    pub other: *mut Json,
    pub pts: [V; 4],
    pub width: f64,
    pub depth: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Splash {
    pub a: V,
    pub b: V,
    pub n: V,
    pub bottom: f64,
    pub top: f64,
    pub thickness: f64,
    pub owner: *mut Json,
    pub material: *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct CounterCell {
    pub owner: *mut Json,
    pub normal: [V; 16],
    pub plane: [f64; 16],
    pub n: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Counter {
    pub owner: *mut Json,
    pub outline: *mut Json,
    pub holes: *mut Json,
    pub members: *mut Json,
    pub bottom: f64,
    pub thickness: f64,
    pub area: f64,
    pub material: *mut i8,
    pub edge: *mut i8,
    pub waterfall: *mut bool,
    pub cells: *mut CounterCell,
    pub ncells: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Kitchen {
    pub tops: *mut Counter,
    pub splash: *mut Splash,
    pub fill: *mut Filler,
    pub n: i32,
    pub ns: i32,
    pub nf: i32,
    pub limited: bool,
    pub cells: *mut CounterCell,
    pub ncells: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct CabinetEnds {
    pub left: bool,
    pub right: bool,
}
#[inline]
pub extern "C" fn corner_tool() -> bool {
    if !editor_available() {
        return false;
    }
    return (app().variant.get() == TRIM_BOARD || app().variant.get() == TRIM_QUOIN)
        && app().view.get() == PLAN_VIEW
        && app().edit_mode.get() == 0;
}

pub const DRAG_CONNECTION: i32 = 6;
pub const DRAG_RUN: i32 = 7;
pub const DRAG_SITE: i32 = 8;
pub const DRAG_CAD: i32 = 9;
pub const DRAG_NOTE: i32 = 10;
pub const DRAG_PORCH: i32 = 11;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct LightPanel {
    pub item: *mut Json,
    pub fields: *mut Setting,
    pub output: [i8; 128],
}
impl Default for LightPanel {
    fn default() -> Self {
        Self {
            item: null_mut(),
            fields: null_mut(),
            output: [0; 128],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Lamp {
    pub point: V3,
    pub dir: V3,
    pub rgb: V3,
    pub gain: f64,
    pub range: f64,
    pub cosine: f64,
    pub dropoff: f64,
    pub spot: bool,
    pub shadows: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Lamps {
    pub count: i32,
    pub lamps: [Lamp; 64],
}
impl Default for Lamps {
    fn default() -> Self {
        Self {
            count: 0,
            lamps: [Default::default(); 64],
        }
    }
}

#[inline]
pub extern "C" fn tee_count(mask: u8) -> i32 {
    return ((mask as i32) & 1) + (((mask as i32) >> 1) & 1);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct FencePost {
    pub p: V,
    pub dir: V,
    pub s: f64,
    pub end: bool,
    pub gate: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct FenceLayout {
    pub post: *mut FencePost,
    pub length: f64,
    pub n: i32,
    pub closed: bool,
    pub limited: bool,
}
pub const CAD_DEFAULT_FIELDS: i32 = 12;
pub const NOTE_MAX_TEXT: i32 = 32767;
pub const NOTE_MAX_LINES: i32 = 4096;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct NoteBox {
    pub content: *mut u16,
    pub lines: *mut *mut u16,
    pub n: i32,
    pub size: f64,
    pub width: f64,
    pub height: f64,
    pub left: f64,
    pub angle: f64,
    pub at: V,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub ink: *mut i8,
    pub fill: *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct PlanTextMatch {
    pub item: *mut Json,
    pub group: *mut i8,
    pub field: *mut i8,
    pub value: *mut i8,
    pub occurrences: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct PlanTextResults {
    pub entries: [PlanTextMatch; 200],
    pub fields: i32,
}
impl Default for PlanTextResults {
    fn default() -> Self {
        Self {
            entries: [Default::default(); 200],
            fields: 0,
        }
    }
}

pub const LEADER_GRIP: i32 = 1000000;
pub const DIM_MAX_POINTS: i32 = 2048;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DimFoot {
    pub p: V,
    pub foot: V,
    pub start: V,
    pub end: V,
    pub dir: V,
    pub s: f64,
    pub index: i32,
    pub extension: bool,
    pub center: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct DimText {
    pub center: V,
    pub home: V,
    pub a: V,
    pub b: V,
    pub line_start: V,
    pub line_end: V,
    pub angle: f64,
    pub value: f64,
    pub raw: f64,
    pub from: i32,
    pub to: i32,
    pub seg: i32,
    pub secondary: bool,
    pub leader: bool,
    pub value_text: [i8; 512],
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DimLayout {
    pub feet: *mut DimFoot,
    pub texts: *mut DimText,
    pub n: i32,
    pub labels: i32,
    pub u: V,
    pub normal: V,
    pub center: V,
    pub total: f64,
    pub angle: f64,
    pub radius: f64,
    pub start: f64,
    pub sweep: f64,
    pub size: f64,
    pub mark: f64,
    pub style: *mut Json,
    pub angular: bool,
    pub running: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DimHit {
    pub p: V,
    pub anchor: *mut Json,
    pub center: bool,
    pub along: f64,
    pub away: f64,
    pub order: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DimHits {
    pub hits: *mut DimHit,
    pub n: i32,
    pub cap: i32,
    pub limited: bool,
}
pub const MAX_CLEARANCES: i32 = 8;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Clearance {
    pub a: V,
    pub b: V,
    pub shift: V,
    pub value: f64,
    pub label: [i8; 64],
}
impl Default for Clearance {
    fn default() -> Self {
        Self {
            a: Default::default(),
            b: Default::default(),
            shift: Default::default(),
            value: 0.0,
            label: [0; 64],
        }
    }
}

pub const DIM_GRIP: i32 = 16384;
pub const DIM_LABEL_GRIP: i32 = 18432;
pub const DIM_ROTATE_GRIP: i32 = 20480;
pub const DIM_GAP_GRIP: i32 = 22528;
pub const DIM_OVER_GRIP: i32 = 24576;
pub const DIM_EXTEND_LOW: i32 = 26624;
pub const DIM_EXTEND_HIGH: i32 = 26625;
pub const DIM_ADD_GRIP: i32 = 26626;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct CutPlane {
    pub n: V3,
    pub k: f64,
}
pub const EYE: i32 = 0;
pub const PITCH: i32 = 1;
pub const HEADING: i32 = 2;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Key {
    pub distance: f64,
    pub arrival: f64,
    pub departure: f64,
    pub value: [f64; 3],
    pub speed: f64,
    pub point: *mut Json,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Route {
    pub pts: *mut V,
    pub cum: *mut f64,
    pub feet: *mut f64,
    pub keys: *mut Key,
    pub n: i32,
    pub controls: i32,
    pub length: f64,
    pub yaw: f64,
    pub duration: f64,
    pub closed: bool,
    pub started: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct HeadView {
    pub eye: V3,
    pub forward: V3,
    pub up: V3,
    pub left: f64,
    pub right: f64,
    pub down: f64,
    pub top: f64,
    pub width: i32,
    pub height: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct HeadOrigin {
    pub base: V3,
    pub yaw: f64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct SolarDay {
    pub rise: f64,
    pub set: f64,
    pub noon: f64,
    pub polar: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct SunMap {
    pub origin: V,
    pub offset: V,
    pub grade: f64,
    pub cell: f64,
    pub width: i32,
    pub height: i32,
    pub height_map: *mut f32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Sky {
    pub w: i32,
    pub h: i32,
    pub pixels: *mut u32,
    pub image: *mut c_void,
    pub sun: V3,
    pub moon: V3,
    pub key: V3,
    pub tint: V3,
    pub zenith: V3,
    pub horizon: V3,
    pub intensity: f64,
    pub rotation: f64,
    pub clouds: f64,
    pub day: f64,
    pub background: u32,
    pub sphere: bool,
    pub sky: bool,
    pub night: bool,
    pub casts: bool,
    pub hdr: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct DrawingEdges {
    pub hand: bool,
    pub ink: u32,
    pub alpha: f64,
    pub width: f64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct TableWriter {
    pub file: *mut c_void,
    pub count: i32,
    pub column: i32,
    pub row: i32,
    pub excel: bool,
    pub html: bool,
    pub tab: bool,
    pub failed: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct ReportText {
    pub data: *mut i8,
    pub size: usize,
    pub capacity: usize,
    pub failed: bool,
}
pub const SCOPE_ROOMS: i32 = 0;
pub const SCOPE_FLOOR: i32 = 1;
pub const SCOPE_PLAN: i32 = 2;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct FeatureMesh {
    pub faces: *mut FeatureFace,
    pub n: i32,
    pub cap: i32,
    pub hash: u32,
    pub limited: bool,
}
pub type EdgeFn = unsafe extern "C" fn(*mut c_void, V3, V3);
#[repr(C)]
#[derive(Copy, Clone)]
pub struct EdgeSketch {
    pub extend: f64,
    pub amplitude: f64,
    pub frequency: f64,
    pub seed: u32,
    pub draw: Option<EdgeFn>,
    pub context: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct CurveChain {
    pub parts: [*mut Json; 360],
    pub points: [V; 361],
    pub center: V,
    pub reverse: [bool; 360],
    pub count: i32,
    pub radius: f64,
    pub sweep: f64,
}
impl Default for CurveChain {
    fn default() -> Self {
        Self {
            parts: [null_mut(); 360],
            points: [Default::default(); 361],
            center: Default::default(),
            reverse: [false; 360],
            count: 0,
            radius: 0.0,
            sweep: 0.0,
        }
    }
}

pub const P_BROWSER: i32 = 0;
pub const P_MATERIALS: i32 = 1;
pub const P_LAYERS: i32 = 2;
pub const P_PROJECT: i32 = 3;
pub const P_PALETTE: i32 = 4;
pub const P_PROPERTIES: i32 = 5;
pub const P_HISTORY: i32 = 6;
pub const P_WALK: i32 = 7;
pub const P_CAMERAS: i32 = 8;
pub const P_ESTIMATE: i32 = 9;
pub const P_LIBRARY: i32 = 10;
pub const P_OPENINGS: i32 = 11;
pub const PANEL_COUNT: i32 = 12;
pub const DOCK_TAB: i32 = 0;
pub const DOCK_ABOVE: i32 = 1;
pub const DOCK_BELOW: i32 = 2;
pub const DOCK_END: i32 = 3;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct DockPos {
    pub side: i32,
    pub group: i32,
    pub index: i32,
}
pub const LIB_OBJECT: i32 = 0;
pub const LIB_STYLE: i32 = 1;
pub const LIB_MATERIAL: i32 = 2;
pub const LIB_CUSTOM: i32 = 3;
pub const LIB_USER: i32 = 4;
#[inline]
pub extern "C" fn plan() -> *mut Json {
    if !editor_available() {
        return null_mut();
    }
    return app().doc.get().plan;
}

#[inline]
pub unsafe extern "C" fn floor_data() -> *mut Json {
    return at(
        get(plan(), c"levels".as_ptr().cast_mut()),
        app().level.get(),
    );
}

#[inline]
pub unsafe extern "C" fn level_id() -> *mut i8 {
    return id(floor_data());
}

#[inline]
pub unsafe extern "C" fn living_label() -> *mut Json {
    return get(
        get(plan(), c"livingAreaLabels".as_ptr().cast_mut()),
        level_id(),
    );
}

#[inline]
pub unsafe extern "C" fn here(o: *mut Json) -> bool {
    return is(o, c"levelId".as_ptr().cast_mut(), level_id());
}

#[derive(Clone, Copy)]
struct ViewTransform {
    center: V,
    zoom: f64,
    origin: V,
}

impl ViewTransform {
    // Copy these values on the interface thread before doing coordinate math.
    fn current() -> Self {
        if !editor_available() {
            return Self {
                center: V::default(),
                zoom: 1.0,
                origin: V::default(),
            };
        }
        Self {
            center: app().center.get(),
            zoom: app().zoom.get(),
            origin: v(
                f64::from(app().width.get()) * 0.5,
                f64::from(app().height.get()) * 0.5,
            ),
        }
    }

    fn screen(self, point: V) -> V {
        add(mul(sub(point, self.center), self.zoom), self.origin)
    }

    fn world(self, point: V) -> V {
        add(mul(sub(point, self.origin), 1.0 / self.zoom), self.center)
    }
}

#[inline]
pub extern "C" fn screen(q: V) -> V {
    ViewTransform::current().screen(q)
}

#[inline]
pub extern "C" fn world(q: V) -> V {
    ViewTransform::current().world(q)
}

#[test]
fn off_center_view_round_trips_at_fractional_zoom() {
    let view = ViewTransform {
        center: v(73.0, -92.25),
        zoom: 0.625,
        origin: v(640.5, 399.5),
    };
    let p = v(-10.0, 9.75);
    assert_eq!(dist(view.screen(view.center), view.origin), 0.0);
    assert!(dist(view.world(view.screen(p)), p) < 1e-10);
}

#[inline]
pub extern "C" fn keydown(key: i32) -> bool {
    GetKeyState(key) < 0
}

#[inline]
pub unsafe extern "C" fn redraw() {
    if visiting_specs() {
        return;
    }
    if (app().tiled.get() as i32) != 0 && !app().canvas.get().is_null() && !app().gl.get().is_null()
    {
        InvalidateRect(app().canvas.get(), null_mut::<tagRECT>(), 0);
        InvalidateRect(app().gl.get(), null_mut::<tagRECT>(), 0);
        return;
    }
    let window: *mut c_void = if app().view.get() == PLAN_VIEW {
        app().canvas.get()
    } else {
        app().gl.get()
    };
    if !window.is_null() {
        InvalidateRect(window, null_mut::<tagRECT>(), 0);
    }
}

/// Copy a native identifier into fixed storage. Leave room for a terminator
/// even when a legacy file supplies an overlong key.
pub(crate) fn fixed_text<const N: usize>(value: &std::ffi::CStr) -> [i8; N] {
    let mut out = [0; N];
    copy_label(&mut out, value);
    out
}

#[test]
fn fixed_keys_always_leave_space_for_nul() {
    assert_eq!(fixed_text::<0>(c"abc"), [] as [i8; 0]);
    assert_eq!(fixed_text::<1>(c"abc"), [0]);
    assert_eq!(fixed_text::<4>(c"abcde"), [97, 98, 99, 0]);
    assert_eq!(fixed_text::<4>(c"ab"), [97, 98, 0, 0]);
}

/// True when a list such as "flat|tray" names exactly this value.
pub(crate) fn choice_listed(values: &std::ffi::CStr, name: &std::ffi::CStr) -> bool {
    !name.is_empty()
        && values
            .to_bytes()
            .split(|&c| c == b'|')
            .any(|value| value == name.to_bytes())
}

/// Copy a label, cutting it to fit like a bounded native print.
pub(crate) fn copy_label(out: &mut [i8], s: &std::ffi::CStr) {
    let Some(space) = out.len().checked_sub(1) else {
        return;
    };
    let n = s.count_bytes().min(space);
    for (to, &from) in out.iter_mut().zip(&s.to_bytes()[..n]) {
        *to = from as i8;
    }
    out[n] = 0;
}

/// Borrow a fixed native text buffer, never reading past its last byte. A
/// missing terminator is treated as an empty value.
pub fn fixed_cstr(buffer: &[i8]) -> &std::ffi::CStr {
    // SAFETY: i8 and u8 have identical layout and all bit patterns are valid.
    // This shared view has the length and lifetime of the original slice.
    let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast(), buffer.len()) };
    std::ffi::CStr::from_bytes_until_nul(bytes).unwrap_or(c"")
}

#[derive(Clone, Copy, PartialEq)]
enum WideMode {
    Exact,
    Label,
}

/// Interpret an initialized Windows field up to its first terminator, or
/// the full slice for an explicit span returned by a control.
pub(crate) fn wide_content(s: &[u16]) -> &[u16] {
    &s[..s.iter().position(|&u| u == 0).unwrap_or(s.len())]
}

/// In-place case mapping used by printed and on-screen labels. Windows
/// preserves the unit count. The caller chooses the exact writable range.
pub(crate) fn upper_wide(units: &mut [u16]) {
    if let Ok(count) = u32::try_from(units.len()) {
        if count != 0 {
            // SAFETY: this slice holds exactly count initialized UTF-16 units.
            unsafe { CharUpperBuffW(units.as_mut_ptr(), count) };
        }
    }
}

/// Append complete Windows text, reserving one code unit for the terminator.
/// An invalid or short destination is left unchanged.
pub(crate) fn append_wide(out: &mut [u16], suffix: &str) -> bool {
    let Some(used) = out.iter().position(|&ch| ch == 0) else {
        return false;
    };
    if suffix.contains('\0') || suffix.encode_utf16().count() >= out.len() - used {
        return false;
    }
    for (target, value) in out[used..].iter_mut().zip(suffix.encode_utf16().chain([0])) {
        *target = value;
    }
    true
}

pub fn write_units(out: &mut [u16], text: &[u16]) -> bool {
    let text = wide_content(text);
    if text.len() >= out.len() {
        if let Some(first) = out.first_mut() {
            *first = 0;
        }
        return false;
    }
    out[..text.len()].copy_from_slice(text);
    out[text.len()] = 0;
    true
}

pub(crate) fn same_windows_text(a: &[u16], b: &[u16]) -> bool {
    let (a, b) = (wide_content(a), wide_content(b));
    if a.is_empty() || b.is_empty() {
        return a == b;
    }
    let (Ok(n), Ok(m)) = (i32::try_from(a.len()), i32::try_from(b.len())) else {
        return false;
    };
    // SAFETY: both inputs are read-only and their exact lengths are passed.
    unsafe { CompareStringOrdinal(a.as_ptr().cast_mut(), n, b.as_ptr().cast_mut(), m, 1) == 2 }
}

#[test]
fn wide_edits_reject_partial_appends_and_missing_terminators() {
    let mut value = [0, 0, 0, 0, 0, 0, 17];
    assert!(append_wide(&mut value[..6], "A🏠"));
    assert!(!append_wide(&mut value[..6], "bc!"));
    assert!(!append_wide(&mut value[..3], ""));
    assert!(!append_wide(&mut value[..6], "a\0"));
    assert!(append_wide(&mut value[..6], "bc"));
    assert_eq!(String::from_utf16(wide_content(&value)).unwrap(), "A🏠bc");
    assert_eq!(value[6], 17);
    let mut copy = [19; 5];
    assert!(!write_units(&mut copy, &value));
    assert_eq!(copy[0], 0);
    assert!(write_units(&mut copy, &value[..3]));
    assert!(same_windows_text(&copy, &[97, 0xd83c, 0xdfe0]));
}

/// Read a complete Windows edit buffer without accepting lone surrogates.
pub(crate) fn windows_input(text: &[u16]) -> Option<std::ffi::CString> {
    let end = text.iter().position(|&c| c == 0)?;
    std::ffi::CString::new(String::from_utf16(&text[..end]).ok()?).ok()
}

pub(crate) fn wide_space(ch: u16) -> bool {
    iswctype(ch, 8) != 0
}

#[derive(Clone, Copy)]
pub(crate) enum SearchLocale {
    User,
    Invariant,
}

impl SearchLocale {
    pub(crate) fn contains(self, value: &[u16], query: &[u16]) -> bool {
        let query = wide_content(query);
        if query.is_empty() {
            return true;
        }
        let value = wide_content(value);
        if value.is_empty() {
            return false;
        }
        let (Ok(n), Ok(m)) = (i32::try_from(value.len()), i32::try_from(query.len())) else {
            return false;
        };
        let locale = match self {
            Self::User => null_mut(),
            Self::Invariant => wide_ptr!(""),
        };
        // SAFETY: the locale is either the Windows user default or a
        // static terminated string. Both inputs have exact lengths.
        unsafe {
            FindNLSStringEx(
                locale,
                4194304 | 1,
                value.as_ptr().cast_mut(),
                n,
                query.as_ptr().cast_mut(),
                m,
                null_mut(),
                null_mut(),
                null_mut(),
                0,
            ) >= 0
        }
    }
}

/// Trim the same four ASCII whitespace characters as native text fields.
pub(crate) fn trimmed_name(value: &std::ffi::CStr) -> std::ffi::CString {
    let visible = |b: &u8| !matches!(*b, b' ' | b'\n' | b'\t' | b'\r');
    let bytes = value.to_bytes();
    let start = bytes.iter().position(visible).unwrap_or(bytes.len());
    let end = bytes.iter().rposition(visible).map_or(start, |i| i + 1);
    std::ffi::CString::new(&bytes[start..end]).unwrap_or_default()
}

/// Join native text fields with a byte limit, matching the original
/// byte-oriented formatting even when a UTF-8 sequence crosses the limit.
pub(crate) fn bounded_label(parts: &[&std::ffi::CStr], max_bytes: usize) -> std::ffi::CString {
    let bytes: Vec<_> = parts
        .iter()
        .flat_map(|s| s.to_bytes().iter().copied())
        .take(max_bytes)
        .collect();
    std::ffi::CString::new(bytes).unwrap_or_default()
}

// Keep the byte limits used by older drawings and drop a partial UTF-8
// character at the cut, preserving the separator and suffix that follow it.
pub(crate) fn utf8_prefix(value: &std::ffi::CStr, bytes: usize) -> String {
    let data = value.to_bytes();
    data[..bytes.min(data.len())]
        .utf8_chunks()
        .map(|c| c.valid())
        .collect()
}

/// Decode using Windows' replacement behavior, including for incomplete tails.
pub(crate) fn windows_units(text: &std::ffi::CStr) -> impl Iterator<Item = u16> + '_ {
    text.to_bytes().utf8_chunks().flat_map(|chunk| {
        chunk
            .valid()
            .encode_utf16()
            .chain((!chunk.invalid().is_empty()).then_some(0xfffd))
    })
}

/// Convert text for Windows without borrowing uninitialized output as u16.
/// An editable value must fit in full. A display label may end in an ellipsis.
fn encode_wide<T>(out: &mut [T], text: &std::ffi::CStr, mode: WideMode, store: impl Fn(u16) -> T) {
    if out.is_empty() {
        return;
    }
    let bytes = text.to_bytes();
    let units = || windows_units(text);
    let fits = bytes.len() < out.len() || units().take(out.len()).count() < out.len();
    if !fits && (mode == WideMode::Exact || out.len() == 1) {
        out[0] = store(0);
        return;
    }
    let room = out.len() - if fits { 1 } else { 2 };
    let mut used = 0;
    let mut high = false;
    for unit in units().take(room) {
        out[used] = store(unit);
        used += 1;
        high = (0xd800..=0xdbff).contains(&unit);
    }
    if !fits {
        if high {
            used -= 1;
        }
        out[used] = store(0x2026);
        used += 1;
    }
    out[used] = store(0);
}

pub fn write_wide(out: &mut [u16], text: &std::ffi::CStr) {
    encode_wide(out, text, WideMode::Exact, std::convert::identity)
}

/// Write a label while keeping room for a complete suffix and terminator.
/// Shorten only the base label and never split a UTF-16 surrogate pair.
pub(crate) fn write_suffixed_label(out: &mut [u16], text: &std::ffi::CStr, suffix: &str) -> bool {
    let suffix_len = suffix.encode_utf16().count();
    if out.len() <= suffix_len || suffix.contains('\0') {
        if let Some(first) = out.first_mut() {
            *first = 0;
        }
        return false;
    }
    let capacity = out.len() - suffix_len;
    write_wide_label(&mut out[..capacity], text);
    let used = wide_content(&out[..capacity]).len();
    for (target, value) in out[used..].iter_mut().zip(suffix.encode_utf16().chain([0])) {
        *target = value;
    }
    true
}

pub fn write_wide_label(out: &mut [u16], text: &std::ffi::CStr) {
    encode_wide(out, text, WideMode::Label, std::convert::identity)
}

/// # Safety
/// Input must be null or terminated and readable for the call, disjoint from out.
pub unsafe fn wide_source(out: &mut [u16], s: *const i8) {
    // SAFETY: this borrow of the legacy input ends with the conversion.
    let text = if s.is_null() {
        c""
    } else {
        unsafe { std::ffi::CStr::from_ptr(s) }
    };
    write_wide(out, text);
}

/// # Safety
/// Input must be null or terminated and readable for the call, disjoint from out.
pub(crate) unsafe fn label_source(out: &mut [u16], s: *const i8) {
    // SAFETY: this borrow of the legacy input ends with the conversion.
    let text = if s.is_null() {
        c""
    } else {
        unsafe { std::ffi::CStr::from_ptr(s) }
    };
    write_wide_label(out, text);
}

/// # Safety
/// A non-null output has room for size units, possibly uninitialized. Input
/// must be null or terminated, readable and disjoint from the output.
unsafe fn native_wide(out: *mut u16, size: i32, s: *const i8, mode: WideMode) {
    use std::mem::MaybeUninit;
    if out.is_null() || size <= 0 {
        return;
    }
    // SAFETY: each borrow lasts for this call only. Output is write-only.
    let text = if s.is_null() {
        c""
    } else {
        unsafe { std::ffi::CStr::from_ptr(s) }
    };
    let dst =
        unsafe { std::slice::from_raw_parts_mut(out.cast::<MaybeUninit<u16>>(), size as usize) };
    encode_wide(dst, text, mode, MaybeUninit::new);
}

/// # Safety
/// The non-null buffers must be disjoint. The source is terminated, and
/// the destination must be writable for size units.
pub unsafe extern "C" fn wide(out: *mut u16, size: i32, s: *const i8) {
    // SAFETY: the legacy caller supplies both extents.
    unsafe { native_wide(out, size, s, WideMode::Exact) }
}

/// # Safety
/// The non-null buffers must be disjoint. The source is terminated, and
/// the destination must be writable for size units.
#[no_mangle]
pub unsafe extern "C" fn wide_label(out: *mut u16, size: i32, s: *const i8) {
    // SAFETY: the native caller supplies both extents.
    unsafe { native_wide(out, size, s, WideMode::Label) }
}

#[test]
fn windows_text_clips_only_labels_and_preserves_surrogate_pairs() {
    let text = c"a\u{1f3e0}bc";
    for size in 0..=7 {
        let mut label = [0x5555; 8];
        let mut path = label;
        write_wide_label(&mut label[..size], text);
        write_wide(&mut path[..size], text);
        assert_eq!((label[size], path[size]), (0x5555, 0x5555));
        if size == 0 {
            continue;
        }
        let shown = |s: &[u16]| {
            let end = s.iter().position(|&c| c == 0).unwrap();
            String::from_utf16(&s[..end]).unwrap()
        };
        assert_eq!(shown(&path), if size >= 6 { "a\u{1f3e0}bc" } else { "" });
        let expected = [
            "",
            "",
            "\u{2026}",
            "a\u{2026}",
            "a\u{2026}",
            "a\u{1f3e0}\u{2026}",
            "a\u{1f3e0}bc",
            "a\u{1f3e0}bc",
        ];
        assert_eq!(shown(&label), expected[size]);
    }
    assert_eq!(fixed_cstr(&[97, 98]), c"");
    assert_eq!(fixed_cstr(&[97, 0, 98]), c"a");
}

#[repr(C)]
#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
pub struct TabOrder {
    pub n: i32,
    pub order: [i32; 32],
    pub recent: [i32; 32],
}
pub const PATH_CHARS: i32 = 32768;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct PlanImportReport {
    pub version: u32,
    pub skipped: i32,
    pub fitted: i32,
    pub rebuilt_roofs: i32,
    pub rebuilt_stairs: i32,
    pub passages: i32,
    pub walls: i32,
    pub custom_types: i32,
    pub unknown_types: i32,
    pub cabinets: i32,
    pub fixtures: i32,
    pub electrical: i32,
    pub unresolved: i32,
    pub rooms: i32,
    pub flights: i32,
    pub landings: i32,
    pub omitted: [i32; 24],
    pub blocked: i32,
    pub shifted: bool,
    pub molding_varies: bool,
    pub product: [u16; 128],
    pub build: [u16; 64],
    pub error: *mut u16,
}
pub type PixelRows = unsafe extern "C" fn(*mut c_void, i32, i32) -> *mut u8;
#[inline]
pub extern "C" fn image_strip(w: i32, h: i32) -> i32 {
    if w <= 0 || h <= 0 {
        return 0;
    }
    (2_097_152 / w).min(h)
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct FileOutput {
    pub target: *mut u16,
    pub temp: *mut u16,
    pub stream: *mut c_void,
}
pub const SAVE_ERROR: i32 = 0;
pub const SAVE_COMPLETE: i32 = 1;
pub const SAVE_NO_ARCHIVE: i32 = 2;
pub const SAVE_ARCHIVE_FULL: i32 = 3;
pub type PlanSave = i32;
pub const MIN_DESKTOP_WIDTH: i32 = 990;
pub const MIN_DESKTOP_HEIGHT: i32 = 580;
pub const MAX_WALL_TYPES: i32 = 256;
pub const MAX_LAYER_SETS: i32 = 999;
pub const NIL: i32 = 0;
pub const J_BOOL: i32 = 1;
pub const NUMBER: i32 = 2;
pub const STRING: i32 = 3;
pub const ARRAY: i32 = 4;
pub const OBJECT: i32 = 5;
pub type Kind = i32;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Json {
    pub key: *mut i8,
    pub value: *mut i8,
    pub number: f64,
    pub kind: i32,
    pub n: i32,
    pub cap: i32,
    pub child: *mut *mut Json,
}
// Null nodes represent optional plan fields. Children borrow their parent's
// storage until the field is removed or the owning tree is dropped.
#[inline]
pub unsafe fn count(j: *mut Json) -> i32 {
    if j.is_null() {
        0
    } else {
        (*j).n
    }
}

/// # Safety
/// A non-null tree must be readable. The returned child belongs to the
/// tree and is invalidated by any edit that removes or replaces it.
#[inline]
pub unsafe fn at(j: *mut Json, index: i32) -> *mut Json {
    unsafe { PlanRef::from_raw(j) }
        .at(index)
        .as_ptr()
        .cast_mut()
}

#[inline]
pub unsafe fn str(j: *mut Json) -> *mut i8 {
    if !j.is_null() && (*j).kind == STRING {
        (*j).value
    } else {
        c"".as_ptr().cast_mut()
    }
}

#[inline]
pub unsafe fn option(o: *mut Json, key: *mut i8, fallback: bool) -> bool {
    let value = get(o, key);
    if value.is_null() || (*value).kind != J_BOOL {
        fallback
    } else {
        (*value).number != 0.0
    }
}

#[inline]
pub unsafe fn num(j: *mut Json, key: *mut i8) -> f64 {
    number(j, key, 0.0)
}

#[inline]
pub unsafe fn flag(j: *mut Json, key: *mut i8) -> bool {
    option(j, key, false)
}

#[inline]
pub unsafe fn text(j: *mut Json, key: *mut i8) -> *mut i8 {
    str(get(j, key))
}

#[inline]
pub unsafe fn id(j: *mut Json) -> *mut i8 {
    text(j, c"id".as_ptr().cast_mut())
}

#[inline]
pub unsafe fn is(j: *mut Json, key: *mut i8, value: *mut i8) -> bool {
    strcmp(text(j, key), value) == 0
}

#[inline]
pub fn clamp(x: f64, low: f64, high: f64) -> f64 {
    x.max(low).min(high)
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct V {
    pub x: f64,
    pub y: f64,
}
#[inline]
pub fn v(x: f64, y: f64) -> V {
    V { x, y }
}
impl PlanRef<'_> {
    pub(crate) fn xy(self) -> V {
        v(self.num(c"x"), self.num(c"y"))
    }

    pub(crate) fn point(self, name: &std::ffi::CStr) -> V {
        self.field(name).xy()
    }

    pub(crate) fn direction(self) -> V {
        sub(self.point(c"b"), self.point(c"a"))
    }

    pub(crate) fn along(self, distance: f64) -> V {
        add(self.point(c"a"), mul(unit(self.direction()), distance))
    }
}

#[inline]
pub unsafe fn xy(j: *mut Json) -> V {
    PlanRef::from_raw(j).xy()
}
#[inline]
pub unsafe fn pt(j: *mut Json, key: *mut i8) -> V {
    xy(get(j, key))
}
#[inline]
pub fn add(a: V, b: V) -> V {
    v(a.x + b.x, a.y + b.y)
}
#[inline]
pub fn sub(a: V, b: V) -> V {
    v(a.x - b.x, a.y - b.y)
}
#[inline]
pub fn mul(a: V, t: f64) -> V {
    v(a.x * t, a.y * t)
}
#[inline]
pub fn dot(a: V, b: V) -> f64 {
    a.x * b.x + a.y * b.y
}
#[inline]
pub fn cross(a: V, b: V) -> f64 {
    a.x * b.y - a.y * b.x
}
#[inline]
pub fn perp(a: V) -> V {
    v(-a.y, a.x)
}
#[inline]
pub fn length(a: V) -> f64 {
    a.x.hypot(a.y)
}
#[inline]
pub fn dist(a: V, b: V) -> f64 {
    length(sub(a, b))
}
#[inline]
pub fn unit(a: V) -> V {
    let d = length(a);
    if d > 1e-9 {
        mul(a, 1.0 / d)
    } else {
        v(1.0, 0.0)
    }
}
#[inline]
pub fn rotate(a: V, r: f64) -> V {
    let (sin, cos) = r.sin_cos();
    v(a.x * cos - a.y * sin, a.x * sin + a.y * cos)
}

#[inline]
pub unsafe extern "C" fn vec(w: *mut Json) -> V {
    PlanRef::from_raw(w).direction()
}

#[inline]
pub unsafe extern "C" fn along(w: *mut Json, s: f64) -> V {
    PlanRef::from_raw(w).along(s)
}

/// Keep the existing sort order for ties, signed zero and unordered values.
pub(crate) fn compare_measure(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}

/// Windows case comparison used by the original schedules and pickers.
pub(crate) fn compare_names(a: &std::ffi::CStr, b: &std::ffi::CStr) -> std::cmp::Ordering {
    // SAFETY: both strings are terminated and the CRT only reads them.
    unsafe { _stricmp(a.as_ptr().cast_mut(), b.as_ptr().cast_mut()) }.cmp(&0)
}

impl PlanEdit<'_> {
    /// Reorder a schedule or keyed report without exposing its child slots.
    pub(crate) fn sort_rows(
        &mut self,
        compare: impl Fn(PlanRef<'_>, PlanRef<'_>) -> std::cmp::Ordering,
    ) {
        self.sort_rows_from(0, compare);
    }

    /// Sort just the new rows when a schedule is built one floor at a time.
    pub(crate) fn sort_rows_from(
        &mut self,
        start: i32,
        compare: impl Fn(PlanRef<'_>, PlanRef<'_>) -> std::cmp::Ordering,
    ) {
        let start = start.max(0);
        let count = self.view().count();
        if !matches!(self.view().kind(), ARRAY | OBJECT) || count < 2 || start >= count {
            return;
        }
        // SAFETY: the exclusive edit keeps the array live. Each comparison
        // borrows two children only until the sorter resumes moving slots.
        unsafe {
            let slots = std::slice::from_raw_parts_mut((*self.as_mut_ptr()).child, count as usize);
            crt_sort(&mut slots[start as usize..], |&a, &b| {
                compare(PlanRef::from_raw(a), PlanRef::from_raw(b))
            });
        }
    }

    pub(crate) fn set_xy(&mut self, p: V) {
        self.set_number(c"x", p.x);
        self.set_number(c"y", p.y);
    }

    pub(crate) fn set_point(&mut self, key: &std::ffi::CStr, p: V) {
        if self.view().field(key).kind() != OBJECT {
            self.replace_object(key);
        }
        self.field(key).set_xy(p);
    }
}

#[inline]
pub unsafe extern "C" fn setxy(j: *mut Json, p: V) {
    PlanEdit::from_raw(j).set_xy(p);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct CadPath {
    pub p: *mut V,
    pub n: i32,
    pub closed: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Range1 {
    pub lo: f64,
    pub hi: f64,
}
pub const SHAPE_UNION: i32 = 0;
pub const SHAPE_DIFFERENCE: i32 = 1;
pub const SHAPE_INTERSECTION: i32 = 2;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Bounds {
    pub lo: V,
    pub hi: V,
    pub valid: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Room {
    pub p: *mut V,
    pub label: V,
    pub n: i32,
    pub area: f64,
    pub tag: *mut Json,
    pub edges: *mut i32,
    pub standard_area: f64,
    pub bounds: Bounds,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Stretch {
    pub a: V,
    pub b: V,
    pub wall: *mut Json,
    pub left: i32,
    pub right: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Faces {
    pub room: *mut Room,
    pub n: i32,
    pub edge: *mut Stretch,
    pub edges: i32,
    pub limited: bool,
    pub living_ready: bool,
    pub living_valid: bool,
    pub living_spot: V,
}
pub const WALL_UPPER: i32 = 0;
pub const WALL_LOWER: i32 = 1;
pub const WALL_CAP: i32 = 2;
pub const WALL_FOOTING: i32 = 3;
pub type WallSection = i32;
pub type LayerMeasure = unsafe extern "C" fn(*mut c_void, *mut Json, i32, f64);
pub type StripVisitor = unsafe extern "C" fn(*mut c_void, *mut V, *mut Json, bool);
pub const FEET: i32 = 0;
pub const INCHES: i32 = 1;
pub const MM: i32 = 2;
pub const CM: i32 = 3;
pub const METERS: i32 = 4;
pub type Units = i32;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct HistoryFields {
    pub fields: *mut *mut HistoryField,
    pub n: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Snapshot {
    pub json: *mut i8,
    pub revision: u64,
    pub label: [i8; 128],
    pub time_label: [i8; 12],
    pub data: HistoryFields,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Document {
    pub plan: *mut Json,
    pub schedule_cache: *mut Json,
    pub history: [Snapshot; 101],
    pub display: HistoryFields,
    pub current: i32,
    pub last: i32,
    pub max_undos: i32,
    pub bytes: usize,
    pub revision: u64,
    pub saved: u64,
    pub roof_stamp: u64,
    pub shadow_stamp: u64,
    pub room_stamp: u64,
    pub instance: u32,
    pub terrain_cache: *mut TerrainCache,
    pub edit_error: *mut u16,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct FreeWallInterval {
    pub start: f64,
    pub end: f64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Leaf {
    pub a: V,
    pub b: V,
    pub closed: V,
    pub low: f64,
    pub high: f64,
    pub sweep: f64,
    pub glass: bool,
}
pub const MAX_LITE_LINES: i32 = 192;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct LiteLine {
    pub a: V,
    pub b: V,
}
pub const ROOF_EDGES: i32 = 512;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RoofEdge {
    pub a: V,
    pub b: V,
    pub wall: *mut Json,
    pub base: f64,
    pub pitch: f64,
    pub overhang: f64,
    pub change: f64,
    pub upper: f64,
    pub next: i32,
    pub fixed: bool,
    pub abut: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct RoofFace {
    pub normal: V,
    pub pitch: f64,
    pub offset: f64,
    pub start: f64,
    pub edge: i32,
    pub stage: i32,
}
pub type RoofSweep = unsafe extern "C" fn(*mut c_void, RoofFace, *mut V, i32) -> bool;
pub const EDGE_EAVE: i32 = 0;
pub const EDGE_RAKE: i32 = 1;
pub const EDGE_TOP: i32 = 2;
pub const EDGE_RIDGE: i32 = 3;
pub const EDGE_HIP: i32 = 4;
pub const EDGE_VALLEY: i32 = 5;
pub const EDGE_BREAK: i32 = 6;
pub const EDGE_WALL: i32 = 7;
pub const EDGE_KINDS: i32 = 8;
pub type RoofLineKind = i32;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RoofLine {
    pub a: V,
    pub b: V,
    pub out: V,
    pub ma: V,
    pub mb: V,
    pub ha: f64,
    pub hb: f64,
    pub span: f64,
    pub overhang: f64,
    pub plane: *mut Json,
    pub other: *mut Json,
    pub wall: *mut Json,
    pub kind: i32,
    pub gutter: bool,
    pub down_a: bool,
    pub down_b: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RailRun {
    pub a: V,
    pub b: V,
    pub za: f64,
    pub zb: f64,
    pub height: f64,
    pub step: f64,
    pub owner: *mut Json,
    pub style: *mut i8,
    pub start: bool,
    pub end: bool,
    pub wall: bool,
    pub guard: bool,
    pub posts: i32,
    pub pickets: i32,
    pub follows: bool,
    pub lower_a: f64,
    pub lower_b: f64,
    pub columns: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RailList {
    pub runs: *mut RailRun,
    pub n: i32,
    pub cap: i32,
}
pub const DK_PLANK: i32 = 0;
pub const DK_BORDER: i32 = 1;
pub const DK_JOINT: i32 = 2;
pub const DK_RIM: i32 = 3;
pub const DK_LEDGER: i32 = 4;
pub const DK_JOIST: i32 = 5;
pub const DK_BEAM: i32 = 6;
pub const DK_POST: i32 = 7;
pub const DK_FOOT: i32 = 8;
pub const DK_SKIRT: i32 = 9;
pub const DK_STEP: i32 = 10;
pub const DK_STRINGER: i32 = 11;
pub const DK_PAD: i32 = 12;
pub const DK_COLUMN: i32 = 13;
pub const DK_LINTEL: i32 = 14;
pub const DK_GATE: i32 = 15;
pub const DK_STEP_BLOCK: i32 = 16;
pub const DK_KINDS: i32 = 17;
pub type DeckKind = i32;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct DeckPart {
    pub q: [V; 4],
    pub z: f64,
    pub depth: f64,
    pub length: f64,
    pub slope: f64,
    pub type_: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Deck {
    pub owner: *mut Json,
    pub cfg: *mut Json,
    pub level: *mut Json,
    pub material: *mut i8,
    pub surface_slot: *mut i8,
    pub joist_size: *mut i8,
    pub beam_size: *mut i8,
    pub outline: *mut V,
    pub u: V,
    pub v: V,
    pub n: i32,
    pub slab: bool,
    pub porch: bool,
    pub patio: bool,
    pub limited: bool,
    pub grade: f64,
    pub top: f64,
    pub thickness: f64,
    pub plank_length: f64,
    pub joist_top: f64,
    pub joist_depth: f64,
    pub beam_top: f64,
    pub beam_depth: f64,
    pub post_width: f64,
    pub auto_angle: f64,
    pub plies: i32,
    pub counts: [i32; 17],
    pub lengths: [f64; 17],
    pub parts: *mut DeckPart,
    pub used: i32,
    pub cap: i32,
    pub rails: RailList,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Library {
    pub data: *mut Json,
    pub models: *mut u8,
    pub bytes: usize,
    pub stock: *mut u8,
    pub stock_bytes: usize,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}
#[inline]
pub fn plus(a: V3, b: V3) -> V3 {
    V3 {
        x: a.x + b.x,
        y: a.y + b.y,
        z: a.z + b.z,
    }
}
#[inline]
pub fn times(a: V3, b: f64) -> V3 {
    V3 {
        x: a.x * b,
        y: a.y * b,
        z: a.z * b,
    }
}
#[inline]
pub fn dot3(a: V3, b: V3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}
#[inline]
pub fn normal3(a: V3, b: V3) -> V3 {
    V3 {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}
#[inline]
pub fn normalized(a: V3) -> V3 {
    let d = dot3(a, a).sqrt();
    if d > 1e-12 {
        times(a, 1.0 / d)
    } else {
        V3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct MaterialMap {
    pub def: *mut Json,
    pub rough: f64,
    pub metal: f64,
    pub opacity: f64,
    pub transmission: f64,
    pub glow: f64,
    pub bump: f64,
    pub angle: f64,
    pub color: u32,
    pub light: u32,
    pub tint: u32,
    pub tile: V,
    pub offset: V,
    pub pixels: *mut u32,
    pub relief: *mut u8,
    pub width: i32,
    pub height: i32,
    pub texture: u32,
    pub prepared: bool,
    pub flame: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct FinishRef {
    pub owner: *mut Json,
    pub level: *mut Json,
    pub slot: [i8; 128],
    pub map: i32,
    pub room: i32,
    pub rgb: u32,
    pub used: bool,
    pub molding: i32,
}
impl Default for FinishRef {
    fn default() -> Self {
        Self {
            owner: null_mut(),
            level: null_mut(),
            slot: [0; 128],
            map: 0,
            room: 0,
            rgb: 0,
            used: false,
            molding: 0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct MaterialBook {
    pub maps: *mut MaterialMap,
    pub refs: *mut FinishRef,
    pub n: i32,
    pub cap: i32,
    pub count: i32,
    pub capacity: i32,
    pub bytes: usize,
    pub limited: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Chimney {
    pub owner: *mut Json,
    pub q: [V; 16],
    pub center: V,
    pub base: f64,
    pub top: f64,
    pub roof: f64,
    pub radius: f64,
    pub ceiling: f64,
    pub n: i32,
    pub pipe: bool,
    pub exterior: bool,
    pub short_pipe: bool,
}
/// The scene and its C callers use a nullable function pointer.
#[repr(transparent)]
#[derive(Clone, Copy, Default)]
pub struct Triangle(Option<unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>);

impl Triangle {
    pub const fn new(draw: unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)) -> Self {
        Self(Some(draw))
    }

    pub fn is_null(self) -> bool {
        self.0.is_none()
    }

    /// # Safety
    /// The context must belong to this callback and stay valid until it returns.
    pub unsafe fn emit(self, user: *mut c_void, a: V3, b: V3, c: V3, color: u32) {
        if let Some(draw) = self.0 {
            unsafe { draw(user, a, b, c, color) }
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Scene {
    pub lib: Library,
    pub plan: *mut Json,
    pub triangle: Triangle,
    pub user: *mut c_void,
    pub framing: bool,
    pub ceilings: bool,
    pub only_level: *mut i8,
    pub omit_roofs: bool,
    pub glass: Triangle,
    pub book: *mut MaterialBook,
    pub level: *mut Json,
    pub faces: *mut Faces,
    pub room: i32,
    pub proxy: *mut Json,
    pub stacks: *mut Chimney,
    pub nstacks: i32,
    pub ground: *mut TerrainField,
    pub camera: V,
    pub camera_known: bool,
    pub turning_plants: bool,
    pub hide_facing: bool,
    pub cut_floor: *mut i8,
    pub cut_index: i32,
    pub section_solid: bool,
    pub skip_terrain: bool,
    pub opening_hosts: *mut Json,
    pub drawing_member: *mut *mut Timber,
    pub molding: i32,
    pub xray: bool,
    pub cut_only: Triangle,
    pub part: Option<unsafe extern "C" fn(*mut c_void, *mut Json, *mut Json, *mut i8)>,
    pub top_level: *mut Json,
    pub neighbor_walls: *mut Json,
}
#[inline]
pub unsafe extern "C" fn scene_part(s: *mut Scene, owner: *mut Json, layer: *mut i8) {
    if let Some(part) = (*s).part {
        part((*s).user, (*s).level, owner, layer);
    }
}

// Mulberry32 uses arithmetic modulo 2^32 in every build profile.
#[inline]
pub fn mulberry_next(state: &mut u32) -> f64 {
    *state = state.wrapping_add(0x6d2b79f5);
    let mut x = *state;
    x = (x ^ (x >> 15)).wrapping_mul(x | 1);
    x ^= x.wrapping_add((x ^ (x >> 7)).wrapping_mul(x | 61));
    f64::from(x ^ (x >> 14)) / 4294967296.0
}

#[test]
fn seeded_patterns_wrap_consistently() {
    let mut seed = 0u32;
    for expected in [1144304738u32, 1416247, 958946056, 627933444] {
        assert_eq!(mulberry_next(&mut seed) * 4294967296.0, f64::from(expected));
    }
}

pub const FRAME_WALL: i32 = 1;
pub const FRAME_FLOOR: i32 = 2;
pub const FRAME_CEILING: i32 = 4;
pub const FRAME_ROOF: i32 = 8;
pub const FRAME_OTHER: i32 = 16;
pub const FRAME_EVERY: i32 = 31;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Lumber {
    pub size: *mut i8,
    pub depth: f64,
    pub width: f64,
    pub floor_span: f64,
    pub ceiling_span: f64,
    pub nominal: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Timber {
    pub a: V3,
    pub b: V3,
    pub axis: V3,
    pub width: f64,
    pub depth: f64,
    pub precut: f64,
    pub span: f64,
    pub level: *mut Json,
    pub parent: *mut Json,
    pub source: *mut Json,
    pub role: *mut i8,
    pub size: *mut i8,
    pub chord: *mut i8,
    pub label: [i8; 80],
    pub group: i32,
    pub plies: i32,
    pub plumb: bool,
}

impl Default for Timber {
    fn default() -> Self {
        Self {
            a: V3::default(),
            b: V3::default(),
            axis: V3::default(),
            width: 0.0,
            depth: 0.0,
            precut: 0.0,
            span: 0.0,
            level: null_mut(),
            parent: null_mut(),
            source: null_mut(),
            role: null_mut(),
            size: null_mut(),
            chord: null_mut(),
            label: [0; 80],
            group: 0,
            plies: 0,
            plumb: false,
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct FrameNote {
    pub pos: V,
    pub u: V,
    pub length: f64,
    pub level: *mut Json,
    pub parent: *mut Json,
    pub group: i32,
    pub label: [i8; 96],
    pub region: *mut V,
    pub points: i32,
}
impl Default for FrameNote {
    fn default() -> Self {
        Self {
            pos: V::default(),
            u: V::default(),
            length: 0.,
            level: null_mut(),
            parent: null_mut(),
            group: 0,
            label: [0; 96],
            region: null_mut(),
            points: 0,
        }
    }
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct HouseFramePart0 {
    pub sheathing: f64,
    pub subfloor: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct HouseFrame {
    pub items: *mut Timber,
    pub n: i32,
    pub cap: i32,
    pub notes: *mut FrameNote,
    pub count: i32,
    pub capacity: i32,
    pub note_points: i32,
    pub sheathing: f64,
    pub subfloor: f64,
    pub areas: [HouseFramePart0; 256],
    pub limited: bool,
}
pub type FrameEdge = unsafe extern "C" fn(*mut c_void, V, V);
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Rise {
    pub wall: *mut Json,
    pub a: f64,
    pub b: f64,
    pub start: f64,
    pub end: f64,
    pub rule: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Profiles {
    pub items: *mut Rise,
    pub n: i32,
    pub capacity: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RoomMeasure {
    pub floor: f64,
    pub ceiling: f64,
    pub board: f64,
    pub beams: f64,
    pub crown: f64,
    pub peak: f64,
}
pub type VentBuilder = unsafe extern "C" fn(*mut c_void, V, V, V, f64, f64);
#[repr(C)]
#[derive(Copy, Clone)]
pub struct WallFinishSpan {
    pub from: f64,
    pub to: f64,
    pub start: f64,
    pub stop: f64,
    pub edge: i32,
    pub room: i32,
    pub left: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Tread {
    pub points: *mut V,
    pub count: i32,
    pub top: f64,
    pub step: f64,
    pub ramp: bool,
    pub landing: bool,
    pub front: [V; 2],
    pub back: [V; 2],
    pub start: f64,
    pub end: f64,
    pub index: i32,
    pub flight: i32,
    pub first_step: bool,
    pub last_step: bool,
    pub last: bool,
}
pub type TreadVisitor = unsafe extern "C" fn(*mut c_void, *mut Tread);
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct StairLayout {
    pub box_: Bounds,
    pub local: Bounds,
    pub base: f64,
    pub rise: f64,
    pub landing_area: f64,
    pub ramp_area: f64,
    pub flights: [i32; 2],
    pub risers: i32,
    pub treads: i32,
    pub label: V,
    pub bottom: [V; 2],
    pub top: [V; 2],
    pub break_a: V,
    pub break_b: V,
    pub upper: *mut Json,
    pub bottom_landing: *mut Json,
    pub top_landing: *mut Json,
    pub tread: f64,
    pub riser: f64,
    pub floor: f64,
    pub floor_height: f64,
    pub run_lock: f64,
    pub path: f64,
    pub break_at: f64,
    pub break_index: i32,
    pub break_flight: i32,
    pub down: bool,
    pub reaches_above: bool,
    pub has_break: bool,
    pub high_riser: bool,
    pub short_tread: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct TerrainField {
    pub box_: Bounds,
    pub nx: i32,
    pub ny: i32,
    pub dx: f64,
    pub dy: f64,
    pub datum: f64,
    pub grade: f64,
    pub low: f64,
    pub high: f64,
    pub z: *mut f64,
    pub rings: *mut Json,
    pub reference: V,
    pub refs: i32,
    pub perimeter: *mut Json,
    /// Opaque caches owned by this field. Released together by terrain_free.
    pub contours: *mut c_void,
    pub bands: *mut c_void,
    pub band_samples: i32,
}
pub type GroundTriangle = unsafe extern "C" fn(*mut c_void, V, V, V);
pub type Contour = unsafe extern "C" fn(*mut c_void, V, V, f64, bool);
pub type ContourPath = unsafe extern "C" fn(*mut c_void, *const V, i32, f64, bool);
pub const IMPORT_PATH: i32 = 0;
pub const IMPORT_CIRCLE: i32 = 1;
pub const IMPORT_ARC: i32 = 2;
pub const IMPORT_LABEL: i32 = 3;
pub const IMPORT_POINT: i32 = 4;
pub type ImportKind = i32;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct ImportElement {
    pub kind: i32,
    pub source: *mut Json,
    pub owner: *mut Json,
    pub layer: *mut i8,
    pub mapped: *mut i8,
    pub dash: *mut i8,
    pub color: u32,
    pub weight: f64,
    pub anchor: V,
    pub points: *mut V,
    pub n: i32,
    pub fill: bool,
    pub hatch: bool,
    pub closed: bool,
    pub radius: f64,
    pub angle: f64,
    pub sweep: f64,
    pub spacing: f64,
    pub height: f64,
}
pub type ImportVisitor = unsafe extern "C" fn(*mut c_void, *mut ImportElement) -> bool;
pub const IMPORT_DRAW_LIMIT: i32 = 40000;
pub const IMPORT_SNAP_LIMIT: i32 = 20000;
pub const IMPORT_LAYER_LIMIT: i32 = 4096;
pub const CAD_MAP_PLACED: i32 = 0;
pub const CAD_MAP_NEW: i32 = 1;
pub const CAD_MAP_WALLS: i32 = 2;
pub type CadLayerMode = i32;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DxfVertex {
    pub pos: V,
    pub z: f64,
    pub bulge: f64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct DxfItem {
    pub kind: i32,
    pub layer: i32,
    pub weight: i32,
    pub rgb: u32,
    pub dash: *mut i8,
    pub v: *mut DxfVertex,
    pub n: i32,
    pub anchor: V,
    pub radius: f64,
    pub angle: f64,
    pub sweep: f64,
    pub spacing: f64,
    pub height: f64,
    pub z: f64,
    pub label: *mut i8,
    pub align: i32,
    pub baseline: i32,
    pub closed: bool,
    pub fill: bool,
    pub hatch: bool,
    pub ellipse: bool,
    pub skip: bool,
    pub mesh: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct DxfFile {
    pub layers: *mut Json,
    pub items: *mut DxfItem,
    pub count: i32,
    pub capacity: i32,
    pub units: i32,
    pub measurement: i32,
    pub skipped: i32,
    pub points: usize,
    pub text_bytes: usize,
    pub extent: Bounds,
    pub version: [i8; 48],
}
/// A pointer-sized entry in the editor's read-only tables.
#[repr(transparent)]
#[derive(Copy, Clone)]
pub struct StaticText(*const i8);

// SAFETY: the private pointer only ever refers to immutable static C text.
unsafe impl Sync for StaticText {}

impl StaticText {
    pub(crate) const fn new(value: &'static core::ffi::CStr) -> Self {
        Self(value.as_ptr())
    }

    pub fn text(self) -> &'static core::ffi::CStr {
        // SAFETY: new stores a complete, terminated string with static lifetime.
        unsafe { core::ffi::CStr::from_ptr(self.0) }
    }

    /// For legacy input parameters declared as char*. The text is read-only.
    pub(crate) const fn as_ptr(self) -> *mut i8 {
        self.0.cast_mut()
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct DxfUnit {
    pub id: StaticText,
    pub code: i32,
    pub scale: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct WallTrace {
    pub a: V,
    pub b: V,
    pub thickness: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct TraceOptions {
    pub pairs: bool,
    pub thickness: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub join: f64,
    pub shortest: f64,
    pub gap: f64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct ModelBounds {
    pub lo: V3,
    pub hi: V3,
    pub triangles: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct PlanWindow {
    pub faces: Faces,
    pub colors: PlanPalette,
    pub center: V,
    pub zoom: f64,
    pub level: i32,
    pub width: i32,
    pub height: i32,
    pub printing: bool,
    pub ghost: bool,
    pub above: bool,
    pub monochrome: bool,
    pub active: *mut Json,
    pub value: *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct ImageLayout {
    pub width: i32,
    pub height: i32,
    pub level: i32,
    pub logical_width: i32,
    pub logical_height: i32,
    pub center: V,
    pub zoom: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct PaperSize {
    pub id: StaticText,
    pub w: f64,
    pub h: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct DrawingScale {
    pub name: StaticText,
    pub divisor: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct PaperFrame {
    pub w: f64,
    pub h: f64,
    pub m: f64,
    pub right: f64,
    pub bottom: f64,
    pub pad: f64,
}
pub const PRINT_COLOR: i32 = 0;
pub const PRINT_GRAY: i32 = 1;
pub const PRINT_BW: i32 = 2;
pub type PrintColor = i32;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct SheetStyle {
    pub color: i32,
    pub fine: bool,
}
pub type XrVersion = u64;
pub type XrStructureType = i32;
pub type XrInstanceCreateFlags = u64;
pub type XrFormFactor = i32;
pub type XrSessionCreateFlags = u64;
pub type XrSystemId = u64;
pub type XrReferenceSpaceType = i32;
pub type XrAction = *mut c_void;
pub type XrPath = u64;
pub type XrSpaceLocationFlags = u64;
pub type XrSwapchainCreateFlags = u64;
pub type XrSwapchainUsageFlags = u64;
pub type XrDuration = i64;
pub type XrViewConfigurationType = i32;
pub type XrTime = i64;
pub type XrBool32 = u32;
pub type XrCompositionLayerFlags = u64;
pub type XrSpace = *mut c_void;
pub type XrEnvironmentBlendMode = i32;
pub type XrViewStateFlags = u64;
pub type XrActionType = i32;
pub type XrActionSet = *mut c_void;
pub type XrSwapchain = *mut c_void;
pub type XrSession = *mut c_void;
pub type XrSessionState = i32;
pub type XrLoaderInterfaceStructs = i32;
pub type XrResult = i32;
pub type XrInstance = *mut c_void;
pub type PFN_xrVoidFunction = *mut c_void;
pub type PFN_xrGetInstanceProcAddr = *mut c_void;
pub const XR_TYPE_INSTANCE_CREATE_INFO: i32 = 3;
pub const XR_TYPE_SYSTEM_GET_INFO: i32 = 4;
pub const XR_TYPE_VIEW_LOCATE_INFO: i32 = 6;
pub const XR_TYPE_VIEW: i32 = 7;
pub const XR_TYPE_SESSION_CREATE_INFO: i32 = 8;
pub const XR_TYPE_SWAPCHAIN_CREATE_INFO: i32 = 9;
pub const XR_TYPE_SESSION_BEGIN_INFO: i32 = 10;
pub const XR_TYPE_VIEW_STATE: i32 = 11;
pub const XR_TYPE_FRAME_END_INFO: i32 = 12;
pub const XR_TYPE_EVENT_DATA_BUFFER: i32 = 16;
pub const XR_TYPE_EVENT_DATA_INSTANCE_LOSS_PENDING: i32 = 17;
pub const XR_TYPE_EVENT_DATA_SESSION_STATE_CHANGED: i32 = 18;
pub const XR_TYPE_ACTION_STATE_BOOLEAN: i32 = 23;
pub const XR_TYPE_ACTION_STATE_POSE: i32 = 27;
pub const XR_TYPE_ACTION_SET_CREATE_INFO: i32 = 28;
pub const XR_TYPE_ACTION_CREATE_INFO: i32 = 29;
pub const XR_TYPE_FRAME_WAIT_INFO: i32 = 33;
pub const XR_TYPE_COMPOSITION_LAYER_PROJECTION: i32 = 35;
pub const XR_TYPE_REFERENCE_SPACE_CREATE_INFO: i32 = 37;
pub const XR_TYPE_ACTION_SPACE_CREATE_INFO: i32 = 38;
pub const XR_TYPE_VIEW_CONFIGURATION_VIEW: i32 = 41;
pub const XR_TYPE_SPACE_LOCATION: i32 = 42;
pub const XR_TYPE_FRAME_STATE: i32 = 44;
pub const XR_TYPE_FRAME_BEGIN_INFO: i32 = 46;
pub const XR_TYPE_COMPOSITION_LAYER_PROJECTION_VIEW: i32 = 48;
pub const XR_TYPE_INTERACTION_PROFILE_SUGGESTED_BINDING: i32 = 51;
pub const XR_TYPE_SWAPCHAIN_IMAGE_ACQUIRE_INFO: i32 = 55;
pub const XR_TYPE_SWAPCHAIN_IMAGE_WAIT_INFO: i32 = 56;
pub const XR_TYPE_SWAPCHAIN_IMAGE_RELEASE_INFO: i32 = 57;
pub const XR_TYPE_ACTION_STATE_GET_INFO: i32 = 58;
pub const XR_TYPE_SESSION_ACTION_SETS_ATTACH_INFO: i32 = 60;
pub const XR_TYPE_ACTIONS_SYNC_INFO: i32 = 61;
pub const XR_TYPE_GRAPHICS_BINDING_OPENGL_WIN32_KHR: i32 = 1000023000;
pub const XR_TYPE_SWAPCHAIN_IMAGE_OPENGL_KHR: i32 = 1000023004;
pub const XR_TYPE_GRAPHICS_REQUIREMENTS_OPENGL_KHR: i32 = 1000023005;
pub const XR_EVENT_UNAVAILABLE: i32 = 4;
pub const XR_SESSION_NOT_FOCUSED: i32 = 8;
pub const XR_FORM_FACTOR_HEAD_MOUNTED_DISPLAY: i32 = 1;
pub const XR_ENVIRONMENT_BLEND_MODE_OPAQUE: i32 = 1;
pub const XR_VIEW_CONFIGURATION_TYPE_PRIMARY_STEREO: i32 = 2;
pub const XR_REFERENCE_SPACE_TYPE_LOCAL: i32 = 2;
pub const XR_REFERENCE_SPACE_TYPE_STAGE: i32 = 3;
pub const XR_ACTION_TYPE_BOOLEAN_INPUT: i32 = 1;
pub const XR_ACTION_TYPE_POSE_INPUT: i32 = 4;
pub const XR_SESSION_STATE_UNKNOWN: i32 = 0;
pub const XR_SESSION_STATE_IDLE: i32 = 1;
pub const XR_SESSION_STATE_READY: i32 = 2;
pub const XR_SESSION_STATE_SYNCHRONIZED: i32 = 3;
pub const XR_SESSION_STATE_VISIBLE: i32 = 4;
pub const XR_SESSION_STATE_FOCUSED: i32 = 5;
pub const XR_SESSION_STATE_STOPPING: i32 = 6;
pub const XR_SESSION_STATE_LOSS_PENDING: i32 = 7;
pub const XR_SESSION_STATE_EXITING: i32 = 8;
pub const XR_LOADER_INTERFACE_STRUCT_LOADER_INFO: i32 = 1;
pub const XR_LOADER_INTERFACE_STRUCT_RUNTIME_REQUEST: i32 = 3;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrApplicationInfo {
    pub applicationName: [i8; 128],
    pub applicationVersion: u32,
    pub engineName: [i8; 128],
    pub engineVersion: u32,
    pub apiVersion: u64,
}
impl Default for XrApplicationInfo {
    fn default() -> Self {
        Self {
            applicationName: [0; 128],
            applicationVersion: 0,
            engineName: [0; 128],
            engineVersion: 0,
            apiVersion: 0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrInstanceCreateInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub createFlags: u64,
    pub applicationInfo: XrApplicationInfo,
    pub enabledApiLayerCount: u32,
    pub enabledApiLayerNames: *mut *mut i8,
    pub enabledExtensionCount: u32,
    pub enabledExtensionNames: *mut *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrEventDataBuffer {
    pub type_: i32,
    pub next: *mut c_void,
    pub varying: [u8; 4000],
}
impl Default for XrEventDataBuffer {
    fn default() -> Self {
        Self {
            type_: 0,
            next: null_mut(),
            varying: [0; 4000],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrSystemGetInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub formFactor: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrSessionCreateInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub createFlags: u64,
    pub systemId: u64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrQuaternionf {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrVector3f {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrPosef {
    pub orientation: XrQuaternionf,
    pub position: XrVector3f,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrReferenceSpaceCreateInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub referenceSpaceType: i32,
    pub poseInReferenceSpace: XrPosef,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrActionSpaceCreateInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub action: *mut c_void,
    pub subactionPath: u64,
    pub poseInActionSpace: XrPosef,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrSpaceLocation {
    pub type_: i32,
    pub next: *mut c_void,
    pub locationFlags: u64,
    pub pose: XrPosef,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrViewConfigurationView {
    pub type_: i32,
    pub next: *mut c_void,
    pub recommendedImageRectWidth: u32,
    pub maxImageRectWidth: u32,
    pub recommendedImageRectHeight: u32,
    pub maxImageRectHeight: u32,
    pub recommendedSwapchainSampleCount: u32,
    pub maxSwapchainSampleCount: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrSwapchainCreateInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub createFlags: u64,
    pub usageFlags: u64,
    pub format: i64,
    pub sampleCount: u32,
    pub width: u32,
    pub height: u32,
    pub faceCount: u32,
    pub arraySize: u32,
    pub mipCount: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrSwapchainImageBaseHeader {
    pub type_: i32,
    pub next: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrSwapchainImageAcquireInfo {
    pub type_: i32,
    pub next: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrSwapchainImageWaitInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub timeout: i64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrSwapchainImageReleaseInfo {
    pub type_: i32,
    pub next: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrSessionBeginInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub primaryViewConfigurationType: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrFrameState {
    pub type_: i32,
    pub next: *mut c_void,
    pub predictedDisplayTime: i64,
    pub predictedDisplayPeriod: i64,
    pub shouldRender: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrFrameWaitInfo {
    pub type_: i32,
    pub next: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrFrameBeginInfo {
    pub type_: i32,
    pub next: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrCompositionLayerBaseHeader {
    pub type_: i32,
    pub next: *mut c_void,
    pub layerFlags: u64,
    pub space: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrFrameEndInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub displayTime: i64,
    pub environmentBlendMode: i32,
    pub layerCount: u32,
    pub layers: *mut *mut XrCompositionLayerBaseHeader,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrViewState {
    pub type_: i32,
    pub next: *mut c_void,
    pub viewStateFlags: u64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrViewLocateInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub viewConfigurationType: i32,
    pub displayTime: i64,
    pub space: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrFovf {
    pub angleLeft: f32,
    pub angleRight: f32,
    pub angleUp: f32,
    pub angleDown: f32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrView {
    pub type_: i32,
    pub next: *mut c_void,
    pub pose: XrPosef,
    pub fov: XrFovf,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrActionSetCreateInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub actionSetName: [i8; 64],
    pub localizedActionSetName: [i8; 128],
    pub priority: u32,
}
impl Default for XrActionSetCreateInfo {
    fn default() -> Self {
        Self {
            type_: 0,
            next: null_mut(),
            actionSetName: [0; 64],
            localizedActionSetName: [0; 128],
            priority: 0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrActionCreateInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub actionName: [i8; 64],
    pub actionType: i32,
    pub countSubactionPaths: u32,
    pub subactionPaths: *mut u64,
    pub localizedActionName: [i8; 128],
}
impl Default for XrActionCreateInfo {
    fn default() -> Self {
        Self {
            type_: 0,
            next: null_mut(),
            actionName: [0; 64],
            actionType: 0,
            countSubactionPaths: 0,
            subactionPaths: null_mut(),
            localizedActionName: [0; 128],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrActionSuggestedBinding {
    pub action: *mut c_void,
    pub binding: u64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrInteractionProfileSuggestedBinding {
    pub type_: i32,
    pub next: *mut c_void,
    pub interactionProfile: u64,
    pub countSuggestedBindings: u32,
    pub suggestedBindings: *mut XrActionSuggestedBinding,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrSessionActionSetsAttachInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub countActionSets: u32,
    pub actionSets: *mut *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrActionStateGetInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub action: *mut c_void,
    pub subactionPath: u64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrActionStateBoolean {
    pub type_: i32,
    pub next: *mut c_void,
    pub currentState: u32,
    pub changedSinceLastSync: u32,
    pub lastChangeTime: i64,
    pub isActive: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrActionStatePose {
    pub type_: i32,
    pub next: *mut c_void,
    pub isActive: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrActiveActionSet {
    pub actionSet: *mut c_void,
    pub subactionPath: u64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrActionsSyncInfo {
    pub type_: i32,
    pub next: *mut c_void,
    pub countActiveActionSets: u32,
    pub activeActionSets: *mut XrActiveActionSet,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrOffset2Di {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrExtent2Di {
    pub width: i32,
    pub height: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrRect2Di {
    pub offset: XrOffset2Di,
    pub extent: XrExtent2Di,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrSwapchainSubImage {
    pub swapchain: *mut c_void,
    pub imageRect: XrRect2Di,
    pub imageArrayIndex: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrCompositionLayerProjectionView {
    pub type_: i32,
    pub next: *mut c_void,
    pub pose: XrPosef,
    pub fov: XrFovf,
    pub subImage: XrSwapchainSubImage,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrCompositionLayerProjection {
    pub type_: i32,
    pub next: *mut c_void,
    pub layerFlags: u64,
    pub space: *mut c_void,
    pub viewCount: u32,
    pub views: *mut XrCompositionLayerProjectionView,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrEventDataSessionStateChanged {
    pub type_: i32,
    pub next: *mut c_void,
    pub session: *mut c_void,
    pub state: i32,
    pub time: i64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrGraphicsBindingOpenGLWin32KHR {
    pub type_: i32,
    pub next: *mut c_void,
    pub hDC: *mut c_void,
    pub hGLRC: *mut c_void,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrSwapchainImageOpenGLKHR {
    pub type_: i32,
    pub next: *mut c_void,
    pub image: u32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrGraphicsRequirementsOpenGLKHR {
    pub type_: i32,
    pub next: *mut c_void,
    pub minApiVersionSupported: u64,
    pub maxApiVersionSupported: u64,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct XrNegotiateLoaderInfo {
    pub structType: i32,
    pub structVersion: u32,
    pub structSize: usize,
    pub minInterfaceVersion: u32,
    pub maxInterfaceVersion: u32,
    pub minApiVersion: u64,
    pub maxApiVersion: u64,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct XrNegotiateRuntimeRequest {
    pub structType: i32,
    pub structVersion: u32,
    pub structSize: usize,
    pub runtimeInterfaceVersion: u32,
    pub runtimeApiVersion: u64,
    pub getInstanceProcAddr: *mut c_void,
}
pub type PFN_xrCreateInstance = *mut c_void;
pub type PFN_xrDestroyInstance = *mut c_void;
pub type PFN_xrGetSystem = *mut c_void;
pub type PFN_xrGetOpenGLGraphicsRequirementsKHR = *mut c_void;
pub type PFN_xrCreateSession = *mut c_void;
pub type PFN_xrDestroySession = *mut c_void;
pub type PFN_xrCreateReferenceSpace = *mut c_void;
pub type PFN_xrEnumerateViewConfigurationViews = *mut c_void;
pub type PFN_xrEnumerateSwapchainFormats = *mut c_void;
pub type PFN_xrCreateSwapchain = *mut c_void;
pub type PFN_xrEnumerateSwapchainImages = *mut c_void;
pub type PFN_xrAcquireSwapchainImage = *mut c_void;
pub type PFN_xrWaitSwapchainImage = *mut c_void;
pub type PFN_xrReleaseSwapchainImage = *mut c_void;
pub type PFN_xrBeginSession = *mut c_void;
pub type PFN_xrEndSession = *mut c_void;
pub type PFN_xrRequestExitSession = *mut c_void;
pub type PFN_xrWaitFrame = *mut c_void;
pub type PFN_xrBeginFrame = *mut c_void;
pub type PFN_xrEndFrame = *mut c_void;
pub type PFN_xrLocateViews = *mut c_void;
pub type PFN_xrPollEvent = *mut c_void;
pub type PFN_xrStringToPath = *mut c_void;
pub type PFN_xrCreateActionSet = *mut c_void;
pub type PFN_xrCreateAction = *mut c_void;
pub type PFN_xrSuggestInteractionProfileBindings = *mut c_void;
pub type PFN_xrCreateActionSpace = *mut c_void;
pub type PFN_xrAttachSessionActionSets = *mut c_void;
pub type PFN_xrSyncActions = *mut c_void;
pub type PFN_xrGetActionStateBoolean = *mut c_void;
pub type PFN_xrGetActionStatePose = *mut c_void;
pub type PFN_xrLocateSpace = *mut c_void;
pub type PFN_xrNegotiateLoaderRuntimeInterface = *mut c_void;
pub type XrGraphicsProc = *mut c_void;
pub const XR_KEEP: i32 = 0;
pub const XR_CLOSE: i32 = 1;
pub const XR_FAILURE: i32 = 2;
pub type XrTransition = i32;
extern "C" {
    pub fn native_folder(a0: *mut c_void, a1: *mut u16) -> bool;
    pub fn native_clipboard(a0: *mut c_void, a1: u32, a2: *mut c_void) -> bool;
    pub fn native_prompt(a0: *mut c_void, a1: *mut u16, a2: *mut u16, a3: u32) -> i32;
    pub fn native_popup(a0: *mut c_void, a1: u32, a2: i32, a3: i32, a4: *mut c_void) -> i32;
    pub fn native_print(
        a0: *mut c_void,
        a1: *mut u16,
        a2: PreparePrint,
        a3: PrintPage,
        a4: *mut c_void,
    ) -> bool;
    pub fn native_file(a0: *mut u16, a1: bool, a2: *mut u16, a3: *mut u16) -> bool;
    pub fn native_modeless(
        instance: *mut c_void,
        resource: *mut u16,
        owner: *mut c_void,
        proc: DialogProc,
        arg: i64,
    ) -> *mut c_void;
    pub fn native_drop_target(point: tagPOINT) -> *mut c_void;
    pub fn native_modal(
        a0: *mut c_void,
        a1: *mut u16,
        a2: *mut c_void,
        a3: DialogProc,
        a4: i64,
    ) -> i64;
    pub fn notice(a0: *mut u16);
    pub fn arrange_windows();
    pub fn status();
    pub fn update_ui();
    pub fn refresh();
    pub fn changed(a0: bool);
    pub fn show_view(a0: i32);
    pub fn set_tool(a0: i32);
    pub fn change_floor(a0: i32);
    pub fn install_plan(a0: *mut Json, a1: *mut u16, a2: bool) -> bool;
    pub fn dispatch(a0: i32);
    pub fn desktop_init(a0: *mut c_void, a1: *mut u16, a2: *mut u16, a3: *mut u16) -> bool;
    pub fn desktop_start(a0: *mut u16);
    pub fn desktop_requests();
    pub fn desktop_input(a0: *mut tagMSG) -> bool;
    pub fn desktop_dispose();
}
