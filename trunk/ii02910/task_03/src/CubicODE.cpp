#include "CubicODE.h"
#include <cmath>
#include <stdexcept>

CubicODE::CubicODE() : CubicODE(Parameters{}) {}

CubicODE::CubicODE(const Parameters& p) : p_(p), yCurrent_(p.initialValue) {
    if (!std::isfinite(p.a) || !std::isfinite(p.b) ||
        !std::isfinite(p.dt) || p.dt <= 0.0 ||
        !std::isfinite(p.initialValue))
        throw std::invalid_argument("Invalid cubic ODE parameters.");
}
double CubicODE::step(double u) {
    const double dydt = p_.a*yCurrent_*yCurrent_*yCurrent_ + p_.b*u;
    yCurrent_ += p_.dt*dydt;
    return yCurrent_;
}
void CubicODE::reset() { yCurrent_ = p_.initialValue; }
double CubicODE::currentOutput() const noexcept { return yCurrent_; }
std::string CubicODE::description() const {
    return "Model 3.6 - Cubic Growth and Control (Euler method)";
}
double CubicODE::timeStep() const noexcept { return p_.dt; }
