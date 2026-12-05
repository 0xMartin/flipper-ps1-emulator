#pragma once

#include "core/libretro_abi.h"
#include <array>
#include <cstddef>
#include <cstdint>
#include <vector>

namespace dsp
{
    constexpr unsigned width = 256;
    constexpr unsigned height = 144;
    using Frame = std::array<uint8_t, width * height>;

    struct Settings
    {
        float gamma = 0.85f;
        float contrast = 1.08f;
        float brightness = 0.025f;
        float sharpen = 0.35f;
    };

    void validate_settings(const Settings &settings);

    class DisplayPipeline
    {
    public:
        explicit DisplayPipeline(Settings settings = {});
        void set_settings(Settings settings);
        const Frame &process(const void *pixels, unsigned source_width, unsigned source_height,
                             std::size_t pitch, retro::PixelFormat format);

    private:
        Settings settings_;
        Frame frame_{};
    };

    // Four pixels are stored in three bytes, most significant bits first.
    std::vector<uint8_t> pack_6bit(const Frame &frame);
} // namespace dsp
