#pragma once
#include <array>
#include <cstdint>

namespace input
{

    // Values follow libretro joypad button IDs.
    enum Button : unsigned
    {
        cross = 0,
        square = 1,
        select = 2,
        start = 3,
        up = 4,
        down = 5,
        left = 6,
        right = 7,
        circle = 8,
        triangle = 9,
        l1 = 10,
        r1 = 11,
        l2 = 12,
        r2 = 13
    };

    class InputMapper
    {
    public:
        explicit InputMapper(float deadzone = 0.2f);
        void set_button(Button button, bool pressed);
        void set_touch(float x, float y, bool active);
        int16_t state(unsigned device, unsigned index, unsigned id) const;

    private:
        std::array<bool, 16> buttons_{};
        float deadzone_;
        float x_ = 0, y_ = 0;
    };

} // namespace input
