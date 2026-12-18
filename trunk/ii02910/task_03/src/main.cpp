#include "CubicODE.h"
#include "CsvWriter.h"
#include "LinearARXModel.h"
#include "PIDController.h"
#include "SaturationModel.h"
#include "Simulator.h"

#include <charconv>
#include <cmath>
#include <filesystem>
#include <iomanip>
#include <iostream>
#include <limits>
#include <memory>
#include <string>

namespace {
double readDouble(const std::string& label, double def) {
    for (;;) {
        std::cout << label << " [" << def << "]: ";
        std::string line;
        std::getline(std::cin, line);
        if (line.empty()) return def;
        double value = 0.0;
        if (const auto result = std::from_chars(line.data(), line.data() + line.size(), value);
            result.ec == std::errc{} && result.ptr == line.data() + line.size() && std::isfinite(value))
            return value;
        std::cout << "Введите конечное число.\n";
    }
}
std::size_t readSize(const std::string& label, std::size_t def) {
    for (;;) {
        std::cout << label << " [" << def << "]: ";
        std::string line;
        std::getline(std::cin, line);
        if (line.empty()) return def;
        unsigned long long value = 0;
        if (const auto result = std::from_chars(line.data(), line.data() + line.size(), value);
            result.ec == std::errc{} && result.ptr == line.data() + line.size() && value > 0 &&
            value <= std::numeric_limits<std::size_t>::max())
            return static_cast<std::size_t>(value);
        std::cout << "Введите положительное целое число.\n";
    }
}
int readChoice(const std::string& prompt, int lo, int hi) {
    for (;;) {
        std::cout << prompt;
        std::string line;
        std::getline(std::cin, line);
        int value = 0;
        if (const auto result = std::from_chars(line.data(), line.data() + line.size(), value);
            result.ec == std::errc{} && result.ptr == line.data() + line.size() && value >= lo && value <= hi)
            return value;
        std::cout << "Введите число от " << lo << " до " << hi << ".\n";
    }
}
void printTable(const SimulationResult& r) {
    std::cout << "\n" << std::setw(6) << "step" << std::setw(13) << "setpoint"
              << std::setw(13) << "control" << std::setw(13) << "output"
              << std::setw(13) << "error" << '\n' << std::string(58, '-') << '\n';
    std::cout << std::fixed << std::setprecision(5);
    for (const auto& x : r.rows)
        std::cout << std::setw(6) << x.step << std::setw(13) << x.setpoint
                  << std::setw(13) << x.control << std::setw(13) << x.output
                  << std::setw(13) << x.error << '\n';
}
}

int main() {
    try {
        std::cout << "=============================================\n"
                  << " Laboratory Work 3 - PID Controller\n"
                  << " Variant 18 | OTIS\n"
                  << "=============================================\n\n"
                  << "Выберите объект управления:\n"
                  << "1 - Model 1.8: Linear ARX\n"
                  << "2 - Model 2.2: Actuator saturation\n"
                  << "3 - Model 3.6: Cubic ODE (Euler)\n";
        const int choice = readChoice("Ваш выбор: ", 1, 3);

        std::unique_ptr<AbstractPlant> plant;
        double defaultSetpoint = 5.0;
        double uMin = -10.0;
        double uMax = 10.0;
        if (choice == 1) {
            LinearARXModel::Parameters p;
            std::cout << "\nПараметры Model 1.8 (по умолчанию из отчёта ЛР №1):\n";
            p.a1 = readDouble("a1", p.a1); p.a2 = readDouble("a2", p.a2);
            p.b1 = readDouble("b1", p.b1); p.b2 = readDouble("b2", p.b2);
            plant = std::make_unique<LinearARXModel>(p);
        } else if (choice == 2) {
            SaturationModel::Parameters p;
            std::cout << "\nПараметры Model 2.2 (по умолчанию из отчёта ЛР №1):\n";
            p.a = readDouble("a", p.a); p.b = readDouble("b", p.b);
            p.uMin = readDouble("uMin", p.uMin); p.uMax = readDouble("uMax", p.uMax);
            plant = std::make_unique<SaturationModel>(p);
            uMin = p.uMin; uMax = p.uMax;
        } else {
            CubicODE::Parameters p;
            std::cout << "\nПараметры Model 3.6 (по умолчанию из отчёта ЛР №1):\n";
            p.a = readDouble("a", p.a); p.b = readDouble("b", p.b);
            p.dt = readDouble("dt", p.dt);
            p.initialValue = readDouble("Начальное y", p.initialValue);
            plant = std::make_unique<CubicODE>(p);
            defaultSetpoint = 1.0;
        }

        std::cout << "\nОбъект: " << plant->description() << '\n';
        const double setpoint = readDouble("Заданное значение (температура)", defaultSetpoint);
        std::cout << "\nРежим симуляции:\n1 - Режим A: фиксированное число шагов\n"
                  << "2 - Режим B: до достижения допуска epsilon\n";
        SimulationConfig cfg;
        cfg.mode = readChoice("Ваш выбор: ", 1, 2) == 1
            ? SimulationMode::FixedSteps : SimulationMode::UntilTolerance;
        if (cfg.mode == SimulationMode::FixedSteps) {
            cfg.steps = readSize("Количество шагов n", 200);
        } else {
            cfg.tolerance = readDouble("Допуск epsilon", 0.01);
            cfg.consecutiveSteps = readSize("Последовательных шагов в допуске", 5);
            cfg.maxSteps = readSize("Максимальное число шагов", 5000);
        }

        PIDController::Parameters pp;
        pp.outputMin = uMin; pp.outputMax = uMax;
        std::cout << "\nКоэффициенты ПИД-регулятора:\n";
        pp.kp = readDouble("Kp", pp.kp);
        pp.ki = readDouble("Ki", pp.ki);
        pp.kd = readDouble("Kd", pp.kd);
        pp.dt = readDouble("Шаг дискретизации PID (dt)", pp.dt);

        PIDController pid(pp);
        const auto result = Simulator::run(*plant, pid, setpoint, cfg);
        printTable(result);
        const std::filesystem::path output = "results/last_run.csv";
        CsvWriter::write(output, result.rows);
        std::cout << "\nCSV сохранён: " << output.string() << '\n';
        if (cfg.mode == SimulationMode::UntilTolerance)
            std::cout << (result.reachedTolerance
                ? "Допуск достигнут на протяжении заданного числа шагов.\n"
                : "Допуск не достигнут до максимального числа шагов.\n");
        std::cout << "График: python scripts/plot_results.py results/last_run.csv results/last_run.png\n";
        return 0;
    } catch (const std::exception& ex) {
        std::cerr << "Ошибка: " << ex.what() << '\n';
        return 1;
    }
}
