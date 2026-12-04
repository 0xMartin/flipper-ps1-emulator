#include "dsp/display_pipeline.h"
#include "input/input_mapper.h"
#include <cmath>
#include <iostream>
#include <stdexcept>
#include <vector>

namespace {
void require(bool condition, const char* message) {
    if (!condition) throw std::runtime_error(message);
}
}
int main() {
    try {
        dsp::DisplayPipeline pipeline({1.0f, 1.0f, 0.0f, 0.0f});
        for (auto format : {retro::rgb565, retro::rgb1555, retro::xrgb8888}) {
            uint32_t white = format == retro::rgb565 ? 0xffffu : format == retro::rgb1555 ? 0x7fffu : 0x00ffffffu;
            auto frame = pipeline.process(&white, 1, 1, format == retro::xrgb8888 ? 4 : 2, format);
            for (auto p : frame) require(p == 63, "white conversion");
            uint32_t black = 0;
            frame = pipeline.process(&black, 1, 1, format == retro::xrgb8888 ? 4 : 2, format);
            for (auto p : frame) require(p == 0, "black conversion");
        }
        const uint32_t padded[] = {0xff0000, 0, 0xffffff, 0};
        auto red = pipeline.process(padded, 1, 2, 8, retro::xrgb8888);
        require(red[0] >= 13 && red[0] <= 14 && red[(dsp::height - 1) * dsp::width] == 63,
                "red luminance and padded pitch");
        dsp::DisplayPipeline lifted({0.85f, 1.0f, 0.0f, 0.0f});
        const uint32_t gray = 0x404040;
        const auto unlifted = pipeline.process(&gray, 1, 1, 4, retro::xrgb8888);
        const auto enhanced = lifted.process(&gray, 1, 1, 4, retro::xrgb8888);
        require(enhanced[0] > unlifted[0], "gamma shadow lift");
        std::vector<uint32_t> stripes(512 * 288);
        for (unsigned y = 0; y < 288; ++y)
            for (unsigned x = 0; x < 512; ++x)
                stripes[y * 512 + x] = (x % 2) ? 0xffffff : 0;
        auto frame = pipeline.process(stripes.data(), 512, 288, 512 * 4, retro::xrgb8888);
        double mean = 0;
        for (auto p : frame) { require(p == 31 || p == 32, "box filtering and dithering"); mean += p; }
        require(std::abs(mean / frame.size() - 31.5) < 0.01, "dither mean");
        dsp::Frame packed_frame{};
        packed_frame[0] = 63; packed_frame[1] = 1; packed_frame[2] = 2; packed_frame[3] = 3;
        const auto packed = dsp::pack_6bit(packed_frame);
        require(packed.size() == 27648 && packed[0] == 0xfc && packed[1] == 0x10 && packed[2] == 0x83, "6-bit packing");
        input::InputMapper mapper(0.2f);
        mapper.set_touch(0.1f, 0.1f, true);
        require(!mapper.state(retro::device_joypad, 0, input::right), "deadzone");
        mapper.set_touch(0.8f, -0.8f, true);
        require(mapper.state(retro::device_joypad, 0, input::right) &&
                mapper.state(retro::device_joypad, 0, input::up), "diagonal");
        require(mapper.state(retro::device_analog, 0, 0) > 0 &&
                mapper.state(retro::device_analog, 0, 1) < 0, "analog axes");
        mapper.set_button(input::cross, true);
        mapper.set_touch(0, 0, false);
        require(mapper.state(retro::device_joypad, 0, input::cross) &&
                !mapper.state(retro::device_joypad, 0, input::up), "button and release");
        std::cout << "pipeline and input tests passed\n";
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
