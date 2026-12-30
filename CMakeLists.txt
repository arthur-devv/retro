cmake_minimum_required(VERSION 3.21)
project(Retro VERSION 1.0.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_AUTOMOC ON)

include(CTest)
include(GNUInstallDirs)

find_package(Qt6 6.6 REQUIRED COMPONENTS Core Concurrent Gui Qml Quick Network)
find_package(PkgConfig REQUIRED)
pkg_check_modules(SDL2 REQUIRED IMPORTED_TARGET sdl2>=2.24)

add_library(retro_core STATIC
    src/Api.cpp
    src/Catalogue.cpp
    src/Check.cpp
    src/Collection.cpp
    src/Covers.cpp
    src/Game.cpp
    src/GameFilterModel.cpp
    src/Gamepad.cpp
    src/Icons.cpp
    src/IiDB.cpp
    src/Keys.cpp
    src/Launcher.cpp
    src/Library.cpp
    src/Memory.cpp
    src/Portraits.cpp
    src/Scanner.cpp
    src/Storage.cpp
    src/Thumbnails.cpp
    src/Titles.cpp
    src/emulators/Host.cpp
    src/emulators/Installation.cpp
    src/emulators/Jobs.cpp
    src/emulators/Manager.cpp
    src/emulators/MelonControls.cpp
    src/emulators/Package.cpp
    src/emulators/Payload.cpp
    src/emulators/ProcessSession.cpp
    src/emulators/Provider.h
    src/emulators/Registry.cpp
    src/emulators/ReleaseFeed.cpp
    src/emulators/StandaloneProvider.cpp
    src/emulators/Version.cpp
)
target_include_directories(retro_core PUBLIC src)
target_link_libraries(retro_core PUBLIC
    Qt6::Core Qt6::Gui Qt6::Qml Qt6::Quick Qt6::Network PkgConfig::SDL2
    PRIVATE Qt6::Concurrent)

add_executable(retro src/main.cpp)
target_link_libraries(retro PRIVATE retro_core)
target_compile_definitions(retro PRIVATE RETRO_VERSION="${PROJECT_VERSION}")

file(RELATIVE_PATH retro_storage_dir "${CMAKE_INSTALL_FULL_BINDIR}" "${CMAKE_INSTALL_FULL_LIBEXECDIR}/retro")
set_source_files_properties(src/Storage.cpp PROPERTIES
    COMPILE_DEFINITIONS RETRO_STORAGE_DIR="${retro_storage_dir}")

# Storage management is a Rust program that Retro starts. Without Cargo, Retro
# builds as before and says that the page is not available.
find_program(CARGO_EXECUTABLE cargo)
option(RETRO_STORAGE "Build storage management, which needs Rust 1.85 or newer" ON)
if(RETRO_STORAGE AND CARGO_EXECUTABLE)
    set(retro_storage_source "${CMAKE_CURRENT_SOURCE_DIR}/rift/crates/storage")
    set(retro_storage_program "${CMAKE_CURRENT_BINARY_DIR}/rift-storage")
    file(GLOB retro_storage_files CONFIGURE_DEPENDS
        "${retro_storage_source}/src/*" "${retro_storage_source}/Cargo.*")
    add_custom_command(OUTPUT "${retro_storage_program}"
        COMMAND "${CMAKE_COMMAND}" -E env CARGO_PROFILE_RELEASE_STRIP=true
            "${CARGO_EXECUTABLE}" build --quiet --locked --release
            --manifest-path "${retro_storage_source}/Cargo.toml"
            --target-dir "${CMAKE_CURRENT_BINARY_DIR}/cargo"
        COMMAND "${CMAKE_COMMAND}" -E copy
            "${CMAKE_CURRENT_BINARY_DIR}/cargo/release/rift-storage" "${retro_storage_program}"
        DEPENDS ${retro_storage_files}
        COMMENT "Building rift-storage" VERBATIM)
    add_custom_target(rift_storage ALL DEPENDS "${retro_storage_program}")
    install(PROGRAMS "${retro_storage_program}" DESTINATION "${CMAKE_INSTALL_LIBEXECDIR}/retro")
elseif(RETRO_STORAGE)
    message(STATUS "Cargo was not found, so storage management is left out")
endif()

# Embed the interface so the installed executable can run outside the checkout.
file(GLOB_RECURSE retro_interface CONFIGURE_DEPENDS
    RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}" qml/*.qml qml/*.js qml/*.svg qml/*.png)
qt_add_resources(retro retro_interface PREFIX "/retro" FILES ${retro_interface} desktop/retro.svg)

install(TARGETS retro RUNTIME DESTINATION "${CMAKE_INSTALL_BINDIR}")
install(FILES desktop/retro.desktop DESTINATION "${CMAKE_INSTALL_DATADIR}/applications")
install(FILES desktop/retro.svg DESTINATION "${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps")
if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/LICENSE")
    install(FILES LICENSE DESTINATION "${CMAKE_INSTALL_DOCDIR}")
endif()
install(FILES README.md ROADMAP.md CHANGELOG.md CONTRIBUTING.md SECURITY.md
    DESTINATION "${CMAKE_INSTALL_DOCDIR}")
install(FILES desktop/retro.svg DESTINATION "${CMAKE_INSTALL_DOCDIR}/desktop")
install(FILES docs/INSTALL.md docs/GUIDE.md docs/EMULATORS.md docs/STORAGE.md docs/ASSET-OWNERSHIP.md docs/THIRD-PARTY-NOTICES.md
    DESTINATION "${CMAKE_INSTALL_DOCDIR}/docs")
install(DIRECTORY docs/licenses/ DESTINATION "${CMAKE_INSTALL_DOCDIR}/docs/licenses")
install(FILES docs/images/home.png docs/images/library.png
    docs/images/collections.png docs/images/missing.png docs/images/details.png
    DESTINATION "${CMAKE_INSTALL_DOCDIR}/docs/images")
install(FILES examples/library.json examples/catalogue.json
    DESTINATION "${CMAKE_INSTALL_DOCDIR}/examples")
# A two-console shelf that needs no emulator, for a first look.
install(DIRECTORY examples/sample DESTINATION "${CMAKE_INSTALL_DOCDIR}/examples")

if(BUILD_TESTING)
    add_subdirectory(tests)
endif()

set(CPACK_GENERATOR "TGZ")
set(CPACK_PACKAGE_NAME "retro")
set(CPACK_PACKAGE_VERSION "${PROJECT_VERSION}")
set(CPACK_PACKAGE_FILE_NAME "retro-${PROJECT_VERSION}-${CMAKE_SYSTEM_NAME}-${CMAKE_SYSTEM_PROCESSOR}")
set(CPACK_STRIP_FILES TRUE)
set(CPACK_POST_BUILD_SCRIPTS "${CMAKE_CURRENT_SOURCE_DIR}/cmake/Archive.cmake")
include(CPack)
