#include "backend/simulator_backend.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <iostream>
#include <limits>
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

    SimulatorBackend::SimulatorBackend()
    {
        if (SDL_Init(SDL_INIT_VIDEO | SDL_INIT_AUDIO | SDL_INIT_EVENTS) != 0)
            throw sdl_error("SDL_Init");
        try
        {
            SDL_SetHint(SDL_HINT_RENDER_SCALE_QUALITY, "0");
            window_ = SDL_CreateWindow("Flipper One PS1 simulator", SDL_WINDOWPOS_CENTERED,
                                       SDL_WINDOWPOS_CENTERED, dsp::width * 4, dsp::height * 4, SDL_WINDOW_SHOWN);
            if (!window_)
                throw sdl_error("SDL_CreateWindow");
            renderer_ = SDL_CreateRenderer(window_, -1, SDL_RENDERER_ACCELERATED);
            if (!renderer_)
                renderer_ = SDL_CreateRenderer(window_, -1, SDL_RENDERER_SOFTWARE);
            if (!renderer_)
                throw sdl_error("SDL_CreateRenderer");
            if (SDL_RenderSetLogicalSize(renderer_, dsp::width, dsp::height) != 0)
                throw sdl_error("SDL_RenderSetLogicalSize");
            texture_ = SDL_CreateTexture(renderer_, SDL_PIXELFORMAT_ARGB8888,
                                         SDL_TEXTUREACCESS_STREAMING, dsp::width, dsp::height);
            if (!texture_)
                throw sdl_error("SDL_CreateTexture");
        }
        catch (...)
        {
            if (texture_)
                SDL_DestroyTexture(texture_);
            if (renderer_)
                SDL_DestroyRenderer(renderer_);
            if (window_)
                SDL_DestroyWindow(window_);
            SDL_Quit();
            throw;
        }
    }

    SimulatorBackend::~SimulatorBackend()
    {
        if (audio_)
            SDL_CloseAudioDevice(audio_);
        SDL_DestroyTexture(texture_);
        SDL_DestroyRenderer(renderer_);
        SDL_DestroyWindow(window_);
        SDL_Quit();
    }

    void SimulatorBackend::present(const dsp::Frame &frame)
    {
        std::array<uint32_t, dsp::width * dsp::height> pixels{};
        for (std::size_t i = 0; i < frame.size(); ++i)
        {
            const unsigned level = frame[i];
            const unsigned r = amber_ ? 18 + (255 - 18) * level / 63 : 255 * level / 63;
            const unsigned g = amber_ ? 8 + (136 - 8) * level / 63 : r;
            const unsigned b = amber_ ? 0 : r;
            pixels[i] = 0xff000000u | (r << 16) | (g << 8) | b;
        }
        if (SDL_UpdateTexture(texture_, nullptr, pixels.data(), dsp::width * sizeof(uint32_t)) != 0)
            throw sdl_error("SDL rendering");
        has_frame_ = true;
        render();
    }

    void SimulatorBackend::render()
    {
        if (SDL_RenderClear(renderer_) != 0 || SDL_RenderCopy(renderer_, texture_, nullptr, nullptr) != 0)
            throw sdl_error("SDL rendering");
        SDL_RenderPresent(renderer_);
    }

    void SimulatorBackend::configure(double sample_rate)
    {
        if (!std::isfinite(sample_rate) || sample_rate < 1000 || sample_rate > 384000)
            throw std::runtime_error("invalid core audio sample rate");
        const int rate = static_cast<int>(std::lround(sample_rate));
        if (audio_ && rate == sample_rate_)
            return;
        if (audio_)
        {
            SDL_CloseAudioDevice(audio_);
            audio_ = 0;
        }
        SDL_AudioSpec desired{};
        desired.freq = rate;
        desired.format = AUDIO_S16SYS;
        desired.channels = 2;
        desired.samples = 1024;
        audio_ = SDL_OpenAudioDevice(nullptr, 0, &desired, nullptr, 0);
        if (!audio_)
            throw sdl_error("SDL_OpenAudioDevice");
        sample_rate_ = rate;
        SDL_PauseAudioDevice(audio_, 0);
    }

    void SimulatorBackend::submit(const int16_t *samples, std::size_t frames)
    {
        if (!audio_)
            throw std::runtime_error("audio submitted before configuration");
        if (!samples && frames)
            throw std::runtime_error("invalid audio samples");
        if (frames > std::numeric_limits<Uint32>::max() / (2 * sizeof(int16_t)))
            throw std::runtime_error("audio batch too large");
        // Drop excess queued audio rather than allowing latency to grow without bound.
        if (SDL_GetQueuedAudioSize(audio_) > static_cast<Uint32>(sample_rate_ * 4 / 4))
        {
            SDL_ClearQueuedAudio(audio_);
            std::cerr << "Audio queue overrun; discarded buffered audio\n";
        }
        if (frames && SDL_QueueAudio(audio_, samples, static_cast<Uint32>(frames * 2 * sizeof(int16_t))) != 0)
            throw sdl_error("SDL_QueueAudio");
    }

    bool SimulatorBackend::poll(input::InputMapper &mapper)
    {
        SDL_Event event;
        bool running = true;
        while (SDL_PollEvent(&event))
        {
            if (event.type == SDL_QUIT)
                running = false;
            if (event.type == SDL_KEYDOWN && !event.key.repeat)
            {
                if (event.key.keysym.sym == SDLK_ESCAPE)
                    running = false;
                if (event.key.keysym.sym == SDLK_F1)
                    amber_ = !amber_;
                if (event.key.keysym.sym == SDLK_F2)
                {
                    real_size_ = !real_size_;
                    const int scale = real_size_ ? 1 : 4;
                    SDL_SetWindowSize(window_, dsp::width * scale, dsp::height * scale);
                    if (has_frame_)
                        render();
                }
            }
            if (event.type == SDL_MOUSEBUTTONDOWN && event.button.button == SDL_BUTTON_LEFT)
            {
                dragging_ = true;
                touch_x_ = touch_y_ = 0;
            }
            if (event.type == SDL_MOUSEBUTTONUP && event.button.button == SDL_BUTTON_LEFT)
            {
                dragging_ = false;
                touch_x_ = touch_y_ = 0;
            }
            if (event.type == SDL_MOUSEMOTION && dragging_)
            {
                touch_x_ = std::clamp(touch_x_ + event.motion.xrel / 100.0f, -1.0f, 1.0f);
                touch_y_ = std::clamp(touch_y_ + event.motion.yrel / 100.0f, -1.0f, 1.0f);
            }
            if (event.type == SDL_WINDOWEVENT && event.window.event == SDL_WINDOWEVENT_FOCUS_LOST)
            {
                dragging_ = false;
                touch_x_ = touch_y_ = 0;
            }
        }
        const auto *keys = SDL_GetKeyboardState(nullptr);
        const std::array<std::pair<input::Button, SDL_Scancode>, 14> bindings{{{input::up, SDL_SCANCODE_UP}, {input::down, SDL_SCANCODE_DOWN}, {input::left, SDL_SCANCODE_LEFT}, {input::right, SDL_SCANCODE_RIGHT}, {input::cross, SDL_SCANCODE_Z}, {input::circle, SDL_SCANCODE_X}, {input::square, SDL_SCANCODE_A}, {input::triangle, SDL_SCANCODE_S}, {input::l1, SDL_SCANCODE_Q}, {input::r1, SDL_SCANCODE_W}, {input::l2, SDL_SCANCODE_1}, {input::r2, SDL_SCANCODE_2}, {input::start, SDL_SCANCODE_RETURN}, {input::select, SDL_SCANCODE_BACKSPACE}}};
        for (const auto &[button, key] : bindings)
            mapper.set_button(button, keys[key] != 0);
        mapper.set_touch(touch_x_, touch_y_, dragging_);
        return running;
    }
    
} // namespace backend
