#pragma once
#include "AbstractPlant.h"

/**
 * @brief Model 1.8: Generalized Autoregressive Linear Model (ARX).
 * y(k+1) = a1*y(k) + a2*y(k-1) + b1*u(k) + b2*u(k-1).
 */
class LinearARXModel final : public AbstractPlant {
public:
    struct Parameters {
        double a1{0.5};
        double a2{0.3};
        double b1{1.0};
        double b2{0.5};
    };
    LinearARXModel();
    explicit LinearARXModel(const Parameters& parameters);
    double step(double control) override;
    void reset() override;
    double currentOutput() const noexcept override;
    std::string description() const override;
private:
    Parameters p_;
    double yCurrent_{0.0};
    double yPrevious_{0.0};
    double uPrevious_{0.0};
};
