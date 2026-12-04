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
bool throws(auto&& fn) {
    try { fn(); } catch (const std::invalid_argument&) { return true; }
    return false;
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

        // Settings and frame validation must reject invalid input instead of
        // producing silently wrong frames.
        require(throws([] { dsp::DisplayPipeline p({0.0f, 1.0f, 0.0f, 0.0f}); }), "zero gamma rejected");
        require(throws([] { dsp::DisplayPipeline p({1.0f, -1.0f, 0.0f, 0.0f}); }), "negative contrast rejected");
        require(throws([] { dsp::DisplayPipeline p({1.0f, 1.0f, NAN, 0.0f}); }), "NaN brightness rejected");
        require(throws([] { dsp::DisplayPipeline p({1.0f, 1.0f, 0.0f, -0.5f}); }), "negative sharpen rejected");
        uint32_t px = 0;
        require(throws([&] { pipeline.process(nullptr, 1, 1, 4, retro::xrgb8888); }), "null frame rejected");
        require(throws([&] { pipeline.process(&px, 0, 1, 4, retro::xrgb8888); }), "zero width rejected");
        require(throws([&] { pipeline.process(&px, 2, 1, 4, retro::xrgb8888); }), "short pitch rejected");
        require(throws([&] { pipeline.process(&px, 1, 1, 4, static_cast<retro::PixelFormat>(7)); }), "bad format rejected");
        dsp::Frame overflow{};
        overflow[0] = 64;
        require(throws([&] { dsp::pack_6bit(overflow); }), "pack rejects out-of-range pixel");

        // 512x288 maps exactly 2x2 source blocks onto one output pixel: a
        // half-white image must produce a sharp horizontal boundary at row 72.
        std::vector<uint32_t> halves(512 * 288, 0);
        for (unsigned y = 0; y < 144; ++y)
            for (unsigned x = 0; x < 512; ++x) halves[y * 512 + x] = 0xffffff;
        const auto half_frame = pipeline.process(halves.data(), 512, 288, 512 * 4, retro::xrgb8888);
        for (unsigned y = 0; y < dsp::height; ++y)
            for (unsigned x = 0; x < dsp::width; ++x)
                require(half_frame[y * dsp::width + x] == (y < 72 ? 63 : 0), "box downscale block mapping");

        // Fractional scaling (320x240 -> 256x144) of a uniform image must stay
        // uniform up to one dither level.
        std::vector<uint32_t> uniform(320 * 240, 0x808080);
        const auto uniform_frame = pipeline.process(uniform.data(), 320, 240, 320 * 4, retro::xrgb8888);
        for (auto p : uniform_frame) require(p == 31 || p == 32, "fractional box resampling uniformity");

        // Contrast must push dark pixels down and bright pixels up around the
        // midpoint; brightness must lift uniformly.
        dsp::DisplayPipeline contrasty({1.0f, 2.0f, 0.0f, 0.0f});
        dsp::DisplayPipeline brightened({1.0f, 1.0f, 0.1f, 0.0f});
        const uint32_t dark = 0x404040, bright = 0xC0C0C0, mid = 0x808080;
        require(contrasty.process(&dark, 1, 1, 4, retro::xrgb8888)[0] <
                pipeline.process(&dark, 1, 1, 4, retro::xrgb8888)[0], "contrast darkens shadows");
        require(contrasty.process(&bright, 1, 1, 4, retro::xrgb8888)[0] >
                pipeline.process(&bright, 1, 1, 4, retro::xrgb8888)[0], "contrast brightens highlights");
        require(brightened.process(&mid, 1, 1, 4, retro::xrgb8888)[0] >
                pipeline.process(&mid, 1, 1, 4, retro::xrgb8888)[0], "brightness lifts output");

        // The unsharp mask must increase local contrast across an edge and
        // leave flat regions unchanged.
        std::vector<uint32_t> edge(256 * 144);
        for (unsigned y = 0; y < 144; ++y)
            for (unsigned x = 0; x < 256; ++x)
                edge[y * 256 + x] = (x < 128) ? 0x404040 : 0xC0C0C0;
        dsp::DisplayPipeline sharp({1.0f, 1.0f, 0.0f, 1.0f});
        const auto soft_frame = pipeline.process(edge.data(), 256, 144, 256 * 4, retro::xrgb8888);
        const auto sharp_frame = sharp.process(edge.data(), 256, 144, 256 * 4, retro::xrgb8888);
        auto column_mean = [](const dsp::Frame& f, unsigned x) {
            double m = 0;
            for (unsigned y = 0; y < dsp::height; ++y) m += f[y * dsp::width + x];
            return m / dsp::height;
        };
        require(column_mean(sharp_frame, 127) < column_mean(soft_frame, 127) - 1.0, "sharpen darkens dark edge side");
        require(column_mean(sharp_frame, 128) > column_mean(soft_frame, 128) + 1.0, "sharpen brightens bright edge side");
        require(std::abs(column_mean(sharp_frame, 64) - column_mean(soft_frame, 64)) < 1.0, "sharpen leaves flat regions");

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

        // Mapper validation and digital/analog conversion details.
        require(throws([] { input::InputMapper m(1.0f); }), "deadzone >= 1 rejected");
        require(throws([] { input::InputMapper m(-0.1f); }), "negative deadzone rejected");
        require(throws([] { input::InputMapper m(NAN); }), "NaN deadzone rejected");
        require(throws([&] { mapper.set_touch(NAN, 0.0f, true); }), "NaN touch rejected");
        require(throws([&] { mapper.set_button(static_cast<input::Button>(16), true); }), "invalid button rejected");
        mapper.set_button(input::cross, false);
        mapper.set_touch(1.0f, 0.0f, true);
        require(mapper.state(retro::device_joypad, 0, input::right) &&
                !mapper.state(retro::device_joypad, 0, input::up) &&
                !mapper.state(retro::device_joypad, 0, input::down), "cardinal direction exclusivity");
        require(mapper.state(retro::device_analog, 0, 0) > 32000 &&
                mapper.state(retro::device_analog, 0, 1) == 0, "full deflection after deadzone rescale");
        mapper.set_touch(0.25f, 0.0f, true);
        const auto small_x = mapper.state(retro::device_analog, 0, 0);
        require(small_x > 0 && small_x < 8000, "deadzone edge rescales to small deflection");
        require(mapper.state(retro::device_analog, 1, 0) == 0 &&
                mapper.state(2, 0, 0) == 0, "unsupported stick and device return 0");
        std::cout << "pipeline and input tests passed\n";
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
