cmake_minimum_required(VERSION 3.16)

project(Task03 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

add_library(pid_core
    plant.cpp
    pid.cpp
    simulation.cpp
    ../../task_02/src/stability_analyzer.cpp
)
target_include_directories(pid_core PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../task_02/src"
)
target_compile_options(pid_core PRIVATE -Wall -Wextra -Wpedantic)

add_executable(Task03 main.cpp)
target_link_libraries(Task03 PRIVATE pid_core)

if(CMAKE_CXX_COMPILER_ID MATCHES "GNU|Clang")
    get_filename_component(
        TASK02_SRC_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../task_02/src" ABSOLUTE
    )
    target_compile_options(pid_core PRIVATE
        $<$<CONFIG:Debug>:-fprofile-arcs -ftest-coverage -ffile-prefix-map=${CMAKE_CURRENT_SOURCE_DIR}=src -ffile-prefix-map=${TASK02_SRC_DIR}=task_02/src>
    )
endif()

include(FetchContent)
FetchContent_Declare(
    googletest
    URL https://github.com/google/googletest/archive/refs/tags/v1.14.0.zip
)
set(gtest_force_shared_crt ON CACHE BOOL "" FORCE)
FetchContent_MakeAvailable(googletest)

enable_testing()
add_executable(Task03Tests ../test/task03_test.cpp)
target_link_libraries(Task03Tests PRIVATE pid_core GTest::gtest_main)
if(CMAKE_CXX_COMPILER_ID MATCHES "GNU|Clang")
    target_compile_options(Task03Tests PRIVATE
        $<$<CONFIG:Debug>:-fprofile-arcs -ftest-coverage>
    )
    target_link_options(Task03 PRIVATE
        $<$<CONFIG:Debug>:-fprofile-arcs -ftest-coverage>
    )
    target_link_options(Task03Tests PRIVATE
        $<$<CONFIG:Debug>:-fprofile-arcs -ftest-coverage>
    )
endif()

include(GoogleTest)
gtest_discover_tests(Task03Tests)
