#include "backend/simulator_backend.h"
#include "dsp/display_config.h"
#include <chrono>
#include <filesystem>
#include <iostream>
#include <stdexcept>

namespace
{
    void require(bool condition, const char *message)
    {
        if (!condition) throw std::runtime_error(message);
    }
    void click(int x, int y)
    {
        SDL_Event event{};
        event.type = SDL_MOUSEBUTTONDOWN;
        event.button.button = SDL_BUTTON_LEFT;
        event.button.x = x;
        event.button.y = y;
        require(SDL_PushEvent(&event) == 1, "failed to enqueue mouse event");
    }
    void check_size(SDL_Window *window, int width, int height)
    {
        int w = 0, h = 0;
        SDL_GetWindowSize(window, &w, &h);
        require(w == width && h == height, "incorrect window size");
        require(SDL_GetRendererOutputSize(SDL_GetRenderer(window), &w, &h) == 0 &&
                w == width && h == height, "incorrect renderer output size");
    }
    struct TempFile
    {
        std::filesystem::path path = std::filesystem::temp_directory_path() /
            ("flipper-menu-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()) + ".conf");
        ~TempFile() { std::error_code ec; std::filesystem::remove(path, ec); }
    };
}
int main()
{
    try
    {
        TempFile file;
        const auto initial = dsp::load_or_create_display_config(file.path);
        dsp::DisplayPipeline pipeline(initial);
        backend::SimulatorBackend simulator(initial);
        simulator.set_settings_handler([&](dsp::Settings settings) {
            dsp::save_display_config(file.path, settings);
            pipeline.set_settings(settings);
        });
        input::InputMapper mapper;
        SDL_Window *window = nullptr;
        SDL_Event event;
        while (SDL_PollEvent(&event))
            if (event.type == SDL_WINDOWEVENT) window = SDL_GetWindowFromID(event.window.windowID);
        require(window != nullptr, "missing simulator window");
        check_size(window, 1024, 648);

        click(5, 5);
        require(simulator.poll(mapper), "unexpected exit");
        check_size(window, 256, 162);
        dsp::Frame frame{};
        frame.fill(32);
        simulator.present(frame);
        click(55, 5);
        require(simulator.poll(mapper), "palette toggle");
        click(120, 5);
        click(210, 45);
        click(20, 135);
        require(simulator.poll(mapper), "save display settings");
        require(dsp::load_or_create_display_config(file.path).gamma == 0.9f, "saved gamma");
        const uint32_t gray = 0x404040;
        dsp::DisplayPipeline original(initial);
        require(pipeline.process(&gray, 1, 1, 4, retro::xrgb8888)[0] !=
                original.process(&gray, 1, 1, 4, retro::xrgb8888)[0], "saved settings applied live");

        click(120, 5);
        click(210, 45);
        click(140, 135);
        require(simulator.poll(mapper), "cancel display settings");
        require(dsp::load_or_create_display_config(file.path).gamma == 0.9f, "cancel must not save");
        require(mapper.state(retro::device_analog, 0, 0) == 0 &&
                mapper.state(retro::device_analog, 0, 1) == 0, "menu clicks must not move touchpad");

        click(120, 5);
        SDL_Event escape{};
        escape.type = SDL_KEYDOWN;
        escape.key.keysym.sym = SDLK_ESCAPE;
        require(SDL_PushEvent(&escape) == 1, "failed to enqueue Escape");
        require(simulator.poll(mapper), "Escape should close settings without exiting");

        click(5, 5);
        require(simulator.poll(mapper), "restore window size");
        check_size(window, 1024, 648);
        click(200, 5);
        require(!simulator.poll(mapper), "menu exit");
        std::cout << "simulator menu tests passed\n";
    }
    catch (const std::exception &error)
    {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
