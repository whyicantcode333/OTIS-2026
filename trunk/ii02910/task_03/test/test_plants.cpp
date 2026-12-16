#include "CubicODE.h"
#include "LinearARXModel.h"
#include "SaturationModel.h"
#include <gtest/gtest.h>
#include <stdexcept>

TEST(LinearARXModel, MatchesLab1Recurrence) {
    LinearARXModel::Parameters p{0.5, 0.3, 1.0, 0.5};
    LinearARXModel model(p);
    EXPECT_DOUBLE_EQ(model.step(1.0), 1.0);
    EXPECT_DOUBLE_EQ(model.step(1.0), 2.0);
    EXPECT_DOUBLE_EQ(model.step(1.0), 2.8);
}
TEST(LinearARXModel, ResetClearsHistory) {
    LinearARXModel model; model.step(1.0); model.reset();
    EXPECT_DOUBLE_EQ(model.step(0.0), 0.0);
}
TEST(SaturationModel, ClipsActuatorSignal) {
    SaturationModel::Parameters p{0.9, 1.0, -1.0, 1.0};
    SaturationModel model(p);
    EXPECT_DOUBLE_EQ(model.step(10.0), 1.0);
    EXPECT_DOUBLE_EQ(model.step(0.0), 0.9);
}
TEST(SaturationModel, RejectsInvalidLimits) {
    SaturationModel::Parameters p{0.9, 1.0, 2.0, 1.0};
    EXPECT_THROW((SaturationModel(p)), std::invalid_argument);
}
TEST(CubicODE, UsesExplicitEulerMethod) {
    CubicODE::Parameters p{-1.0, 1.0, 0.1, 1.0};
    CubicODE model(p);
    EXPECT_NEAR(model.step(0.0), 0.9, 1e-12);
}
TEST(CubicODE, ResetRestoresInitialValue) {
    CubicODE model; model.step(0.0); model.reset();
    EXPECT_DOUBLE_EQ(model.currentOutput(), 1.0);
}
