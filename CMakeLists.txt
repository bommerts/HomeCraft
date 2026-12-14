cmake_minimum_required(VERSION 3.22)
project(OpenArchitect VERSION 0.1.0 LANGUAGES C RC)
set(CMAKE_C_STANDARD 17)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")
if(NOT WIN32)
  message(FATAL_ERROR "The desktop edition uses Windows controls and OpenGL.")
endif()
add_compile_definitions(UNICODE _UNICODE WIN32_LEAN_AND_MEAN NOMINMAX _CRT_SECURE_NO_WARNINGS _WIN32_WINNT=0x0A00)
if(MSVC)
  add_compile_options("$<$<COMPILE_LANGUAGE:C>:/W4;/utf-8;/TC;/WX>")
else()
  add_compile_options("$<$<COMPILE_LANGUAGE:C>:-Wall;-Wextra;-Wpedantic>")
endif()
add_library(house STATIC
  native/templates.c
  native/legacy.c
  native/defaults.c
  native/walking.c
  native/cad_import.c
  native/dxf.c
  native/dxf_model.c
  native/dxf_write.c
  native/images.c
  native/svg.c
  native/cad_walls.c
  native/json.c native/units.c native/geometry.c native/model.c native/scene.c native/stairs.c native/terrain.c native/contours.c
  native/plan.c native/files.c native/archives.c native/editor.c native/clipboard.c native/view3d.c native/sheets.c native/pdf.c native/estimate.c native/mesh.c
  native/ifc.c native/render.c native/movie.c native/webm.c native/webp.c native/chief.c native/dwg.c
  native/inspector.c native/spec.c native/preview.c native/theme.c native/views.c native/docks.c native/browsers.c native/toolbars.c native/menus.c native/settings.c native/commands.c native/selection.c native/walls.c native/wall_edit.c native/openings.c native/opening_model.c native/rooms.c native/levels.c native/foundations.c native/skeleton.c native/roofs.c native/structure.c native/railings.c native/decks.c native/framing.c native/frame_build.c native/materials.c native/textures.c native/generators.c native/painter.c native/cabinets.c native/counters.c native/cabinet_model.c native/fixtures.c native/chimneys.c native/moldings.c native/corner_trim.c native/electrical.c native/el_place.c native/lighting.c native/mep.c native/routing.c native/survey.c native/site.c native/landscape.c native/plants.c native/plant_model.c native/cad.c native/cad_edit.c native/blocks.c native/notes.c native/annotations.c native/dimensions.c native/anchors.c native/auto_dims.c native/measure.c native/dim_tools.c native/dim_edit.c native/cameras.c native/sections.c native/camera_tools.c native/navigation.c native/walkthrough.c native/section_notes.c native/vr.c native/solar.c native/shadows.c native/render_settings.c native/effects.c native/materials_list.c native/takeoff.c native/table.c native/schedule_rows.c native/schedules.c native/layout.c native/layout_editor.c native/plots.c native/layers.c native/edges.c)
target_include_directories(house PUBLIC native)
target_link_libraries(house PUBLIC comdlg32 msimg32 opengl32 glu32 ole32 shell32 shlwapi crypt32 windowscodecs d2d1 xmllite comctl32 mfplat mfreadwrite mfuuid dwmapi uxtheme)
add_executable(architect WIN32 native/main.c native/windows.c native/resources.rc)
target_link_libraries(architect PRIVATE house)
if(MSVC)
  target_link_options(house INTERFACE
    "/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'")
endif()
# Keep one runnable path for every Visual Studio configuration.
set_target_properties(architect PROPERTIES OUTPUT_NAME "Open Architect"
  RUNTIME_OUTPUT_DIRECTORY "${CMAKE_SOURCE_DIR}/$<0:>")
include(CTest)
if(BUILD_TESTING)
  add_executable(house_tests native/tests.c native/resources.rc)
  target_link_libraries(house_tests PRIVATE house)
  add_test(NAME house COMMAND house_tests)
  add_executable(shell_tests native/shell_tests.c native/windows.c native/resources.rc)
  target_link_libraries(shell_tests PRIVATE house)
  add_test(NAME shell COMMAND shell_tests)
  set_tests_properties(shell PROPERTIES TIMEOUT 300)
endif()
