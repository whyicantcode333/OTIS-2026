#include "SaturationModel.h"
#include <cmath>
#include <stdexcept>
#include <algorithm>

SaturationModel::SaturationModel() : SaturationModel(Parameters{}) {}

SaturationModel::SaturationModel(const Parameters& p) : p_(p) {
    if (!std::isfinite(p.a) || !std::isfinite(p.b) ||
        !std::isfinite(p.uMin) || !std::isfinite(p.uMax) || p.uMin >= p.uMax)
        throw std::invalid_argument("Invalid saturation model parameters.");
}
double SaturationModel::saturate(double value) const {
    return std::clamp(value, p_.uMin, p_.uMax);
}
double SaturationModel::step(double u) {
    yCurrent_ = p_.a*yCurrent_ + p_.b*saturate(u);
    return yCurrent_;
}
void SaturationModel::reset() { yCurrent_ = 0.0; }
double SaturationModel::currentOutput() const noexcept { return yCurrent_; }
std::string SaturationModel::description() const {
    return "Model 2.2 - Actuator Saturation Non-linearity";
}
