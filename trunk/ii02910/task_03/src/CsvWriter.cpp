#include "CsvWriter.h"
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <ios>

void CsvWriter::write(const std::filesystem::path& file,
                      const std::vector<SimulationRow>& rows) {
    if (!file.parent_path().empty()) std::filesystem::create_directories(file.parent_path());
    std::ofstream out(file);
    if (!out) throw std::ios_base::failure("Cannot open CSV output: " + file.string());
    out << "step,setpoint,control,output,error\n" << std::fixed << std::setprecision(8);
    for (const auto& r : rows)
        out << r.step << ',' << r.setpoint << ',' << r.control << ','
            << r.output << ',' << r.error << '\n';
}
