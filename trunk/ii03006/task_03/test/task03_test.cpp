#include "../src/plant.h"
#include "../src/pid.h"
#include "../src/simulation.h"
#include "stability_analyzer.h"

#include <gtest/gtest.h>

#include <cmath>
#include <cstdio>
#include <fstream>
#include <string>

TEST(PidControllerTest, ComputesIncrementalFormula)
{
    PidController controller({2.0, 0.5, 0.1, 0.1, -100.0, 100.0});

    EXPECT_DOUBLE_EQ(controller.update(10.0, 0.0), 30.5);
    EXPECT_DOUBLE_EQ(controller.update(10.0, 0.0), 21.0);
}

TEST(PidControllerTest, ClampsActuatorOutput)
{
    PidController controller({1.0, 0.0, 0.0, 1.0, -2.0, 2.0});
    EXPECT_DOUBLE_EQ(controller.update(10.0, 0.0), 2.0);
    EXPECT_DOUBLE_EQ(controller.output(), 2.0);
}

TEST(PidControllerTest, ProducesIntermediateValuesWithinLimits)
{
    PidController controller({0.25, 0.0, 0.0, 1.0, -5.0, 5.0});

    EXPECT_DOUBLE_EQ(controller.update(4.0, 0.0), 1.0);
    EXPECT_DOUBLE_EQ(controller.update(4.0, 2.0), 0.5);
    EXPECT_DOUBLE_EQ(controller.update(4.0, 5.0), -0.25);
}

TEST(PlantTest, LinearModelUsesStateDelay)
{
    LinearPlant plant(0.5, 0.25, 1.0, 2);
    EXPECT_DOUBLE_EQ(plant.step(2.0), 2.0);
    EXPECT_DOUBLE_EQ(plant.step(0.0), 1.0);
    EXPECT_DOUBLE_EQ(plant.step(0.0), 0.5);
}

TEST(PlantTest, RelayUsesHysteresisThreshold)
{
    RelayPlant plant(0.0, 1.0, 0.2);

    EXPECT_DOUBLE_EQ(plant.step(0.5), 1.0);
    EXPECT_DOUBLE_EQ(plant.step(0.0), 1.0);
    EXPECT_DOUBLE_EQ(plant.step(-0.5), -1.0);
}

TEST(StabilityAnalyzerTest, DetectsStableAndUnstableLinearModels)
{
    EXPECT_TRUE(StabilityAnalyzer::isStable(0.5, 0.0, 1));
    EXPECT_FALSE(StabilityAnalyzer::isStable(1.2, 0.0, 1));
}

TEST(PlantTest, SaturationRateUsesEulerStep)
{
    SaturationRatePlant plant(2.0, 0.1);
    EXPECT_NEAR(plant.step(1.0), 0.2 * std::tanh(1.0), 1e-12);
}

TEST(PlantTest, SaturationRateAddsPidOutputToDerivative)
{
    SaturationRatePlant plant(2.0, 0.1);
    EXPECT_NEAR(
        plant.step(1.0, 0.5),
        0.1 * (2.0 * std::tanh(1.0) + 0.5),
        1e-12);
}

TEST(SimulationTest, FixedModeRunsRequestedNumberOfSteps)
{
    LinearPlant plant(0.7, 0.1, 0.05, 1);
    PidController controller({1.8, 0.35, 0.08, 0.1, -100.0, 100.0});
    const auto samples = simulate(
        plant, controller,
        {10.0, 0.1, SimulationMode::FixedSteps, 120, 0.0, 0});

    ASSERT_EQ(samples.size(), 120U);
    EXPECT_EQ(samples.front().step, 1U);
    EXPECT_EQ(samples.back().step, 120U);
    EXPECT_DOUBLE_EQ(samples.back().time, 12.0);
    for (std::size_t index = 0; index < samples.size(); ++index)
    {
        EXPECT_EQ(samples[index].step, index + 1);
        EXPECT_NEAR(samples[index].error, 10.0 - samples[index].output, 1e-12);
        EXPECT_GE(samples[index].pidOutput, -100.0);
        EXPECT_LE(samples[index].pidOutput, 100.0);
    }
}

TEST(SimulationTest, GeneratesConfiguredInputProfiles)
{
    const auto runSignal = [](InputConfig input)
    {
        LinearPlant plant(0.0, 0.0, 1.0, 1);
        PidController controller({0.0, 0.0, 0.0, 1.0, -10.0, 10.0});
        return simulate(
            plant, controller,
            {0.0, 1.0, SimulationMode::FixedSteps, 4, 0.0, 0,
             input});
    };

    const auto step = runSignal({InputType::Step, 2.5});
    const auto impulse = runSignal({InputType::Impulse, 0.0});
    const auto harmonic = runSignal({InputType::Harmonic, 0.0});

    ASSERT_EQ(step.size(), 4U);
    ASSERT_EQ(impulse.size(), 4U);
    ASSERT_EQ(harmonic.size(), 4U);
    for (std::size_t index = 0; index < 4; ++index)
    {
        EXPECT_DOUBLE_EQ(step[index].input, 2.5);
        EXPECT_DOUBLE_EQ(step[index].output, 2.5);

        const double expectedImpulse = index == 0 ? 1.0 : 0.0;
        EXPECT_DOUBLE_EQ(impulse[index].input, expectedImpulse);
        EXPECT_DOUBLE_EQ(impulse[index].output, expectedImpulse);

        const double expectedHarmonic = std::sin(static_cast<double>(index));
        EXPECT_DOUBLE_EQ(harmonic[index].input, expectedHarmonic);
        EXPECT_DOUBLE_EQ(harmonic[index].output, expectedHarmonic);
    }
}

TEST(SimulationTest, OutputUsesGainOnInputAndAddsPidBeforeSaving)
{
    LinearPlant plant(0.0, 0.0, 2.0, 1);
    PidController controller({1.0, 0.0, 0.0, 1.0, -10.0, 10.0});
    const auto samples = simulate(
        plant, controller,
        {3.0, 1.0, SimulationMode::FixedSteps, 1, 0.0, 0,
         {InputType::Step, 5.0}});

    ASSERT_EQ(samples.size(), 1U);
    EXPECT_DOUBLE_EQ(samples.front().pidOutput, 3.0);
    EXPECT_DOUBLE_EQ(samples.front().input, 5.0);
    EXPECT_DOUBLE_EQ(samples.front().output, 13.0);

    const std::string path = "task03-combined-input-results.csv";
    ASSERT_TRUE(saveCsv(samples, path));
    std::ifstream file(path);
    ASSERT_TRUE(file.good());
    std::string header;
    std::string row;
    std::getline(file, header);
    std::getline(file, row);
    EXPECT_EQ(
        row, "1;1.000000;3.000000;13.000000;-10.000000;3.000000;5.000000");
    file.close();
    std::remove(path.c_str());
}

TEST(SimulationTest, ToleranceModeStopsAtSettledValue)
{
    LinearPlant plant(0.0, 0.0, 1.0, 1);
    PidController controller({0.0, 1.0, 0.0, 1.0, -10.0, 10.0});
    const auto samples = simulate(
        plant, controller,
        {1.0, 1.0, SimulationMode::UntilTolerance, 0, 0.01, 20});

    ASSERT_FALSE(samples.empty());
    EXPECT_LE(std::abs(samples.back().error), 0.01);
    EXPECT_LT(samples.size(), 20U);
}

TEST(SimulationTest, SavesStrictCsvTable)
{
    SaturationRatePlant plant(1.0, 0.1);
    PidController controller({0.1, 0.0, 0.0, 0.1, -10.0, 10.0});
    const auto samples = simulate(
        plant, controller, {1.0, 0.1, SimulationMode::FixedSteps, 2, 0.0, 0});
    const std::string path = "task03-test-results.csv";

    ASSERT_TRUE(saveCsv(samples, path));
    std::ifstream file(path);
    ASSERT_TRUE(file.good());
    std::string header;
    std::getline(file, header);
    EXPECT_EQ(
        header, "step;time;setpoint;output;error;pid_output;input_u");
    std::remove(path.c_str());
}

TEST(ValidationTest, RejectsInvalidParameters)
{
    EXPECT_THROW(LinearPlant(0.0, 0.0, 1.0, 0), std::invalid_argument);
    EXPECT_THROW(RelayPlant(0.0, 1.0, -1.0), std::invalid_argument);
    EXPECT_THROW(SaturationRatePlant(1.0, 0.0), std::invalid_argument);
    EXPECT_THROW(
        PidController({1.0, 0.0, 0.0, 0.0, -1.0, 1.0}),
        std::invalid_argument);
}
