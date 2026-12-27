cmake_minimum_required(VERSION 3.20)
project(FairVerityGodot LANGUAGES CXX)

if(NOT CMAKE_SYSTEM_NAME STREQUAL "Linux" OR NOT CMAKE_SYSTEM_PROCESSOR MATCHES "^(x86_64|AMD64)$")
    message(FATAL_ERROR "This SDK example packages the Godot extension for Linux x86-64")
endif()

set(GODOT_CPP_PATH "" CACHE PATH "Path to the godot-cpp godot-4.3-stable checkout")
set(FAIRVERITY_LIBRARY "" CACHE FILEPATH "Path to the Cargo-built libfairverity.so")
if(NOT GODOT_CPP_PATH OR NOT EXISTS "${GODOT_CPP_PATH}/CMakeLists.txt")
    message(FATAL_ERROR "Set GODOT_CPP_PATH to an initialized godot-cpp checkout")
endif()
if(NOT FAIRVERITY_LIBRARY OR NOT EXISTS "${FAIRVERITY_LIBRARY}")
    message(FATAL_ERROR "Build FairVerity with Cargo and set FAIRVERITY_LIBRARY")
endif()

add_subdirectory("${GODOT_CPP_PATH}" "${CMAKE_CURRENT_BINARY_DIR}/godot-cpp" EXCLUDE_FROM_ALL)

add_library(fairverity_native SHARED IMPORTED)
set_target_properties(fairverity_native PROPERTIES
    IMPORTED_LOCATION "${FAIRVERITY_LIBRARY}"
    IMPORTED_NO_SONAME TRUE
)

add_library(fairverity_godot SHARED bridge.cpp)
target_compile_features(fairverity_godot PRIVATE cxx_std_17)
target_include_directories(fairverity_godot PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/../../include")
target_link_libraries(fairverity_godot PRIVATE godot-cpp fairverity_native)
set_target_properties(fairverity_godot PROPERTIES INSTALL_RPATH "$ORIGIN")

install(TARGETS fairverity_godot LIBRARY DESTINATION bin)
install(FILES "${FAIRVERITY_LIBRARY}" DESTINATION bin RENAME libfairverity.so)
install(FILES fairverity.gdextension project.godot simulate.gd DESTINATION .)
