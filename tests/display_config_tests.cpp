#include "dsp/display_config.h"
#include <chrono>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <optional>
#include <stdexcept>
#include <string>

namespace
{
    void require(bool condition, const char *message)
    {
        if (!condition) throw std::runtime_error(message);
    }

    struct TempConfig
    {
        std::filesystem::path dir = std::filesystem::temp_directory_path() /
            ("flipper-config-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
        std::filesystem::path path = dir / "nested/display.conf";
        ~TempConfig()
        {
            std::error_code ec;
            std::filesystem::remove(path, ec);
            std::filesystem::remove(path.parent_path(), ec);
            std::filesystem::remove(dir, ec);
        }
        void write(const std::string &text)
        {
            std::ofstream out(path);
            out << text;
            out.close();
            require(static_cast<bool>(out), "writing test config");
        }
    };

    struct Environment
    {
        std::string name;
        std::optional<std::string> original;
        explicit Environment(const char *key) : name(key)
        {
            if (const char *value = std::getenv(key)) original = value;
        }
        ~Environment()
        {
            if (original) setenv(name.c_str(), original->c_str(), 1);
            else unsetenv(name.c_str());
        }
        void set(const char *value)
        {
            require(setenv(name.c_str(), value, 1) == 0, "setting test environment");
        }
    };
}

int main()
{
    try
    {
        Environment home("HOME"), xdg("XDG_CONFIG_HOME");
        home.set("/test/home");
        xdg.set("/test/config");
#ifdef __APPLE__
        require(dsp::default_display_config_path() ==
            "/test/home/Library/Application Support/flipperone-ps1-emulator/display.conf", "macOS config location");
#else
        require(dsp::default_display_config_path() ==
            "/test/config/flipperone-ps1-emulator/display.conf", "XDG config location");
#endif
        xdg.set("relative/path");
#ifndef __APPLE__
        require(dsp::default_display_config_path() ==
            "/test/home/.config/flipperone-ps1-emulator/display.conf", "relative XDG path must use HOME fallback");
#endif
        home.set("");
        bool rejected = false;
        try { dsp::default_display_config_path(); }
        catch (const std::runtime_error &) { rejected = true; }
        require(rejected, "missing HOME must report an error");

        TempConfig temp;
        const auto created = dsp::load_or_create_display_config(temp.path);
        const auto reloaded = dsp::load_or_create_display_config(temp.path);
        const dsp::Settings defaults;
        require(created.gamma == defaults.gamma && created.contrast == defaults.contrast &&
                created.brightness == defaults.brightness && created.sharpen == defaults.sharpen &&
                reloaded.gamma == created.gamma && reloaded.contrast == created.contrast &&
                reloaded.brightness == created.brightness && reloaded.sharpen == created.sharpen,
                "missing config must create reloadable defaults and parent directories");

        const std::string custom = "# profile\r\n gamma = 0.7 # shadows\r\ncontrast=1.2\n\nbrightness=-0.05\nsharpen=0\n";
        temp.write(custom);
        const auto loaded = dsp::load_or_create_display_config(temp.path);
        require(loaded.gamma == 0.7f && loaded.contrast == 1.2f &&
                loaded.brightness == -0.05f && loaded.sharpen == 0, "custom settings and comments");
        require(std::filesystem::file_size(temp.path) == custom.size(), "loading must not rewrite a profile");
        temp.write("brightness = 0.1\n");
        const auto partial = dsp::load_or_create_display_config(temp.path);
        require(partial.gamma == defaults.gamma && partial.contrast == defaults.contrast &&
                partial.sharpen == defaults.sharpen && partial.brightness == 0.1f, "missing keys use defaults");

        const dsp::Settings saved{0.725f, 1.15f, -0.035f, 0.4f};
        dsp::save_display_config(temp.path, saved);
        const auto saved_again = dsp::load_or_create_display_config(temp.path);
        require(saved_again.gamma == saved.gamma && saved_again.contrast == saved.contrast &&
                saved_again.brightness == saved.brightness && saved_again.sharpen == saved.sharpen,
                "saved settings must round-trip exactly");
        rejected = false;
        try { dsp::save_display_config(temp.path, {0, 1, 0, 0}); }
        catch (const std::invalid_argument &) { rejected = true; }
        require(rejected && dsp::load_or_create_display_config(temp.path).gamma == saved.gamma,
                "invalid settings must not replace the config");
        rejected = false;
        try { dsp::save_display_config(temp.path / "child", saved); }
        catch (const std::runtime_error &) { rejected = true; }
        require(rejected && dsp::load_or_create_display_config(temp.path).gamma == saved.gamma,
                "failed save must preserve the existing config");

        for (const std::string text : {"gamma=0\n", "contrast=-1\n", "sharpen=-1\n", "gamma=nan\n",
                "brightness=inf\n", "gamma=1e9999\n", "gamma=0.8extra\n", "gamma=\n", "gamma 0.8\n",
                "gamma=0.8\ngamma=0.9\n", "gama=0.8\n", "=0.8\n"})
        {
            temp.write(text);
            rejected = false;
            try { dsp::load_or_create_display_config(temp.path); }
            catch (const std::runtime_error &error)
            {
                rejected = std::string(error.what()).find(temp.path.string() + ":") != std::string::npos;
            }
            require(rejected, "invalid config must identify the path and line");
            require(std::filesystem::file_size(temp.path) == text.size(), "invalid config must not be overwritten");
        }
        rejected = false;
        try { dsp::load_or_create_display_config(temp.dir); }
        catch (const std::runtime_error &) { rejected = true; }
        require(rejected, "directory cannot be read as a config");
        rejected = false;
        try { dsp::load_or_create_display_config(temp.path / "child.conf"); }
        catch (const std::filesystem::filesystem_error &) { rejected = true; }
        require(rejected, "file used as a parent directory must report an error");
        std::cout << "display config tests passed\n";
    }
    catch (const std::exception &error)
    {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
