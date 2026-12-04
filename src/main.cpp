#include "backend/flipper_hardware_backend.h"
#include "backend/simulator_backend.h"
#include "core/libretro_host.h"
#include <csignal>
#include <filesystem>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>

namespace
{

    volatile std::sig_atomic_t stop_requested = 0;

    void stop_handler(int) { stop_requested = 1; }

    void usage(std::ostream &out)
    {
        out << "Usage: flipperone-ps1-emulator --core PATH --rom PATH --backend sim|flipper\n"
               "       [--system-dir PATH] [--save-dir PATH] [--gamma N] [--contrast N]\n"
               "       [--brightness N] [--sharpen N] [--deadzone N] [--no-restore]\n"
               "\n"
               "  --no-restore  Start from scratch: skip loading the existing save state\n"
               "                and SRAM. Exiting cleanly still overwrites them.\n";
    }

    float number(const std::string &value, const std::string &name)
    {
        std::size_t parsed = 0;
        float result;
        try
        {
            result = std::stof(value, &parsed);
        }
        catch (const std::exception &)
        {
            throw std::invalid_argument("invalid value for " + name + ": " + value);
        }
        if (parsed != value.size())
            throw std::invalid_argument("invalid value for " + name + ": " + value);
        return result;
    }

}

int main(int argc, char **argv)
{
    try
    {
        std::string core, rom, backend_name;
        std::filesystem::path system_dir = "system", save_dir = "saves";
        dsp::Settings settings;
        float deadzone = 0.2f;
        bool restore_saves = true;

        for (int i = 1; i < argc; ++i)
        {
            std::string arg = argv[i];
            if (arg == "--help")
            {
                usage(std::cout);
                return 0;
            }
            if (arg == "--no-restore")
            {
                restore_saves = false;
                continue;
            }
            if (i + 1 >= argc)
                throw std::invalid_argument("missing value for " + arg);
            std::string value = argv[++i];
            if (arg == "--core")
                core = value;
            else if (arg == "--rom")
                rom = value;
            else if (arg == "--backend")
                backend_name = value;
            else if (arg == "--system-dir")
                system_dir = value;
            else if (arg == "--save-dir")
                save_dir = value;
            else if (arg == "--gamma")
                settings.gamma = number(value, arg);
            else if (arg == "--contrast")
                settings.contrast = number(value, arg);
            else if (arg == "--brightness")
                settings.brightness = number(value, arg);
            else if (arg == "--sharpen")
                settings.sharpen = number(value, arg);
            else if (arg == "--deadzone")
                deadzone = number(value, arg);
            else
                throw std::invalid_argument("unknown option: " + arg);
        }

        if (core.empty() || rom.empty() || (backend_name != "sim" && backend_name != "flipper"))
        {
            usage(std::cerr);
            throw std::invalid_argument("core, ROM and a valid backend are required");
        }

        std::signal(SIGINT, stop_handler);
        std::signal(SIGTERM, stop_handler);
        std::unique_ptr<backend::Backend> backend;

        if (backend_name == "sim")
            backend = std::make_unique<backend::SimulatorBackend>();
        else
            backend = std::make_unique<backend::FlipperHardwareBackend>();

        core::LibretroHost host(*backend, settings, deadzone, system_dir, save_dir, restore_saves);
        host.load(core, rom);
        host.run(stop_requested);

        return 0;
    }
    catch (const std::exception &e)
    {
        std::cerr << "Error: " << e.what() << '\n';
        return 1;
    }
}
