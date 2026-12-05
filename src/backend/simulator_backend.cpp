#include "backend/simulator_backend.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <iostream>
#include <iomanip>
#include <limits>
#include <locale>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>

namespace backend
{

    namespace
    {
        constexpr int menu_height = 18;
        constexpr int window_height = dsp::height + menu_height;

        std::runtime_error sdl_error(const char *operation)
        {
            return std::runtime_error(std::string(operation) + ": " + SDL_GetError());
        }

        void rectangle(SDL_Renderer *renderer, SDL_Rect rect, Uint8 r, Uint8 g, Uint8 b)
        {
            if (SDL_SetRenderDrawColor(renderer, r, g, b, 255) != 0 ||
                SDL_RenderFillRect(renderer, &rect) != 0)
                throw sdl_error("SDL menu rendering");
        }

        void text(SDL_Renderer *renderer, int x, int y, const std::string &value)
        {
            // Five vertical columns per glyph, least significant bit at the top.
            constexpr std::array<std::array<Uint8, 5>, 36> glyphs{{
                {{126,17,17,17,126}}, {{127,73,73,73,54}}, {{62,65,65,65,34}},
                {{127,65,65,34,28}}, {{127,73,73,73,65}}, {{127,9,9,9,1}},
                {{62,65,73,73,122}}, {{127,8,8,8,127}}, {{0,65,127,65,0}},
                {{32,64,65,63,1}}, {{127,8,20,34,65}}, {{127,64,64,64,64}},
                {{127,2,12,2,127}}, {{127,4,8,16,127}}, {{62,65,65,65,62}},
                {{127,9,9,9,6}}, {{62,65,81,33,94}}, {{127,9,25,41,70}},
                {{70,73,73,73,49}}, {{1,1,127,1,1}}, {{63,64,64,64,63}},
                {{31,32,64,32,31}}, {{63,64,56,64,63}}, {{99,20,8,20,99}},
                {{7,8,112,8,7}}, {{97,81,73,69,67}},
                {{62,81,73,69,62}}, {{0,66,127,64,0}}, {{98,81,73,73,70}},
                {{34,65,73,73,54}}, {{24,20,18,127,16}}, {{39,69,69,69,57}},
                {{60,74,73,73,48}}, {{1,113,9,5,3}}, {{54,73,73,73,54}},
                {{6,73,73,41,30}}
            }};
            if (SDL_SetRenderDrawColor(renderer, 245, 240, 230, 255) != 0)
                throw sdl_error("SDL menu text");
            for (char ch : value)
            {
                std::array<Uint8, 5> columns{};
                if (ch >= 'A' && ch <= 'Z') columns = glyphs[static_cast<std::size_t>(ch - 'A')];
                else if (ch >= '0' && ch <= '9') columns = glyphs[26 + static_cast<std::size_t>(ch - '0')];
                else if (ch == '-') columns = {{8,8,8,8,8}};
                else if (ch == '+') columns = {{8,8,62,8,8}};
                else if (ch == '.') columns = {{0,96,96,0,0}};
                for (int col = 0; col < 5; ++col)
                    for (int row = 0; row < 7; ++row)
                        if ((columns[col] >> row) & 1)
                            if (SDL_RenderDrawPoint(renderer, x + col, y + row) != 0)
                                throw sdl_error("SDL menu text");
                x += 6;
            }
        }

        std::string number(float value)
        {
            std::ostringstream stream;
            stream.imbue(std::locale::classic());
            stream << std::fixed << std::setprecision(3) << value;
            return stream.str();
        }
    }

    SimulatorBackend::SimulatorBackend(dsp::Settings settings) : settings_(settings), draft_(settings)
    {
        if (SDL_Init(SDL_INIT_VIDEO | SDL_INIT_AUDIO | SDL_INIT_EVENTS) != 0)
            throw sdl_error("SDL_Init");
        try
        {
            SDL_SetHint(SDL_HINT_RENDER_SCALE_QUALITY, "0");
            window_ = SDL_CreateWindow("Flipper One PS1 simulator", SDL_WINDOWPOS_CENTERED,
                                       SDL_WINDOWPOS_CENTERED, dsp::width * 4, window_height * 4, SDL_WINDOW_SHOWN);
            if (!window_)
                throw sdl_error("SDL_CreateWindow");
            renderer_ = SDL_CreateRenderer(window_, -1, SDL_RENDERER_ACCELERATED);
            if (!renderer_)
                renderer_ = SDL_CreateRenderer(window_, -1, SDL_RENDERER_SOFTWARE);
            if (!renderer_)
                throw sdl_error("SDL_CreateRenderer");
            if (SDL_RenderSetLogicalSize(renderer_, dsp::width, window_height) != 0)
                throw sdl_error("SDL_RenderSetLogicalSize");
            texture_ = SDL_CreateTexture(renderer_, SDL_PIXELFORMAT_ARGB8888,
                                         SDL_TEXTUREACCESS_STREAMING, dsp::width, dsp::height);
            if (!texture_)
                throw sdl_error("SDL_CreateTexture");
            render();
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
        last_frame_ = frame;
        has_frame_ = true;
        update_texture();
        render();
    }

    void SimulatorBackend::update_texture()
    {
        std::array<uint32_t, dsp::width * dsp::height> pixels{};
        for (std::size_t i = 0; i < last_frame_.size(); ++i)
        {
            const unsigned level = last_frame_[i];
            const unsigned r = amber_ ? 18 + (255 - 18) * level / 63 : 255 * level / 63;
            const unsigned g = amber_ ? 8 + (136 - 8) * level / 63 : r;
            const unsigned b = amber_ ? 0 : r;
            pixels[i] = 0xff000000u | (r << 16) | (g << 8) | b;
        }
        if (SDL_UpdateTexture(texture_, nullptr, pixels.data(), dsp::width * sizeof(uint32_t)) != 0)
            throw sdl_error("SDL rendering");
    }

    void SimulatorBackend::render()
    {
        if (SDL_SetRenderDrawColor(renderer_, 0, 0, 0, 255) != 0 || SDL_RenderClear(renderer_) != 0)
            throw sdl_error("SDL rendering");
        SDL_Rect image{0, menu_height, static_cast<int>(dsp::width), static_cast<int>(dsp::height)};
        if (has_frame_ && SDL_RenderCopy(renderer_, texture_, nullptr, &image) != 0)
            throw sdl_error("SDL rendering");
        rectangle(renderer_, {0, 0, 256, menu_height}, 38, 40, 45);
        rectangle(renderer_, {0, 0, 50, 17}, 67, 69, 76);
        rectangle(renderer_, {51, 0, 64, 17}, 67, 69, 76);
        rectangle(renderer_, {116, 0, 79, 17}, 67, 69, 76);
        rectangle(renderer_, {196, 0, 60, 17}, 67, 69, 76);
        text(renderer_, 4, 5, real_size_ ? "1X SIZE" : "4X SIZE");
        text(renderer_, 55, 5, amber_ ? "AMBER" : "MONO");
        text(renderer_, 120, 5, "DISPLAY");
        text(renderer_, 200, 5, "EXIT");
        if (dialog_open_)
        {
            rectangle(renderer_, {8, 22, 240, 136}, 32, 34, 39);
            text(renderer_, 16, 27, "DISPLAY SETTINGS");
            const std::array<std::string, 4> names{{"GAMMA", "CONTRAST", "BRIGHTNESS", "SHARPEN"}};
            const std::array<float, 4> values{{draft_.gamma, draft_.contrast, draft_.brightness, draft_.sharpen}};
            for (int i = 0; i < 4; ++i)
            {
                const int y = 41 + i * 20;
                text(renderer_, 16, y + 4, names[i]);
                text(renderer_, 95, y + 4, number(values[i]));
                rectangle(renderer_, {165, y, 27, 16}, 78, 80, 87);
                rectangle(renderer_, {204, y, 27, 16}, 78, 80, 87);
                text(renderer_, 176, y + 4, "-");
                text(renderer_, 215, y + 4, "+");
            }
            rectangle(renderer_, {16, 126, 80, 24}, 53, 105, 71);
            rectangle(renderer_, {130, 126, 100, 24}, 95, 65, 65);
            text(renderer_, 28, 134, "SAVE");
            text(renderer_, 142, 134, "CANCEL");
        }
        SDL_RenderPresent(renderer_);
    }

    void SimulatorBackend::set_settings_handler(std::function<void(dsp::Settings)> handler)
    {
        settings_handler_ = std::move(handler);
    }

    void SimulatorBackend::handle_click(int x, int y, bool &running)
    {
        if (dialog_open_)
        {
            if (y >= 41 && y < 121)
            {
                const int index = (y - 41) / 20;
                const int offset = (y - 41) % 20;
                const int direction = x >= 165 && x < 192 ? -1 : x >= 204 && x < 231 ? 1 : 0;
                if (offset < 16 && direction)
                {
                    std::array<float *, 4> values{{&draft_.gamma, &draft_.contrast, &draft_.brightness, &draft_.sharpen}};
                    const float step = index == 2 ? 0.01f : 0.05f;
                    const float minimum = index == 0 ? 0.05f : index == 2 ? -10.0f : 0.0f;
                    *values[index] = std::max(minimum, std::round((*values[index] + direction * step) * 1000.0f) / 1000.0f);
                }
            }
            else if (y >= 126 && y < 150 && x >= 16 && x < 96)
            {
                try
                {
                    if (!settings_handler_)
                        throw std::runtime_error("Display settings cannot be saved in this simulator");
                    settings_handler_(draft_);
                    settings_ = draft_;
                    dialog_open_ = false;
                }
                catch (const std::exception &error)
                {
                    std::cerr << "Cannot save display settings: " << error.what() << '\n';
                    if (SDL_ShowSimpleMessageBox(SDL_MESSAGEBOX_ERROR, "Cannot save display settings",
                                                 error.what(), window_) != 0)
                        std::cerr << "Cannot show error dialog: " << SDL_GetError() << '\n';
                }
            }
            else if (y >= 126 && y < 150 && x >= 130 && x < 230)
                dialog_open_ = false;
            render();
            return;
        }
        if (y >= menu_height || y < 0) return;
        if (x >= 0 && x < 50)
        {
            real_size_ = !real_size_;
            const int scale = real_size_ ? 1 : 4;
            SDL_SetWindowSize(window_, dsp::width * scale, window_height * scale);
        }
        else if (x >= 51 && x < 115)
        {
            amber_ = !amber_;
            if (has_frame_) update_texture();
        }
        else if (x >= 116 && x < 195)
        {
            draft_ = settings_;
            dialog_open_ = true;
            dragging_ = false;
            touch_x_ = touch_y_ = 0;
        }
        else if (x >= 196 && x < 256)
            running = false;
        render();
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
                {
                    if (dialog_open_)
                    {
                        dialog_open_ = false;
                        render();
                    }
                    else
                        running = false;
                }
            }
            if (event.type == SDL_MOUSEBUTTONDOWN && event.button.button == SDL_BUTTON_LEFT)
            {
                if (dialog_open_ || event.button.y < menu_height)
                    handle_click(event.button.x, event.button.y, running);
                else
                {
                    dragging_ = true;
                    touch_x_ = touch_y_ = 0;
                }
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
            mapper.set_button(button, !dialog_open_ && keys[key] != 0);
        mapper.set_touch(touch_x_, touch_y_, !dialog_open_ && dragging_);
        return running;
    }
    
} // namespace backend
