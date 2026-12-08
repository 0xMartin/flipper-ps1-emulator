#include "backend/flipper_hardware_backend.h"
#include "backend/flipctl_backend.h"
#include "backend/simulator_backend.h"
#include "core/libretro_host.h"
#include "dsp/display_config.h"
#include <csignal>
#include <filesystem>
#include <iostream>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>

namespace
{

    volatile std::sig_atomic_t stop_requested = 0;

    void stop_handler(int) { stop_requested = 1; }

    void usage(std::ostream &out)
    {
        out << "Usage: flipperone-ps1-emulator --core PATH --rom PATH --backend sim|flipper|flipctl\n"
               "       [--system-dir PATH] [--save-dir PATH] [--gamma N] [--contrast N]\n"
               "       [--brightness N] [--sharpen N] [--deadzone N] [--no-restore]\n"
               "       [--display-config PATH] [--no-audio]\n"
               "\n"
               "  --display-config PATH  Load/create display settings at PATH instead of\n"
               "                         the user config directory. CLI values take priority.\n"
               "  --no-audio    Disable audio in the FlipCTL backend.\n"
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
        std::filesystem::path display_config;
        std::optional<float> gamma, contrast, brightness, sharpen;
        float deadzone = 0.2f;
        bool restore_saves = true;
        bool audio_enabled = true;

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
            if (arg == "--no-audio")
            {
                audio_enabled = false;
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
            else if (arg == "--display-config")
                display_config = value;
            else if (arg == "--gamma")
                gamma = number(value, arg);
            else if (arg == "--contrast")
                contrast = number(value, arg);
            else if (arg == "--brightness")
                brightness = number(value, arg);
            else if (arg == "--sharpen")
                sharpen = number(value, arg);
            else if (arg == "--deadzone")
                deadzone = number(value, arg);
            else
                throw std::invalid_argument("unknown option: " + arg);
        }

        if (core.empty() || rom.empty() || (backend_name != "sim" && backend_name != "flipper" && backend_name != "flipctl"))
        {
            usage(std::cerr);
            throw std::invalid_argument("core, ROM and a valid backend are required");
        }
        if (!audio_enabled && backend_name != "flipctl")
            throw std::invalid_argument("--no-audio is supported only with --backend flipctl");

        if (display_config.empty())
            display_config = dsp::default_display_config_path();
        auto settings = dsp::load_or_create_display_config(display_config);
        if (gamma) settings.gamma = *gamma;
        if (contrast) settings.contrast = *contrast;
        if (brightness) settings.brightness = *brightness;
        if (sharpen) settings.sharpen = *sharpen;
        dsp::validate_settings(settings);
        std::cout << "Display config: " << display_config.string()
                  << " (gamma=" << settings.gamma << ", contrast=" << settings.contrast
                  << ", brightness=" << settings.brightness << ", sharpen=" << settings.sharpen << ")\n";

        std::signal(SIGINT, stop_handler);
        std::signal(SIGTERM, stop_handler);
        std::unique_ptr<backend::Backend> backend;
        backend::SimulatorBackend *simulator = nullptr;

        if (backend_name == "sim")
        {
            auto instance = std::make_unique<backend::SimulatorBackend>(settings);
            simulator = instance.get();
            backend = std::move(instance);
        }
        else if (backend_name == "flipctl")
            backend = std::make_unique<backend::FlipctlBackend>(audio_enabled);
        else
            backend = std::make_unique<backend::FlipperHardwareBackend>();

        core::LibretroHost host(*backend, settings, deadzone, system_dir, save_dir, restore_saves);
        if (simulator)
            simulator->set_settings_handler([&](dsp::Settings updated) {
                dsp::save_display_config(display_config, updated);
                host.set_display_settings(updated);
            });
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
