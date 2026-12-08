#include "backend/flipctl_backend.h"
#include "core/libretro_abi.h"
#include <iostream>
#include <stdexcept>

namespace
{
    void require(bool condition, const char *message)
    {
        if (!condition) throw std::runtime_error(message);
    }

    void key(SDL_Scancode code, bool down)
    {
        SDL_Event event{};
        event.type = down ? SDL_KEYDOWN : SDL_KEYUP;
        event.key.keysym.scancode = code;
        require(SDL_PushEvent(&event) == 1, "cannot push key");
    }

    bool pressed(const input::InputMapper &mapper, input::Button button)
    {
        return mapper.state(retro::device_joypad, 0, button) != 0;
    }
}

int main()
{
    try
    {
        backend::FlipctlBackend backend(false);
        input::InputMapper mapper;
        require(backend.poll(mapper), "unexpected exit");
        dsp::Frame frame{};
        frame.fill(32);
        backend.present(frame);
        backend.configure(44100);
        backend.submit(nullptr, 0);

        key(SDL_SCANCODE_UP, true);
        key(SDL_SCANCODE_Z, true);
        key(SDL_SCANCODE_RETURN, true);
        require(backend.poll(mapper), "unexpected exit on input");
        require(pressed(mapper, input::up) && pressed(mapper, input::square) &&
                pressed(mapper, input::cross), "base controls");
        key(SDL_SCANCODE_A, true);
        require(backend.poll(mapper), "unexpected exit on modifier");
        require(pressed(mapper, input::up) && pressed(mapper, input::l1) &&
                pressed(mapper, input::r2) && !pressed(mapper, input::square) &&
                !pressed(mapper, input::cross), "modifier controls");
        key(SDL_SCANCODE_X, true);
        key(SDL_SCANCODE_V, true);
        key(SDL_SCANCODE_B, true);
        require(backend.poll(mapper), "unexpected exit on modified input");
        require(pressed(mapper, input::r1) && pressed(mapper, input::l2) &&
                pressed(mapper, input::select), "remaining modifier controls");
        key(SDL_SCANCODE_A, false);
        require(backend.poll(mapper), "unexpected exit releasing modifier");
        require(!pressed(mapper, input::l1) && !pressed(mapper, input::r1) &&
                !pressed(mapper, input::l2) && !pressed(mapper, input::r2) &&
                !pressed(mapper, input::select) && pressed(mapper, input::circle) &&
                pressed(mapper, input::triangle) && pressed(mapper, input::start),
                "release modifier restores base controls");

        SDL_Event focus{};
        focus.type = SDL_WINDOWEVENT;
        focus.window.event = SDL_WINDOWEVENT_FOCUS_LOST;
        require(SDL_PushEvent(&focus) == 1, "cannot push focus event");
        require(backend.poll(mapper), "unexpected exit on focus loss");
        require(!pressed(mapper, input::up) && !pressed(mapper, input::square) &&
                !pressed(mapper, input::start), "focus loss releases keys");
        key(SDL_SCANCODE_BACKSPACE, true);
        require(!backend.poll(mapper), "Back should exit cleanly");
        std::cout << "flipctl backend tests passed\n";
    }
    catch (const std::exception &error)
    {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
