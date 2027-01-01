cmake_minimum_required(VERSION 3.20)
project(lwkglass)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTORCC ON)

find_package(ECM 6 REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${ECM_MODULE_PATH} ${ECM_KDE_MODULE_DIR})
include(KDEInstallDirs)
include(KDECMakeSettings)

find_package(Qt6 REQUIRED COMPONENTS Core DBus Gui Quick Widgets)
find_package(KF6 REQUIRED COMPONENTS Config CoreAddons WindowSystem)
find_package(KDecoration3 REQUIRED)
find_package(KWin REQUIRED CONFIG)
find_package(PkgConfig REQUIRED)
pkg_check_modules(epoxy REQUIRED IMPORTED_TARGET epoxy)

set(SOURCES src/glass.cpp src/main.cpp src/glass.qrc)
kconfig_add_kcfg_files(SOURCES src/glassconfig.kcfgc)

kcoreaddons_add_plugin(lwkglass SOURCES ${SOURCES} INSTALL_NAMESPACE "kwin/effects/plugins")
target_include_directories(lwkglass PRIVATE src)
target_link_libraries(lwkglass PRIVATE KWin::kwin KF6::ConfigCore KF6::ConfigGui KF6::CoreAddons KDecoration3::KDecoration PkgConfig::epoxy)

# What the buddy can feel: the cursor and the edges of windows.
kcoreaddons_add_plugin(lwksenses SOURCES senses/senses.cpp senses/senses.h INSTALL_NAMESPACE "kwin/effects/plugins")
target_link_libraries(lwksenses PRIVATE KWin::kwin KF6::CoreAddons)

# The frame of the windows. It is loaded by its file name.
add_library(lwkframe MODULE frame/frame.cpp frame/frame.h)
set_target_properties(lwkframe PROPERTIES PREFIX "" OUTPUT_NAME org.lwkmoon.frame)
target_link_libraries(lwkframe PRIVATE Qt6::Core Qt6::Gui KF6::CoreAddons KDecoration3::KDecoration)
install(TARGETS lwkframe DESTINATION ${KDE_INSTALL_PLUGINDIR}/org.kde.kdecoration3)
