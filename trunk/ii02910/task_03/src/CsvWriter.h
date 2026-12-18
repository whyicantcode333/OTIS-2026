#pragma once
#include "Simulator.h"
#include <filesystem>
#include <vector>

/** @brief Exports simulation rows to CSV. */
class CsvWriter {
public:
    static void write(const std::filesystem::path& file,
                      const std::vector<SimulationRow>& rows);
};
