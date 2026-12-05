#pragma once
#include "backend/backend.h"
#include <SDL.h>
#include <functional>

namespace backend
{
    
    class SimulatorBackend final : public Backend
    {
    public:
        explicit SimulatorBackend(dsp::Settings settings = {});
        ~SimulatorBackend() override;
        void present(const dsp::Frame &frame) override;
        void configure(double sample_rate) override;
        void submit(const int16_t *samples, std::size_t frames) override;
        bool poll(input::InputMapper &mapper) override;
        void set_settings_handler(std::function<void(dsp::Settings)> handler);

    private:
        void render();
        void update_texture();
        void handle_click(int x, int y, bool &running);
        SDL_Window *window_ = nullptr;
        SDL_Renderer *renderer_ = nullptr;
        SDL_Texture *texture_ = nullptr;
        SDL_AudioDeviceID audio_ = 0;
        int sample_rate_ = 0;
        bool amber_ = true;
        bool real_size_ = false;
        bool has_frame_ = false;
        bool dialog_open_ = false;
        dsp::Frame last_frame_{};
        dsp::Settings settings_;
        dsp::Settings draft_;
        std::function<void(dsp::Settings)> settings_handler_;
        bool dragging_ = false;
        float touch_x_ = 0, touch_y_ = 0;
    };

} // namespace backend
