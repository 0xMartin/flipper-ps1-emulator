#pragma once
#include "backend/backend.h"
#include <SDL.h>

namespace backend
{
    
    class SimulatorBackend final : public Backend
    {
    public:
        SimulatorBackend();
        ~SimulatorBackend() override;
        void present(const dsp::Frame &frame) override;
        void configure(double sample_rate) override;
        void submit(const int16_t *samples, std::size_t frames) override;
        bool poll(input::InputMapper &mapper) override;

    private:
        void render();
        SDL_Window *window_ = nullptr;
        SDL_Renderer *renderer_ = nullptr;
        SDL_Texture *texture_ = nullptr;
        SDL_AudioDeviceID audio_ = 0;
        int sample_rate_ = 0;
        bool amber_ = true;
        bool real_size_ = false;
        bool has_frame_ = false;
        bool dragging_ = false;
        float touch_x_ = 0, touch_y_ = 0;
    };

} // namespace backend
