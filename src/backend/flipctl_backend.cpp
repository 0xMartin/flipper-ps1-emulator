#include "backend/flipctl_backend.h"
#include <iostream>
#include <stdexcept>
#include <string>

namespace backend
{
    namespace
    {
        std::runtime_error sdl_error(const char *operation)
        {
            return std::runtime_error(std::string(operation) + ": " + SDL_GetError());
        }
    }

    FlipctlBackend::FlipctlBackend(bool audio_enabled) : audio_(audio_enabled)
    {
        if (SDL_Init(SDL_INIT_VIDEO | SDL_INIT_EVENTS | (audio_enabled ? SDL_INIT_AUDIO : 0)) != 0)
            throw sdl_error("SDL_Init");
        try
        {
            window_ = SDL_CreateWindow("PS1", SDL_WINDOWPOS_UNDEFINED, SDL_WINDOWPOS_UNDEFINED,
                                       dsp::width, dsp::height, SDL_WINDOW_SHOWN);
            if (!window_) throw sdl_error("SDL_CreateWindow");
            renderer_ = SDL_CreateRenderer(window_, -1, SDL_RENDERER_SOFTWARE);
            if (!renderer_) throw sdl_error("SDL_CreateRenderer");
            texture_ = SDL_CreateTexture(renderer_, SDL_PIXELFORMAT_ARGB8888,
                                         SDL_TEXTUREACCESS_STREAMING, dsp::width, dsp::height);
            if (!texture_) throw sdl_error("SDL_CreateTexture");
            if (!audio_enabled)
                std::cerr << "Audio disabled by --no-audio\n";
        }
        catch (...)
        {
            SDL_DestroyTexture(texture_);
            SDL_DestroyRenderer(renderer_);
            SDL_DestroyWindow(window_);
            SDL_Quit();
            throw;
        }
    }

    FlipctlBackend::~FlipctlBackend()
    {
        audio_.close();
        SDL_DestroyTexture(texture_);
        SDL_DestroyRenderer(renderer_);
        SDL_DestroyWindow(window_);
        SDL_Quit();
    }

    void FlipctlBackend::present(const dsp::Frame &frame)
    {
        std::array<uint32_t, dsp::width * dsp::height> pixels{};
        for (std::size_t i = 0; i < frame.size(); ++i)
        {
            const uint32_t gray = static_cast<uint32_t>(frame[i]) * 255 / 63;
            pixels[i] = 0xff000000u | (gray << 16) | (gray << 8) | gray;
        }
        if (SDL_UpdateTexture(texture_, nullptr, pixels.data(), dsp::width * sizeof(uint32_t)) != 0 ||
            SDL_RenderClear(renderer_) != 0 || SDL_RenderCopy(renderer_, texture_, nullptr, nullptr) != 0)
            throw sdl_error("SDL rendering");
        SDL_RenderPresent(renderer_);
    }

    void FlipctlBackend::configure(double sample_rate) { audio_.configure(sample_rate); }
    void FlipctlBackend::submit(const int16_t *samples, std::size_t frames) { audio_.submit(samples, frames); }

    bool FlipctlBackend::poll(input::InputMapper &mapper)
    {
        SDL_Event event;
        bool running = true;
        while (SDL_PollEvent(&event))
        {
            if (event.type == SDL_QUIT)
                running = false;
            else if (event.type == SDL_WINDOWEVENT && event.window.event == SDL_WINDOWEVENT_FOCUS_LOST)
                keys_.fill(false);
            else if (event.type == SDL_KEYDOWN || event.type == SDL_KEYUP)
            {
                const auto code = event.key.keysym.scancode;
                if (code > SDL_SCANCODE_UNKNOWN && code < SDL_NUM_SCANCODES)
                    keys_[code] = event.type == SDL_KEYDOWN;
                if (event.type == SDL_KEYDOWN && code == SDL_SCANCODE_BACKSPACE)
                    running = false;
            }
        }
        const bool modifier = keys_[SDL_SCANCODE_A];
        mapper.set_button(input::up, keys_[SDL_SCANCODE_UP]);
        mapper.set_button(input::down, keys_[SDL_SCANCODE_DOWN]);
        mapper.set_button(input::left, keys_[SDL_SCANCODE_LEFT]);
        mapper.set_button(input::right, keys_[SDL_SCANCODE_RIGHT]);
        mapper.set_button(input::cross, !modifier && keys_[SDL_SCANCODE_RETURN]);
        mapper.set_button(input::square, !modifier && keys_[SDL_SCANCODE_Z]);
        mapper.set_button(input::circle, !modifier && keys_[SDL_SCANCODE_X]);
        mapper.set_button(input::triangle, !modifier && keys_[SDL_SCANCODE_V]);
        mapper.set_button(input::start, !modifier && keys_[SDL_SCANCODE_B]);
        mapper.set_button(input::l1, modifier && keys_[SDL_SCANCODE_Z]);
        mapper.set_button(input::r1, modifier && keys_[SDL_SCANCODE_X]);
        mapper.set_button(input::l2, modifier && keys_[SDL_SCANCODE_V]);
        mapper.set_button(input::r2, modifier && keys_[SDL_SCANCODE_RETURN]);
        mapper.set_button(input::select, modifier && keys_[SDL_SCANCODE_B]);
        mapper.set_touch(0, 0, false);
        return running;
    }
}
