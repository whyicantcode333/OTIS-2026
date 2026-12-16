cmake_minimum_required(VERSION 3.20)
project(PID_Controller_Lab3 VERSION 1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

include(CTest)
include(FetchContent)

add_library(pid_core
    src/LinearARXModel.cpp
    src/SaturationModel.cpp
    src/CubicODE.cpp
    src/PIDController.cpp
    src/Simulator.cpp
    src/CsvWriter.cpp
)
target_include_directories(pid_core PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/src")

if(MSVC)
    target_compile_options(pid_core PRIVATE /W4 /permissive-)
else()
    target_compile_options(pid_core PRIVATE -Wall -Wextra -Wpedantic)
endif()

add_executable(PID_Controller src/main.cpp)
target_link_libraries(PID_Controller PRIVATE pid_core)

if(BUILD_TESTING)
    find_package(GTest CONFIG QUIET)
    if(NOT GTest_FOUND)
        FetchContent_Declare(
            googletest
            URL https://github.com/google/googletest/archive/refs/tags/v1.15.2.zip
            DOWNLOAD_EXTRACT_TIMESTAMP TRUE
        )
        set(gtest_force_shared_crt ON CACHE BOOL "" FORCE)
        FetchContent_MakeAvailable(googletest)
    endif()

    add_executable(pid_tests
        test/test_pid.cpp
        test/test_plants.cpp
        test/test_simulator.cpp
    )
    target_link_libraries(pid_tests PRIVATE pid_core GTest::gtest_main)
    include(GoogleTest)
    gtest_discover_tests(pid_tests)
endif()
