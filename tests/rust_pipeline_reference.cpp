#include "dsp/display_pipeline.h"

#include <cstring>
#include <iostream>
#include <vector>

int main()
{
    constexpr unsigned width = 320, height = 240;
    dsp::DisplayPipeline pipeline;
    for (const auto format : {retro::rgb1555, retro::xrgb8888, retro::rgb565})
    {
        const unsigned bpp = format == retro::xrgb8888 ? 4 : 2;
        const std::size_t pitch = width * bpp + 8;
        std::vector<uint8_t> pixels(pitch * height);
        for (unsigned y = 0; y < height; ++y)
            for (unsigned x = 0; x < width; ++x)
            {
                const unsigned r = (x * 7 + y * 13) & 255;
                const unsigned g = (x * 3 + y * 5) & 255;
                const unsigned b = (x * 11 + y * 17) & 255;
                auto *target = pixels.data() + y * pitch + x * bpp;
                if (format == retro::xrgb8888)
                {
                    const uint32_t pixel = (r << 16) | (g << 8) | b;
                    std::memcpy(target, &pixel, sizeof(pixel));
                }
                else
                {
                    const uint16_t pixel = format == retro::rgb565
                        ? ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)
                        : ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3);
                    std::memcpy(target, &pixel, sizeof(pixel));
                }
            }
        const auto &frame = pipeline.process(pixels.data(), width, height, pitch, format);
        std::cout.write(reinterpret_cast<const char *>(frame.data()), frame.size());
    }
    return std::cout ? 0 : 1;
}
