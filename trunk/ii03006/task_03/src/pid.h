#pragma once

/**
 * Parameters of a discrete incremental PID controller.
 */
struct PidConfig
{
    double kp;
    double ki;
    double kd;
    double dt;
    double minControl;
    double maxControl;
};

/**
 * Discrete PID controller using the velocity form.
 *
 * The controller limits the actuator output and prevents further movement
 * into a saturated limit, which provides a simple anti-windup mechanism.
 */
class PidController
{
public:
    explicit PidController(const PidConfig& config);

    double update(double setpoint, double measurement);
    void reset();
    double output() const;

private:
    PidConfig config_;
    double previousError_{};
    double secondPreviousError_{};
    double output_{};
};
