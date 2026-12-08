#pragma once
#include <SDL.h>
#include <cstddef>
#include <cstdint>

namespace backend
{
    class SdlAudio
    {
    public:
        explicit SdlAudio(bool enabled = true) : enabled_(enabled) {}
        ~SdlAudio();
        void configure(double sample_rate);
        void submit(const int16_t *samples, std::size_t frames);
        void close();

    private:
        bool enabled_;
        SDL_AudioDeviceID device_ = 0;
        int sample_rate_ = 0;
    };
}
