#include "pid.h"

#include <algorithm>
#include <stdexcept>

PidController::PidController(const PidConfig& config) : config_(config)
{
    if (config.dt <= 0.0)
    {
        throw std::invalid_argument("PID time step must be positive.");
    }
    if (config.minControl >= config.maxControl)
    {
        throw std::invalid_argument("Control limits are invalid.");
    }
}

double PidController::update(double setpoint, double measurement)
{
    const double error = setpoint - measurement;
    const double delta = config_.kp * (error - previousError_)
        + config_.ki * error * config_.dt
        + config_.kd / config_.dt
            * (error - 2.0 * previousError_ + secondPreviousError_);
    const double proposed = output_ + delta;

    output_ = std::clamp(proposed, config_.minControl, config_.maxControl);

    secondPreviousError_ = previousError_;
    previousError_ = error;
    return output_;
}

void PidController::reset()
{
    previousError_ = 0.0;
    secondPreviousError_ = 0.0;
    output_ = 0.0;
}

double PidController::output() const
{
    return output_;
}
