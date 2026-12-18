#pragma once

#include <iosfwd>

class Model
{
public:
    virtual ~Model() = default;

    virtual double computeNext(
        double y,
        double yPrev,
        double yPrev2,
        double u,
        double dt
    ) const = 0;

    virtual const char* label() const = 0;

    virtual void writeLabel(std::ostream& os) const = 0;
};
