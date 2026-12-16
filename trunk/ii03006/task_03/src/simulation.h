#pragma once

#include "plant.h"
#include "pid.h"

#include <cstddef>
#include <string>
#include <vector>

enum class SimulationMode
{
    FixedSteps,
    UntilTolerance
};

enum class InputType
{
    Step,
    Impulse,
    Harmonic
};

/** A configurable ordinary plant input profile u(k). */
struct InputConfig
{
    InputType type{InputType::Step};
    double stepValue{};
};

struct SimulationConfig
{
    double setpoint;
    double dt;
    SimulationMode mode;
    std::size_t steps;
    double tolerance;
    std::size_t maxSteps;
    InputConfig input{};
};

struct Sample
{
    std::size_t step;
    double time;
    double setpoint;
    double output;
    double error;
    double pidOutput;
    double input;
};

/** Runs a PID-controlled plant; input u goes through the plant, PID z is additive. */
std::vector<Sample> simulate(
    Plant& plant, PidController& controller, const SimulationConfig& config);

/** Writes simulation samples as a semicolon-separated table. */
bool saveCsv(const std::vector<Sample>& samples, const std::string& path);
