#pragma once
#include "AbstractPlant.h"

/**
 * @brief Model 3.6: cubic differential equation, integrated by explicit Euler.
 * dy/dt = a*y^3 + b*u; y(k+1) = y(k) + dt*(a*y(k)^3 + b*u(k)).
 */
class CubicODE final : public AbstractPlant {
public:
    struct Parameters {
        double a{-1.0};
        double b{1.0};
        double dt{0.1};
        double initialValue{1.0};
    };
    CubicODE();
    explicit CubicODE(const Parameters& parameters);
    double step(double control) override;
    void reset() override;
    double currentOutput() const noexcept override;
    std::string description() const override;
    double timeStep() const noexcept;
private:
    Parameters p_;
    double yCurrent_;
};
