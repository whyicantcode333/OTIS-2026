#pragma once
#include "AbstractPlant.h"
#include "PIDController.h"
#include <cstddef>
#include <vector>

/// One sampled row of closed-loop simulation.
struct SimulationRow {
    std::size_t step{};
    double setpoint{};
    double control{};
    double output{};
    double error{};
};
enum class SimulationMode { FixedSteps, UntilTolerance };
struct SimulationConfig {
    SimulationMode mode{SimulationMode::FixedSteps};
    std::size_t steps{200};
    double tolerance{0.01};
    std::size_t consecutiveSteps{5};
    std::size_t maxSteps{5000};
};
struct SimulationResult {
    std::vector<SimulationRow> rows;
    bool reachedTolerance{false};
};

/** @brief Runs the feedback loop between PID controller and selected plant. */
class Simulator {
public:
    static SimulationResult run(AbstractPlant& plant, PIDController& controller,
                                double setpoint, const SimulationConfig& config);
};
