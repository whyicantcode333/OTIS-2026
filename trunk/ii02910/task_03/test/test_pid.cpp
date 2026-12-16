#include "PIDController.h"
#include <gtest/gtest.h>
#include <stdexcept>

TEST(PIDController, StartsAtZeroAndResets) {
    PIDController pid;
    EXPECT_DOUBLE_EQ(pid.output(), 0.0);
    pid.update(3.0, 0.0);
    pid.reset();
    EXPECT_DOUBLE_EQ(pid.output(), 0.0);
}
TEST(PIDController, RespectsOutputLimits) {
    PIDController::Parameters p;
    p.kp = 100.0; p.ki = 0.0; p.kd = 0.0;
    p.outputMin = -2.0; p.outputMax = 2.0;
    PIDController pid(p);
    EXPECT_DOUBLE_EQ(pid.update(100.0, 0.0), 2.0);
}
TEST(PIDController, RejectsInvalidTimeStep) {
    PIDController::Parameters p; p.dt = 0.0;
    EXPECT_THROW((PIDController(p)), std::invalid_argument);
}
