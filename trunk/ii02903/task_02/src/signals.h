#pragma once
#include<sstream>
#include <cmath>
#include <string>

namespace sig {

inline std::string format_number(double value) {
    std::ostringstream stream;
    stream << value;
    return stream.str();
}

} // namespace sig

class InputSignal {
public:
    virtual ~InputSignal() = default;
    virtual double value(int step_index, double physical_time) const = 0;
    virtual std::string name() const = 0;
    virtual std::string tag() const = 0;
};

class StepInput : public InputSignal {
public:
    explicit StepInput(double amplitude) : amplitude_(amplitude) {}

    double value(int, double) const override {
        return amplitude_;
    }

    std::string name() const override {
        return "step signal level=" + sig::format_number(amplitude_);
    }

    std::string tag() const override {
        return "step";
    }

private:
    double amplitude_;
};

class ImpulseInput : public InputSignal {
public:
    double value(int step_index, double) const override {
        return (step_index == 0) ? 1.0 : 0.0;
    }

    std::string name() const override {
        return "impulse at zero";
    }

    std::string tag() const override {
        return "impulse";
    }
};

class HarmonicInput : public InputSignal {
public:
    double value(int, double physical_time) const override {
        return std::sin(physical_time);
    }

    std::string name() const override {
        return "harmonic sin(t)";
    }

    std::string tag() const override {
        return "harmonic";
    }
};
