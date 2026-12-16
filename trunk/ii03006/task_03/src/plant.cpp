#include "plant.h"

#include <cmath>
#include <stdexcept>

LinearPlant::LinearPlant(double a1, double a2, double b, std::size_t delay)
    : a1_(a1), a2_(a2), b_(b), delay_(delay)
{
    if (delay == 0)
    {
        throw std::invalid_argument("Delay must be at least one.");
    }
}

double LinearPlant::step(double input, double pidOutput)
{
    const std::size_t index = outputs_.size() - 1;
    const double delayed = index >= delay_ ? outputs_[index - delay_] : 0.0;
    outputs_.push_back(
        a1_ * outputs_.back() + a2_ * delayed + b_ * input + pidOutput);
    return outputs_.back();
}

double LinearPlant::output() const
{
    return outputs_.back();
}

RelayPlant::RelayPlant(double a, double b, double threshold)
    : a_(a), b_(b), threshold_(threshold)
{
    if (threshold < 0.0)
    {
        throw std::invalid_argument("Threshold must be non-negative.");
    }
}

double RelayPlant::step(double input, double pidOutput)
{
    double relay = 0.0;
    if (input > threshold_ || (input >= -threshold_ && output_ > 0.0))
    {
        relay = 1.0;
    }
    else if (input < -threshold_ || (input <= threshold_ && output_ <= 0.0))
    {
        relay = -1.0;
    }

    output_ = a_ * output_ + b_ * relay + pidOutput;
    return output_;
}

double RelayPlant::output() const
{
    return output_;
}

SaturationRatePlant::SaturationRatePlant(double b, double dt)
    : b_(b), dt_(dt)
{
    if (dt <= 0.0)
    {
        throw std::invalid_argument("Time step must be positive.");
    }
}

double SaturationRatePlant::step(double input, double pidOutput)
{
    output_ += dt_ * (b_ * std::tanh(input) + pidOutput);
    return output_;
}

double SaturationRatePlant::output() const
{
    return output_;
}
