#pragma once
#include "backend/backend.h"
#include "backend/sdl_audio.h"
#include <SDL.h>
#include <array>

namespace backend
{
    class FlipctlBackend final : public Backend
    {
    public:
        explicit FlipctlBackend(bool audio_enabled = true);
        ~FlipctlBackend() override;
        void present(const dsp::Frame &frame) override;
        void configure(double sample_rate) override;
        void submit(const int16_t *samples, std::size_t frames) override;
        bool poll(input::InputMapper &mapper) override;

    private:
        SDL_Window *window_ = nullptr;
        SDL_Renderer *renderer_ = nullptr;
        SDL_Texture *texture_ = nullptr;
        SdlAudio audio_;
        std::array<bool, SDL_NUM_SCANCODES> keys_{};
    };
}
