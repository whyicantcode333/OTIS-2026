#pragma once

#include <cstddef>
#include <vector>

/** Common interface for a discrete controlled plant. */
class Plant
{
public:
    virtual ~Plant() = default;
    /** Applies ordinary input u through the plant and adds PID output z. */
    virtual double step(double input, double pidOutput = 0.0) = 0;
    /** Returns the current plant output. */
    virtual double output() const = 0;
};

/** Linear variant 1.5 with a delayed state and additive PID output. */
class LinearPlant final : public Plant
{
public:
    /** Creates y(k+1) = a1*y(k) + a2*y(k-delay) + b*u(k) + z(k). */
    LinearPlant(double a1, double a2, double b, std::size_t delay);
    double step(double input, double pidOutput = 0.0) override;
    double output() const override;

private:
    double a1_;
    double a2_;
    double b_;
    std::size_t delay_;
    std::vector<double> outputs_{0.0};
};

/** Nonlinear variant 2.7 with a relay hysteresis element. */
class RelayPlant final : public Plant
{
public:
    /** Creates a relay plant with the specified hysteresis threshold. */
    RelayPlant(double a, double b, double threshold);
    double step(double input, double pidOutput = 0.0) override;
    double output() const override;

private:
    double a_;
    double b_;
    double threshold_;
    double output_{};
};

/** Differential variant 3.9 with additive PID output, solved by Euler. */
class SaturationRatePlant final : public Plant
{
public:
    /** Creates dy/dt = b*tanh(u) + z(t) with time step dt. */
    SaturationRatePlant(double b, double dt);
    double step(double input, double pidOutput = 0.0) override;
    double output() const override;

private:
    double b_;
    double dt_;
    double output_{};
};
