#include "input/input_mapper.h"
#include "core/libretro_abi.h"
#include <algorithm>
#include <cmath>
#include <stdexcept>

namespace input {

InputMapper::InputMapper(float deadzone) : deadzone_(deadzone) {
    if (!std::isfinite(deadzone) || deadzone < 0 || deadzone >= 1)
        throw std::invalid_argument("deadzone must be in [0, 1)");
}

void InputMapper::set_button(Button button, bool pressed) {
    if (static_cast<unsigned>(button) >= buttons_.size())
        throw std::invalid_argument("invalid button");
    buttons_[button] = pressed;
}

void InputMapper::set_touch(float x, float y, bool active) {
    if (!std::isfinite(x) || !std::isfinite(y))
        throw std::invalid_argument("invalid touch position");
    x_ = active ? std::clamp(x, -1.0f, 1.0f) : 0;
    y_ = active ? std::clamp(y, -1.0f, 1.0f) : 0;
    const float magnitude = std::hypot(x_, y_);
    if (magnitude <= deadzone_) {
        x_ = y_ = 0;
    } else {
        const float scale = (std::min(magnitude, 1.0f) - deadzone_) / ((1.0f - deadzone_) * magnitude);
        x_ *= scale;
        y_ *= scale;
    }
}

int16_t InputMapper::state(unsigned device, unsigned index, unsigned id) const {
    if (device == retro::device_joypad && index == 0 && id < buttons_.size()) {
        bool pressed = buttons_[id];
        constexpr float diagonal = 0.41421356f;
        if (id == left) pressed = pressed || (x_ < 0 && -x_ > std::abs(y_) * diagonal);
        if (id == right) pressed = pressed || (x_ > 0 && x_ > std::abs(y_) * diagonal);
        if (id == up) pressed = pressed || (y_ < 0 && -y_ > std::abs(x_) * diagonal);
        if (id == down) pressed = pressed || (y_ > 0 && y_ > std::abs(x_) * diagonal);
        return pressed ? 1 : 0;
    }
    if (device == retro::device_analog && index == 0 && id < 2)
        return static_cast<int16_t>((id == 0 ? x_ : y_) * 32767);
    return 0;
}

} // namespace input
