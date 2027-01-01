# Qt 6 plugins that give Qt Widgets programs XP's look: a platform theme (fonts, colours,
# behaviour) and a style (Luna's controls, drawn from the bitmaps tools/extract-assets saves).
# The session selects both: QT_QPA_PLATFORMTHEME=winxp, whose theme names the style.
cmake_minimum_required(VERSION 3.24)
project(winxp-qt LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 REQUIRED COMPONENTS Gui GuiPrivate Widgets)
find_package(Fontconfig REQUIRED)

set(PLUGIN_DIR "${CMAKE_INSTALL_PREFIX}/lib/qt-6/plugins")

# The platform theme builds on Qt's generic Unix one (private API: tied to this Qt's version).
add_library(winxp-theme MODULE theme.cpp)
target_link_libraries(winxp-theme PRIVATE Qt6::Gui Qt6::GuiPrivate Fontconfig::Fontconfig)
install(TARGETS winxp-theme LIBRARY DESTINATION "${PLUGIN_DIR}/platformthemes")

add_library(winxp-style MODULE style.cpp luna.cpp)
target_link_libraries(winxp-style PRIVATE Qt6::Widgets)
install(TARGETS winxp-style LIBRARY DESTINATION "${PLUGIN_DIR}/styles")
