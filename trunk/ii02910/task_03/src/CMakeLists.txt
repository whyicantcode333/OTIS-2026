cmake_minimum_required(VERSION 3.10)

add_library(pid_controller_lab3_core
    LinearARXModel.cpp
    SaturationModel.cpp
    CubicODE.cpp
    PIDController.cpp
    Simulator.cpp
    CsvWriter.cpp
)
target_include_directories(pid_controller_lab3_core PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_compile_features(pid_controller_lab3_core PUBLIC cxx_std_17)

add_executable(pid_controller_lab3 main.cpp)
target_link_libraries(pid_controller_lab3 PRIVATE pid_controller_lab3_core)
