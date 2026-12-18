#include "LinearARXModel.h"
#include "PIDController.h"
#include "Simulator.h"
#include <gtest/gtest.h>
#include <stdexcept>

TEST(Simulator, FixedModeRunsExactlyNRows) {
    LinearARXModel plant; PIDController pid;
    SimulationConfig cfg; cfg.mode = SimulationMode::FixedSteps; cfg.steps = 20;
    const auto result = Simulator::run(plant, pid, 2.0, cfg);
    ASSERT_EQ(result.rows.size(), 20u);
    EXPECT_EQ(result.rows.front().step, 1u);
    EXPECT_EQ(result.rows.back().step, 20u);
}
TEST(Simulator, ToleranceModeHasMaximumStepGuard) {
    LinearARXModel plant; PIDController pid;
    SimulationConfig cfg; cfg.mode = SimulationMode::UntilTolerance;
    cfg.tolerance = 1e-12; cfg.maxSteps = 15; cfg.consecutiveSteps = 3;
    const auto result = Simulator::run(plant, pid, 1000.0, cfg);
    EXPECT_LE(result.rows.size(), 15u);
}
TEST(Simulator, RejectsZeroStepCount) {
    LinearARXModel plant; PIDController pid;
    SimulationConfig cfg; cfg.steps = 0;
    EXPECT_THROW((Simulator::run(plant, pid, 1.0, cfg)), std::invalid_argument);
}
