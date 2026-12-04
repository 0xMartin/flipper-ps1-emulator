#include "dsp/display_config.h"

#include <cstdlib>
#include <fstream>
#include <locale>
#include <set>
#include <sstream>
#include <stdexcept>
#include <string>

namespace dsp
{
    std::filesystem::path default_display_config_path()
    {
#ifndef __APPLE__
        if (const char *xdg = std::getenv("XDG_CONFIG_HOME"); xdg && *xdg &&
            std::filesystem::path(xdg).is_absolute())
            return std::filesystem::path(xdg) / "flipperone-ps1-emulator/display.conf";
#endif
        const char *home = std::getenv("HOME");
        if (!home || !*home || !std::filesystem::path(home).is_absolute())
            throw std::runtime_error("HOME must be an absolute path, or use --display-config PATH");
#ifdef __APPLE__
        return std::filesystem::path(home) / "Library/Application Support/flipperone-ps1-emulator/display.conf";
#else
        return std::filesystem::path(home) / ".config/flipperone-ps1-emulator/display.conf";
#endif
    }

    Settings load_or_create_display_config(const std::filesystem::path &path)
    {
        Settings settings;
        if (!std::filesystem::exists(path))
        {
            if (!path.parent_path().empty())
                std::filesystem::create_directories(path.parent_path());
            std::ofstream output(path);
            output.imbue(std::locale::classic());
            output << "# Display pipeline settings. CLI options override these values.\n"
                   << "gamma = " << settings.gamma << '\n'
                   << "contrast = " << settings.contrast << '\n'
                   << "brightness = " << settings.brightness << '\n'
                   << "sharpen = " << settings.sharpen << '\n';
            output.close();
            if (!output)
                throw std::runtime_error("cannot create display config: " + path.string());
            return settings;
        }

        std::ifstream input(path);
        if (!input || !std::filesystem::is_regular_file(path))
            throw std::runtime_error("cannot read display config: " + path.string());
        std::set<std::string> seen;
        std::string line;
        unsigned line_number = 0;
        while (std::getline(input, line))
        {
            ++line_number;
            line.erase(line.find('#') == std::string::npos ? line.size() : line.find('#'));
            if (line.find_first_not_of(" \t\r") == std::string::npos)
                continue;
            auto invalid = [&](const std::string &reason) {
                return std::runtime_error(path.string() + ":" + std::to_string(line_number) + ": " + reason);
            };
            const auto equals = line.find('=');
            if (equals == std::string::npos)
                throw invalid("expected key = number");
            std::istringstream key_stream(line.substr(0, equals));
            std::string key, extra;
            key_stream >> key;
            if (key.empty() || key_stream >> extra)
                throw invalid("invalid setting name");
            if (!seen.insert(key).second)
                throw invalid("duplicate setting: " + key);
            std::istringstream value_stream(line.substr(equals + 1));
            value_stream.imbue(std::locale::classic());
            float value;
            if (!(value_stream >> value) || value_stream >> extra)
                throw invalid("expected a finite number for " + key);
            if (key == "gamma")
                settings.gamma = value;
            else if (key == "contrast")
                settings.contrast = value;
            else if (key == "brightness")
                settings.brightness = value;
            else if (key == "sharpen")
                settings.sharpen = value;
            else
                throw invalid("unknown setting: " + key);
            try
            {
                validate_settings(settings);
            }
            catch (const std::invalid_argument &)
            {
                throw invalid("invalid value for " + key);
            }
        }
        if (input.bad())
            throw std::runtime_error("error reading display config: " + path.string());
        return settings;
    }
}
