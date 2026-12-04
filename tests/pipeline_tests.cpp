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

        // Bit-exact pack round trip across all 64 levels.
        dsp::Frame pattern{};
        for (std::size_t i = 0; i < pattern.size(); ++i) pattern[i] = static_cast<uint8_t>(i % 64);
        const auto bytes = dsp::pack_6bit(pattern);
        require(bytes.size() == pattern.size() * 3 / 4, "packed size");
        for (std::size_t i = 0; i < pattern.size(); i += 4) {
            const std::size_t o = i / 4 * 3;
            const uint32_t word = (static_cast<uint32_t>(bytes[o]) << 16) |
                                  (static_cast<uint32_t>(bytes[o + 1]) << 8) | bytes[o + 2];
            require(((word >> 18) & 63) == pattern[i] && ((word >> 12) & 63) == pattern[i + 1] &&
                    ((word >> 6) & 63) == pattern[i + 2] && (word & 63) == pattern[i + 3],
                    "pack round trip");
        }

        // Luminance weights must order green > red > blue at Rec. 709 levels.
        const uint32_t pure_green = 0x00ff00, pure_blue = 0x0000ff;
        const auto green_frame = pipeline.process(&pure_green, 1, 1, 4, retro::xrgb8888);
        const auto blue_frame = pipeline.process(&pure_blue, 1, 1, 4, retro::xrgb8888);
        require(green_frame[0] >= 45 && green_frame[0] <= 46, "green luminance weight");
        require(blue_frame[0] >= 4 && blue_frame[0] <= 5, "blue luminance weight");
        require(green_frame[0] > red[0] && red[0] > blue_frame[0], "luminance channel ordering");

        // Full green must decode identically from RGB565 and RGB1555, and the
        // unused top bit of RGB1555 must be ignored.
        uint16_t green565 = 0x07e0, green1555 = 0x03e0, top1555 = 0x8000;
        const auto g565 = pipeline.process(&green565, 1, 1, 2, retro::rgb565);
        const auto g1555 = pipeline.process(&green1555, 1, 1, 2, retro::rgb1555);
        require(g565[0] == g1555[0] && g565[0] >= 45, "565/1555 green equivalence");
        const auto masked = pipeline.process(&top1555, 1, 1, 2, retro::rgb1555);
        for (auto p : masked) require(p == 0, "RGB1555 top bit ignored");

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

        // Gamma above 1 must darken midtones; extreme adjustments must clamp
        // into the valid 0..63 range instead of wrapping.
        dsp::DisplayPipeline darkened({2.0f, 1.0f, 0.0f, 0.0f});
        require(darkened.process(&mid, 1, 1, 4, retro::xrgb8888)[0] <
                pipeline.process(&mid, 1, 1, 4, retro::xrgb8888)[0], "gamma above 1 darkens midtones");
        dsp::DisplayPipeline blown({1.0f, 1.0f, 10.0f, 0.0f});
        dsp::DisplayPipeline crushed({1.0f, 1000.0f, 0.0f, 0.0f});
        for (auto p : blown.process(&mid, 1, 1, 4, retro::xrgb8888)) require(p == 63, "brightness clamps high");
        for (auto p : crushed.process(&dark, 1, 1, 4, retro::xrgb8888)) require(p == 0, "contrast clamps low");
        for (auto p : crushed.process(&bright, 1, 1, 4, retro::xrgb8888)) require(p == 63, "contrast clamps high");

        // Processing must be deterministic.
        const auto first_run = pipeline.process(&mid, 1, 1, 4, retro::xrgb8888);
        const auto second_run = pipeline.process(&mid, 1, 1, 4, retro::xrgb8888);
        require(first_run == second_run, "deterministic processing");

        // Ordered dithering of uniform mid gray must distribute exactly 10 high
        // and 6 low pixels in every 4x4 Bayer tile.
        for (unsigned ty = 0; ty < dsp::height; ty += 4)
            for (unsigned tx = 0; tx < dsp::width; tx += 4) {
                int highs = 0;
                for (unsigned y = ty; y < ty + 4; ++y)
                    for (unsigned x = tx; x < tx + 4; ++x)
                        highs += first_run[y * dsp::width + x] == 32;
                require(highs == 10, "ordered dither tile distribution");
            }

        // The exact canonical 4x4 Bayer pattern: for gray 127 each tile must
        // raise precisely the positions whose matrix entry is 10 or higher.
        const uint32_t gray127 = 0x7f7f7f;
        const auto bayer_frame = pipeline.process(&gray127, 1, 1, 4, retro::xrgb8888);
        constexpr int canonical[4][4] = {{0, 8, 2, 10}, {12, 4, 14, 6}, {3, 11, 1, 9}, {15, 7, 13, 5}};
        for (unsigned y = 0; y < 4; ++y)
            for (unsigned x = 0; x < 4; ++x)
                require(bayer_frame[y * dsp::width + x] == (canonical[y][x] >= 10 ? 32 : 31),
                        "canonical Bayer tile pattern");

        // Maximum PCSX-ReARMed geometry (1024x512) must process correctly.
        std::vector<uint32_t> large(1024 * 512, 0xffffff);
        for (auto p : pipeline.process(large.data(), 1024, 512, 1024 * 4, retro::xrgb8888))
            require(p == 63, "maximum core geometry");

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

        // Every virtual button must be independent of the others.
        mapper.set_touch(0, 0, false);
        for (unsigned id = 0; id < 14; ++id) {
            mapper.set_button(static_cast<input::Button>(id), true);
            for (unsigned other = 0; other < 14; ++other)
                require(mapper.state(retro::device_joypad, 0, other) == (other == id ? 1 : 0),
                        "independent buttons");
            mapper.set_button(static_cast<input::Button>(id), false);
        }

        // 8-way sector conversion: shallow angles map to one direction,
        // steep angles to a diagonal, mirrored for negative axes.
        mapper.set_touch(1.0f, 0.3f, true);
        require(mapper.state(retro::device_joypad, 0, input::right) &&
                !mapper.state(retro::device_joypad, 0, input::down), "shallow angle single direction");
        mapper.set_touch(1.0f, 0.6f, true);
        require(mapper.state(retro::device_joypad, 0, input::right) &&
                mapper.state(retro::device_joypad, 0, input::down), "steep angle diagonal");
        mapper.set_touch(-1.0f, -0.6f, true);
        require(mapper.state(retro::device_joypad, 0, input::left) &&
                mapper.state(retro::device_joypad, 0, input::up) &&
                !mapper.state(retro::device_joypad, 0, input::right) &&
                !mapper.state(retro::device_joypad, 0, input::down), "mirrored diagonal");

        // Out-of-range touch input must clamp, and releasing must zero analog.
        mapper.set_touch(5.0f, 0.0f, true);
        require(mapper.state(retro::device_analog, 0, 0) > 32000, "touch clamps to full deflection");
        mapper.set_touch(0.5f, 0.5f, false);
        require(mapper.state(retro::device_analog, 0, 0) == 0 &&
                mapper.state(retro::device_analog, 0, 1) == 0, "release zeroes analog");
        std::cout << "pipeline and input tests passed\n";
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
