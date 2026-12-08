#include "backend/sdl_audio.h"
#include <cmath>
#include <iostream>
#include <limits>
#include <stdexcept>
#include <string>

namespace backend
{
    SdlAudio::~SdlAudio() { close(); }

    void SdlAudio::close()
    {
        if (device_)
            SDL_CloseAudioDevice(device_);
        device_ = 0;
        sample_rate_ = 0;
    }

    void SdlAudio::configure(double sample_rate)
    {
        if (!std::isfinite(sample_rate) || sample_rate < 1000 || sample_rate > 384000)
            throw std::runtime_error("invalid core audio sample rate");
        if (!enabled_)
            return;
        const int rate = static_cast<int>(std::lround(sample_rate));
        if (device_ && rate == sample_rate_)
            return;
        close();
        SDL_AudioSpec desired{};
        desired.freq = rate;
        desired.format = AUDIO_S16SYS;
        desired.channels = 2;
        desired.samples = 1024;
        device_ = SDL_OpenAudioDevice(nullptr, 0, &desired, nullptr, 0);
        if (!device_)
            throw std::runtime_error(std::string("SDL_OpenAudioDevice: ") + SDL_GetError());
        sample_rate_ = rate;
        SDL_PauseAudioDevice(device_, 0);
    }

    void SdlAudio::submit(const int16_t *samples, std::size_t frames)
    {
        if (!samples && frames)
            throw std::runtime_error("invalid audio samples");
        if (frames > std::numeric_limits<Uint32>::max() / (2 * sizeof(int16_t)))
            throw std::runtime_error("audio batch too large");
        if (!enabled_)
            return;
        if (!device_)
            throw std::runtime_error("audio submitted before configuration");
        if (SDL_GetQueuedAudioSize(device_) > static_cast<Uint32>(sample_rate_))
        {
            SDL_ClearQueuedAudio(device_);
            std::cerr << "Audio queue overrun; discarded buffered audio\n";
        }
        if (frames && SDL_QueueAudio(device_, samples, static_cast<Uint32>(frames * 2 * sizeof(int16_t))) != 0)
            throw std::runtime_error(std::string("SDL_QueueAudio: ") + SDL_GetError());
    }
}
