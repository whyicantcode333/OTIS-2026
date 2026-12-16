#include <cmath>
#include <cstdlib>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

#include "models.h"
#include "signals.h"
#include "simulation.h"
#include "stability.h"

namespace {

std::string strip(std::string_view text) {
    auto first = text.find_first_not_of(" \t\r\n");
    if (first == std::string_view::npos) return {};
    auto last = text.find_last_not_of(" \t\r\n");
    return std::string(text.substr(first, last - first + 1));
}

bool parse_real(const std::string& text, double& out) {
    try {
        size_t pos = 0;
        double v = std::stod(text, &pos);
        if (pos != text.size() || !std::isfinite(v)) return false;
        out = v;
        return true;
   } catch (const std::invalid_argument&) {
        return false;
    } catch (const std::out_of_range&) {
        return false;
    }
}

bool parse_whole(const std::string& text, int lo, int hi, int& out) {
    try {
        size_t pos = 0;
        int v = std::stoi(text, &pos);
        if (pos != text.size() || v < lo || v > hi) return false;
        out = v;
        return true;
   } catch (const std::invalid_argument&) {
        return false;
    } catch (const std::out_of_range&) {
        return false;
    }
}

double ask_real(const char* prompt, double preset) {
    for (;;) {
        std::cout << prompt << " [" << preset << "]: ";
        std::string line;
        if (!std::getline(std::cin, line)) std::exit(0);
        line = strip(line);
        if (line.empty()) return preset;
        for (char& c : line) if (c == ',') c = '.';
        if (double value; parse_real(line, value)) return value;
        std::cout << "  Ошибка ввода числа\n";
    }
}

int ask_whole(const char* prompt, int preset, int lo, int hi) {
    for (;;) {
        std::cout << prompt << " [" << preset << "]: ";
        std::string line;
        if (!std::getline(std::cin, line)) std::exit(0);
        line = strip(line);
        if (line.empty()) return preset;
        if (int value; parse_whole(line, lo, hi, value)) return value;
        std::cout << "  Нужно целое от " << lo << " до " << hi << "\n";
    }
}

std::unique_ptr<Model> create_plant(int id) {
    if (id == 1) {
        return std::make_unique<LinearModel13>(
            ask_real("a1", 0.4),
            ask_real("a2", 0.2),
            ask_real("b", 1.0),
            ask_real("y0", 0.0));
    }
    if (id == 2) {
        return std::make_unique<NonlinearModel25>(
            ask_real("a", 0.6),
            ask_real("b", 1.0),
            ask_real("y0", 0.0));
    }
    return std::make_unique<DiffModel37>(
        ask_real("a", 0.5),
        ask_real("b", 1.0),
        ask_real("dt", 0.1),
        ask_real("y0", 0.0));
}

std::unique_ptr<InputSignal> create_drive() {
    std::cout << "\nТип сигнала:\n"
              << "  1 - постоянный\n"
              << "  2 - импульсный\n"
              << "  3 - гармонический\n";
    int kind = ask_whole("Выбор", 1, 1, 3);

    if (kind == 1)
        return std::make_unique<StepInput>(ask_real("Амплитуда", 1.0));
    if (kind == 2)
        return std::make_unique<ImpulseInput>();
    return std::make_unique<HarmonicInput>();
}

void print_series(const std::vector<Row>& data) {
    std::cout << "\n  tau      t          u          y\n";
    std::cout << "------------------------------------\n";
    for (const auto& r : data) {
        std::cout << std::setw(5) << r.tau
                  << std::setw(11) << r.t
                  << std::setw(11) << r.u
                  << std::setw(11) << r.y << "\n";
    }
}

void save_csv(const std::string& path, const std::string& title,
              const std::vector<Row>& data) {
    std::ofstream file(path);
    if (!file) return;
    file << "# " << title << "\n";
    file << "t,u,y\n";
    for (const auto& r : data)
        file << r.t << "," << r.u << "," << r.y << "\n";
}

void try_plot(const std::string& csv) {

#ifdef _WIN32
    std::string cmd = "python plot.py \"" + csv + "\" || py plot.py \"" + csv + "\"";
#else
    std::string cmd = "python3 plot.py \"" + csv + "\"";
#endif
    std::cout << "\nОткрываю график...\n";
    if (std::system(cmd.c_str()) != 0)
        std::cout << "Не удалось открыть график. Файл: " << csv << "\n";
}

} // namespace

int main() {
    std::cout << std::fixed << std::setprecision(5);

    for (;;) {
        std::cout << "\n==============================\n"
                  << "  ЛР2  Вариант 3  Моделирование\n"
                  << "==============================\n"
                  << "1  Модель 1.3 (линейная)\n"
                  << "2  Модель 2.5 (нелинейная)\n"
                  << "3  Модель 3.7 (Эйлер)\n"
                  << "0  Выход\n";

        int choice = ask_whole("Пункт", 1, 0, 3);
        if (choice == 0) break;

        auto plant = create_plant(choice);
        auto drive = create_drive();
        int steps = ask_whole("Число шагов", 40, 1, 100000);

        std::string info;
        bool stable = plant->isStable(info);
        if (const std::string msg = StabilityAnalyzer::report(stable, info); !msg.empty()) {
            std::cout << "\n" << msg << "\n";
        }

        auto history = simulate(*plant, *drive, steps);
        print_series(history);

        bool diverged = false;
        for (const auto& r : history) {
            if (!std::isfinite(r.y) || std::fabs(r.y) > 1e6) {
                diverged = true;
                break;
            }
        }
        if (diverged)
            std::cout << "\n[!] Процесс расходится\n";

        std::string title = plant->name() + " | " + plant->params() +
                            " | " + drive->name() +
                            " | n=" + std::to_string(steps);
        std::string filename = plant->tag() + "_" + drive->tag() + ".csv";
        save_csv(filename, title, history);
        std::cout << "Сохранено: " << filename << "\n";

        try_plot(filename);
    }

    std::cout << "\nРабота завершена.\n";
    return 0;
}
