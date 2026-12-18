#include "simulation.h"
#include "stability_analyzer.h"

#include <cstdlib>
#include <filesystem>
#include <format>
#include <iostream>
#include <limits>
#include <memory>
#include <string>
#include <string_view>

namespace fs = std::filesystem;

template <typename T>
T readValue(const std::string& prompt, T minimum)
{
    T value{};
    while (true)
    {
        std::cout << prompt;
        if (std::cin >> value && value >= minimum)
        {
            return value;
        }
        std::cin.clear();
        std::cin.ignore(std::numeric_limits<std::streamsize>::max(), '\n');
        std::cout << "Invalid value. Try again.\n";
    }
}

int readChoice(const std::string& prompt, int minimum, int maximum)
{
    int value{};
    while (true)
    {
        std::cout << prompt;
        if (std::cin >> value && value >= minimum && value <= maximum)
        {
            return value;
        }
        std::cin.clear();
        std::cin.ignore(std::numeric_limits<std::streamsize>::max(), '\n');
        std::cout << "Invalid choice. Try again.\n";
    }
}

char readYesNo(const std::string& prompt)
{
    char answer{};
    while (true)
    {
        std::cout << prompt;
        if (std::cin >> answer
            && (answer == 'y' || answer == 'Y'
                || answer == 'n' || answer == 'N'))
        {
            return answer;
        }
        std::cin.clear();
        std::cin.ignore(std::numeric_limits<std::streamsize>::max(), '\n');
        std::cout << "Please enter y or n.\n";
    }
}

void printSeparator()
{
    std::cout << "------------------------------------------------------------\n";
}

std::unique_ptr<Plant> makePlant(int choice, double& dt)
{
    if (choice == 1)
    {
        std::cout << "\nSelected model equation:\n"
                     "y(k+1) = a1*y(k) + a2*y(k-delay) + b*u(k) + z(k)\n\n"
                     "Enter coefficients a1, a2, b and delay k:\n";
        printSeparator();
        const double a1 = readValue<double>("a1: ", -1000.0);
        const double a2 = readValue<double>("a2: ", -1000.0);
        const double b = readValue<double>("b: ", -1000.0);
        const auto delay = static_cast<std::size_t>(
            readValue<int>("delay k: ", 1));

        std::cout << "\nCharacteristic equation: lambda^" << delay + 1
              << " - (" << a1 << ")*lambda^" << delay
                  << " - (" << a2 << ") = 0\n"
                  << "Characteristic roots:\n";
        for (const auto& root : StabilityAnalyzer::roots(a1, a2, delay))
        {
            std::cout << "  lambda = " << root
                      << ", |z| = " << std::abs(root) << '\n';
        }
        if (!StabilityAnalyzer::isStable(a1, a2, delay))
        {
            std::cerr << "\nWarning: the selected linear model is unstable.\n"
                         "The process may diverge during simulation.\n";
            const char answer = readYesNo(
                "Continue simulation anyway? (y/n): ");
            if (answer == 'n' || answer == 'N')
            {
                std::cout << "Simulation cancelled.\n";
                return nullptr;
            }
        }

        return std::make_unique<LinearPlant>(a1, a2, b, delay);
    }
    if (choice == 2)
    {
        std::cout << "\nSelected nonlinear model equation:\n"
                     "y(k+1) = a*y(k) + b*relay(u(k), y(k)) + z(k)\n\n"
                     "The relay function introduces hysteresis into the system.\n"
                     "The threshold e sets the relay hysteresis range.\n"
                     "Enter coefficients a, b and threshold e:\n";
        printSeparator();
        const double a = readValue<double>("a: ", -1000.0);
        const double b = readValue<double>("b: ", -1000.0);
        const double threshold = readValue<double>(
            "Threshold e (relay hysteresis): ", 0.0);
        return std::make_unique<RelayPlant>(a, b, threshold);
    }

    std::cout << "\nSelected differential model equation:\n"
                 "dy/dt = b*tanh(u) + z(t), using the Euler method:\n\n"
                 "y(k+1) = y(k) + dt*(b*tanh(u(k)) + z(k))\n"
                 "Enter time step dt for the differential model:\n";
    printSeparator();
    dt = readValue<double>("Time step dt: ", 0.000001);
    std::cout << "Enter coefficient b:\n";
    printSeparator();
    const double b = readValue<double>("b: ", -1000.0);
    return std::make_unique<SaturationRatePlant>(b, dt);
}

InputConfig chooseInput()
{
    std::cout << "\nOrdinary plant input u(t):\n";
    printSeparator();
    std::cout << "1 - step\n";
    printSeparator();
    std::cout << "2 - unit impulse\n";
    printSeparator();
    std::cout << "3 - harmonic: sin(k)\n";
    printSeparator();
    const int choice = readChoice("Choose input type: ", 1, 3);

    if (choice == 1)
    {
        return {
            InputType::Step,
            readValue<double>("Step input value: ", -1000000.0)
        };
    }
    if (choice == 2)
    {
        return {InputType::Impulse, 0.0};
    }
    return {InputType::Harmonic, 0.0};
}

void printTable(const std::vector<Sample>& samples)
{
    constexpr std::string_view border =
        "+--------+----------+--------------+--------------+--------------+--------------+--------------+";
    std::cout << '\n' << border << '\n';
    std::cout << "| step   | time     | setpoint     | output       | error        | PID z(k)     | input u(k)    |\n";
    std::cout << border << '\n';

    for (const auto& sample : samples)
    {
        std::cout << std::format(
            "| {:>6} | {:>8.4f} | {:>12.4f} | {:>12.4f} | {:>12.4f} | {:>12.4f} | {:>12.4f} |\n",
            sample.step,
            sample.time,
            sample.setpoint,
            sample.output,
            sample.error,
            sample.pidOutput,
            sample.input);
    }

    std::cout << border << '\n';
}

void showPlot(const fs::path& output, const std::vector<fs::path>& csvPaths)
{
    const auto plotScript = fs::absolute("src/plot.py");
    const auto absoluteOutput = fs::absolute(output);

    std::string command;
#ifdef _WIN32
    command = "start \"\" python \"" + plotScript.string()
        + "\" \"" + absoluteOutput.string() + "\"";
#else
    command = "python3 \"" + plotScript.string()
        + "\" \"" + absoluteOutput.string() + "\"";
#endif
    for (const auto& csvPath : csvPaths)
    {
        command += " \"" + fs::absolute(csvPath).string() + "\"";
    }
#ifndef _WIN32
    command += " &";
#endif

    std::cout << "Opening the process plot...\n";
    std::system(command.c_str());
}

int runSimulation(int plantChoice)
{
    double dt = 1.0;
    auto plant = makePlant(plantChoice, dt);
    if (!plant)
    {
        return EXIT_SUCCESS;
    }

    const InputConfig input = chooseInput();

    printSeparator();
    std::cout << "PID controller settings and reference:\n";
    printSeparator();
    const double setpoint = readValue<double>(
        "Setpoint w (desired output): ", -1000.0);
    const double kp = readValue<double>("Kp: ", 0.0);
    const double ki = readValue<double>("Ki: ", 0.0);
    const double kd = readValue<double>("Kd: ", 0.0);
    const double minControl = readValue<double>(
        "Minimum PID output z_min: ", -1000000.0);
    double maxControl{};
    while (true)
    {
        maxControl = readValue<double>(
            "Maximum PID output z_max: ", minControl);
        if (maxControl > minControl)
        {
            break;
        }
        std::cout << "Maximum control must be greater than minimum control.\n";
    }

    PidController controller({kp, ki, kd, dt, minControl, maxControl});
    SimulationConfig config{
        setpoint, dt, SimulationMode::FixedSteps, 0, 0.0, 0, input
    };

    printSeparator();
    std::cout << "Simulation mode:\n";
    printSeparator();
    if (const int mode = readChoice(
            "Mode: 1 - fixed steps, 2 - until tolerance: ", 1, 2);
        mode == 1)
    {
        config.steps = static_cast<std::size_t>(
            readValue<int>("Number of steps: ", 1));
    }
    else if (mode == 2)
    {
        config.mode = SimulationMode::UntilTolerance;
        config.tolerance = readValue<double>("Tolerance epsilon: ", 0.0);
        config.maxSteps = static_cast<std::size_t>(
            readValue<int>("Maximum steps: ", 1));
    }

    const auto samples = simulate(*plant, controller, config);
    fs::create_directories("build");
    if (!saveCsv(samples, "build/results.csv"))
    {
        std::cerr << "Failed to save build/results.csv\n";
        return EXIT_FAILURE;
    }
    printTable(samples);
    std::cout << "Saved build/results.csv (" << samples.size()
              << " samples).\n";
    showPlot("build/results.png", {"build/results.csv"});
    return EXIT_SUCCESS;
}

int runInteractive()
{
    while (true)
    {
        std::cout << "\nPlant model (as in Task 01/02):\n";
        printSeparator();
        std::cout << "0 - exit\n";
        printSeparator();
        std::cout << "1 - linear model\n";
        printSeparator();
        std::cout << "2 - nonlinear relay model\n";
        printSeparator();
        std::cout << "3 - differential model (Euler method)\n";
        printSeparator();

        const int plantChoice = readChoice("Choose plant model: ", 0, 3);
        if (plantChoice == 0)
        {
            std::cout << "Exiting.\n";
            return EXIT_SUCCESS;
        }

        if (runSimulation(plantChoice) != EXIT_SUCCESS)
        {
            return EXIT_FAILURE;
        }
    }
}

int runDemo(const fs::path& outputDirectory)
{
    fs::create_directories(outputDirectory);
    for (const double setpoint : {10.0, 20.0, 30.0})
    {
        LinearPlant plant(0.7, 0.1, 0.05, 1);
        PidController controller({1.8, 0.35, 0.08, 0.1, -100.0, 100.0});
        const auto samples = simulate(
            plant, controller,
            {setpoint, 0.1, SimulationMode::FixedSteps, 120, 0.0, 0});
        const auto path = outputDirectory
            / std::format("results_{}.csv", static_cast<int>(setpoint));
        if (!saveCsv(samples, path.string()))
        {
            std::cerr << "Failed to save " << path << '\n';
            return EXIT_FAILURE;
        }
    }
    showPlot("doc/img/pid_processes.png", {
        outputDirectory / "results_10.csv",
        outputDirectory / "results_20.csv",
        outputDirectory / "results_30.csv"
    });
    return EXIT_SUCCESS;
}

int main(int argc, char* argv[])
{
    try
    {
        if (argc == 3 && std::string(argv[1]) == "--demo")
        {
            return runDemo(argv[2]);
        }
        return runInteractive();
    }
    catch (const std::exception& error)
    {
        std::cerr << "Error: " << error.what() << '\n';
        return EXIT_FAILURE;
    }
}
