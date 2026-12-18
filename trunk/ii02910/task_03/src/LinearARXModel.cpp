#include "LinearARXModel.h"
#include <cmath>
#include <stdexcept>

LinearARXModel::LinearARXModel() : LinearARXModel(Parameters{}) {}

LinearARXModel::LinearARXModel(const Parameters& p) : p_(p) {
    if (!std::isfinite(p.a1) || !std::isfinite(p.a2) ||
        !std::isfinite(p.b1) || !std::isfinite(p.b2))
        throw std::invalid_argument("ARX parameters must be finite.");
}
double LinearARXModel::step(double u) {
    const double next = p_.a1*yCurrent_ + p_.a2*yPrevious_
                      + p_.b1*u + p_.b2*uPrevious_;
    yPrevious_ = yCurrent_;
    yCurrent_ = next;
    uPrevious_ = u;
    return yCurrent_;
}
void LinearARXModel::reset() {
    yCurrent_ = 0.0;
    yPrevious_ = 0.0;
    uPrevious_ = 0.0;
}
double LinearARXModel::currentOutput() const noexcept { return yCurrent_; }
std::string LinearARXModel::description() const {
    return "Model 1.8 - Generalized Autoregressive Linear Model";
}
