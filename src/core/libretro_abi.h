#pragma once

#include <cstddef>
#include <cstdint>

// Minimal ABI declarations for the subset of libretro used by this frontend.
namespace retro
{
    constexpr unsigned api_version = 1;
    constexpr unsigned device_joypad = 1;
    constexpr unsigned device_analog = 5;
    constexpr unsigned memory_save_ram = 0;
    constexpr unsigned experimental = 0x10000;

    enum PixelFormat
    {
        rgb1555 = 0,
        xrgb8888 = 1,
        rgb565 = 2
    };

    struct GameInfo
    {
        const char *path;
        const void *data;
        std::size_t size;
        const char *meta;
    };

    struct SystemInfo
    {
        const char *library_name;
        const char *library_version;
        const char *valid_extensions;
        bool need_fullpath;
        bool block_extract;
    };

    struct Geometry
    {
        unsigned base_width, base_height, max_width, max_height;
        float aspect_ratio;
    };

    struct Timing
    {
        double fps, sample_rate;
    };

    struct AvInfo
    {
        Geometry geometry;
        Timing timing;
    };

    struct Variable
    {
        const char *key;
        const char *value;
    };

    struct Message
    {
        const char *msg;
        unsigned frames;
    };

    using Environment = bool (*)(unsigned, void *);
    using Video = void (*)(const void *, unsigned, unsigned, std::size_t);
    using Audio = void (*)(int16_t, int16_t);
    using AudioBatch = std::size_t (*)(const int16_t *, std::size_t);
    using InputPoll = void (*)();
    using InputState = int16_t (*)(unsigned, unsigned, unsigned, unsigned);
    
} // namespace retro
