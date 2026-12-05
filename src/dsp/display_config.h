#pragma once

#include "dsp/display_pipeline.h"
#include <filesystem>

namespace dsp
{
    std::filesystem::path default_display_config_path();
    Settings load_or_create_display_config(const std::filesystem::path &path);
    void save_display_config(const std::filesystem::path &path, const Settings &settings);
}
