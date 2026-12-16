#include "simulation.h"

#include <cmath>
#include <fstream>
#include <iomanip>
#include <stdexcept>

namespace
{
double inputAt(std::size_t step, const InputConfig& config)
{
    using enum InputType;
    switch (config.type)
    {
    case Step:
        return config.stepValue;
    case Impulse:
        return step == 0 ? 1.0 : 0.0;
    case Harmonic:
        return std::sin(static_cast<double>(step));
    }
    throw std::invalid_argument("Unknown input type.");
}
}

std::vector<Sample> simulate(
    Plant& plant, PidController& controller, const SimulationConfig& config)
{
    if (config.dt <= 0.0 || config.tolerance < 0.0)
    {
        throw std::invalid_argument("Invalid simulation parameters.");
    }
    if (config.mode == SimulationMode::UntilTolerance
    && config.maxSteps == 0)
    {
    throw std::invalid_argument("Maximum steps must be positive.");
    }
    if (config.mode == SimulationMode::FixedSteps && config.steps == 0)
    {
        throw std::invalid_argument("The number of steps must be positive.");
    }

    controller.reset();
    std::vector<Sample> samples;
    const std::size_t limit = config.mode == SimulationMode::FixedSteps
        ? config.steps
        : config.maxSteps;

    for (std::size_t step = 0; step < limit; ++step)
    {
        const double currentOutput = plant.output();
        const double pidOutput = controller.update(config.setpoint, currentOutput);
        const double input = inputAt(step, config.input);
        const double output = plant.step(input, pidOutput);
        samples.emplace_back(
            step + 1,
            static_cast<double>(step + 1) * config.dt,
            config.setpoint,
            output,
            config.setpoint - output,
            pidOutput,
            input);

        if (const double error = samples.back().error;
            config.mode == SimulationMode::UntilTolerance
            && std::abs(error) <= config.tolerance)
        {
            break;
        }
    }

    return samples;
}

bool saveCsv(const std::vector<Sample>& samples, const std::string& path)
{
    std::ofstream file(path);
    if (!file)
    {
        return false;
    }

    file << "step;time;setpoint;output;error;pid_output;input_u\n";
    file << std::fixed << std::setprecision(6);
    for (const auto& sample : samples)
    {
        file << sample.step << ';' << sample.time << ';'
             << sample.setpoint << ';' << sample.output << ';'
             << sample.error << ';' << sample.pidOutput << ';'
             << sample.input << '\n';
    }
    return static_cast<bool>(file);
}
