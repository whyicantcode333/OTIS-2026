#pragma once
#include <string>

/** @brief Interface implemented by each controlled plant from Laboratory Work 1. */
class AbstractPlant {
public:
    virtual ~AbstractPlant() = default;

    /** @brief Advances the plant by one discrete step.
     *  @param control Control signal from the PID controller.
     *  @return Plant output after the step.
     */
    virtual double step(double control) = 0;
    /// Restores the model's initial state.
    virtual void reset() = 0;
    /// Returns the current output without advancing the model.
    virtual double currentOutput() const noexcept = 0;
    /// Returns the model description.
    virtual std::string description() const = 0;
};
