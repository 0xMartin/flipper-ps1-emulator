#include "dsp/display_pipeline.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <stdexcept>

namespace dsp
{
    namespace
    {
        float luminance(const uint8_t *row, unsigned x, retro::PixelFormat format)
        {
            float r, g, b;
            if (format == retro::xrgb8888)
            {
                uint32_t p;
                std::memcpy(&p, row + x * 4, sizeof(p));
                r = static_cast<float>((p >> 16) & 255) / 255.0f;
                g = static_cast<float>((p >> 8) & 255) / 255.0f;
                b = static_cast<float>(p & 255) / 255.0f;
            }
            else
            {
                uint16_t p;
                std::memcpy(&p, row + x * 2, sizeof(p));
                if (format == retro::rgb565)
                {
                    r = static_cast<float>((p >> 11) & 31) / 31.0f;
                    g = static_cast<float>((p >> 5) & 63) / 63.0f;
                }
                else
                {
                    r = static_cast<float>((p >> 10) & 31) / 31.0f;
                    g = static_cast<float>((p >> 5) & 31) / 31.0f;
                }
                b = static_cast<float>(p & 31) / 31.0f;
            }
            return 0.2126f * r + 0.7152f * g + 0.0722f * b;
        }
    }

    void validate_settings(const Settings &settings)
    {
        if (!std::isfinite(settings.gamma) || settings.gamma <= 0 ||
            !std::isfinite(settings.contrast) || settings.contrast < 0 ||
            !std::isfinite(settings.brightness) || !std::isfinite(settings.sharpen) ||
            settings.sharpen < 0)
        {
            throw std::invalid_argument("invalid display settings");
        }
    }

    DisplayPipeline::DisplayPipeline(Settings settings) : settings_(settings)
    {
        validate_settings(settings);
    }

    void DisplayPipeline::set_settings(Settings settings)
    {
        validate_settings(settings);
        settings_ = settings;
    }

    const Frame &DisplayPipeline::process(const void *pixels, unsigned sw, unsigned sh,
                                          std::size_t pitch, retro::PixelFormat format)
    {
        if (!pixels || !sw || !sh || sw > 16384 || sh > 16384 ||
            (format != retro::rgb1555 && format != retro::rgb565 && format != retro::xrgb8888) ||
            pitch < static_cast<std::size_t>(sw) * (format == retro::xrgb8888 ? 4 : 2))
        {
            throw std::invalid_argument("invalid video frame");
        }
        std::array<float, width * height> scaled{};
        const auto *source = static_cast<const uint8_t *>(pixels);
        for (unsigned y = 0; y < height; ++y)
        {
            const double y0 = static_cast<double>(y) * sh / height;
            const double y1 = static_cast<double>(y + 1) * sh / height;
            for (unsigned x = 0; x < width; ++x)
            {
                const double x0 = static_cast<double>(x) * sw / width;
                const double x1 = static_cast<double>(x + 1) * sw / width;
                double sum = 0;
                for (unsigned sy = static_cast<unsigned>(y0); sy < static_cast<unsigned>(std::ceil(y1)); ++sy)
                {
                    const double wy = std::min(y1, static_cast<double>(sy + 1)) - std::max(y0, static_cast<double>(sy));
                    for (unsigned sx = static_cast<unsigned>(x0); sx < static_cast<unsigned>(std::ceil(x1)); ++sx)
                    {
                        const double wx = std::min(x1, static_cast<double>(sx + 1)) - std::max(x0, static_cast<double>(sx));
                        sum += luminance(source + sy * pitch, sx, format) * wx * wy;
                    }
                }
                float value = static_cast<float>(sum / ((x1 - x0) * (y1 - y0)));
                value = std::pow(std::clamp(value, 0.0f, 1.0f), settings_.gamma);
                scaled[y * width + x] = std::clamp((value - 0.5f) * settings_.contrast + 0.5f + settings_.brightness, 0.0f, 1.0f);
            }
        }
        constexpr int bayer[4][4] = {{0, 8, 2, 10}, {12, 4, 14, 6}, {3, 11, 1, 9}, {15, 7, 13, 5}};
        for (unsigned y = 0; y < height; ++y)
        {
            for (unsigned x = 0; x < width; ++x)
            {
                float blur = 0;
                for (int dy = -1; dy <= 1; ++dy)
                {
                    for (int dx = -1; dx <= 1; ++dx)
                    {
                        const auto sx = static_cast<unsigned>(std::clamp(static_cast<int>(x) + dx, 0, static_cast<int>(width) - 1));
                        const auto sy = static_cast<unsigned>(std::clamp(static_cast<int>(y) + dy, 0, static_cast<int>(height) - 1));
                        blur += scaled[sy * width + sx];
                    }
                }
                const float center = scaled[y * width + x];
                const float value = std::clamp(center + settings_.sharpen * (center - blur / 9.0f), 0.0f, 1.0f);
                const float threshold = (static_cast<float>(bayer[y % 4][x % 4]) + 0.5f) / 16.0f;
                frame_[y * width + x] = static_cast<uint8_t>(std::min(63.0f, std::floor(value * 63.0f + threshold)));
            }
        }
        return frame_;
    }

    std::vector<uint8_t> pack_6bit(const Frame &frame)
    {
        std::vector<uint8_t> packed;
        packed.reserve(frame.size() * 3 / 4);
        for (std::size_t i = 0; i < frame.size(); i += 4)
        {
            if (frame[i] > 63 || frame[i + 1] > 63 || frame[i + 2] > 63 || frame[i + 3] > 63)
                throw std::invalid_argument("pixel exceeds 6 bits");
            const uint32_t word = (static_cast<uint32_t>(frame[i]) << 18) |
                                  (static_cast<uint32_t>(frame[i + 1]) << 12) |
                                  (static_cast<uint32_t>(frame[i + 2]) << 6) | frame[i + 3];
            packed.push_back(static_cast<uint8_t>(word >> 16));
            packed.push_back(static_cast<uint8_t>(word >> 8));
            packed.push_back(static_cast<uint8_t>(word));
        }
        return packed;
    }
} // namespace dsp
