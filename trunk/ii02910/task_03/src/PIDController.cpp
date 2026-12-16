#include "PIDController.h"
#include <algorithm>
#include <cmath>
#include <stdexcept>

PIDController::PIDController() : PIDController(Parameters{}) {}

PIDController::PIDController(const Parameters& p) : p_(p) {
    if (!std::isfinite(p.kp) || !std::isfinite(p.ki) ||
        !std::isfinite(p.kd) || !std::isfinite(p.dt) || p.dt <= 0.0 ||
        !std::isfinite(p.outputMin) || !std::isfinite(p.outputMax) ||
        p.outputMin >= p.outputMax)
        throw std::invalid_argument("Invalid PID parameters.");
}
double PIDController::update(double setpoint, double measured) {
    const double e = setpoint - measured;
    const double pTerm = p_.kp*(e - previousError_);
    const double iTerm = p_.ki*e*p_.dt;
    const double dTerm = (p_.kd/p_.dt)*(e - 2.0*previousError_ + secondPreviousError_);
    const double base = output_ + pTerm + dTerm;
    const double proposed = base + iTerm;

    // Conditional integration prevents the integral term from driving
    // an already saturated actuator further into saturation.
    const bool pushesUpper = proposed > p_.outputMax && e > 0.0;
    const bool pushesLower = proposed < p_.outputMin && e < 0.0;
    output_ = std::clamp((pushesUpper || pushesLower) ? base : proposed,
                         p_.outputMin, p_.outputMax);

    secondPreviousError_ = previousError_;
    previousError_ = e;
    return output_;
}
void PIDController::reset() {
    previousError_ = 0.0;
    secondPreviousError_ = 0.0;
    output_ = 0.0;
}
double PIDController::output() const noexcept { return output_; }
const PIDController::Parameters& PIDController::parameters() const noexcept { return p_; }
