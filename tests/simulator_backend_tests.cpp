#include "backend/simulator_backend.h"
#include <iostream>
#include <stdexcept>

namespace
{
    void require(bool condition, const char *message)
    {
        if (!condition)
            throw std::runtime_error(message);
    }

    void press_f2(bool repeat = false)
    {
        SDL_Event event{};
        event.type = SDL_KEYDOWN;
        event.key.keysym.sym = SDLK_F2;
        event.key.repeat = repeat ? 1 : 0;
        require(SDL_PushEvent(&event) == 1, "failed to enqueue F2");
    }

    void check_size(SDL_Window *window, int width, int height)
    {
        int actual_width = 0, actual_height = 0;
        SDL_GetWindowSize(window, &actual_width, &actual_height);
        require(actual_width == width && actual_height == height, "incorrect window size");
        auto *renderer = SDL_GetRenderer(window);
        require(renderer != nullptr, "missing renderer");
        require(SDL_GetRendererOutputSize(renderer, &actual_width, &actual_height) == 0,
                "cannot query renderer size");
        require(actual_width == width && actual_height == height, "incorrect renderer output size");
    }
}

int main()
{
    try
    {
        backend::SimulatorBackend simulator;
        input::InputMapper mapper;
        SDL_Window *window = nullptr;
        SDL_Event event;
        while (SDL_PollEvent(&event))
        {
            if (event.type == SDL_WINDOWEVENT)
                window = SDL_GetWindowFromID(event.window.windowID);
        }
        require(window != nullptr, "missing simulator window");
        check_size(window, 1024, 576);

        press_f2();
        require(simulator.poll(mapper), "unexpected exit before first frame");
        check_size(window, 256, 144);
        press_f2();
        require(simulator.poll(mapper), "unexpected exit restoring initial size");
        check_size(window, 1024, 576);

        dsp::Frame frame{};
        frame.fill(32);
        simulator.present(frame);
        press_f2();
        require(simulator.poll(mapper), "unexpected exit");
        check_size(window, 256, 144);

        press_f2(true);
        require(simulator.poll(mapper), "unexpected exit on repeat");
        check_size(window, 256, 144);
        simulator.present(frame);

        press_f2();
        require(simulator.poll(mapper), "unexpected exit restoring size");
        check_size(window, 1024, 576);
        std::cout << "simulator size toggle passed\n";
    }
    catch (const std::exception &error)
    {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
