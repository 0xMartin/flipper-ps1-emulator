#include "core/libretro_host.h"
#include <chrono>
#include <cmath>
#include <cstdarg>
#include <cstdio>
#include <cstring>
#include <dlfcn.h>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <thread>

namespace core
{

    namespace
    {
        template <typename T>
        T symbol(void *library, const char *name)
        {
            dlerror();
            void *address = dlsym(library, name);
            const char *error = dlerror();
            if (error)
                throw std::runtime_error(std::string("missing core symbol ") + name + ": " + error);
            T result;
            static_assert(sizeof(result) == sizeof(address));
            std::memcpy(&result, &address, sizeof(result));
            return result;
        }

        std::vector<uint8_t> read_file(const std::filesystem::path &path)
        {
            std::ifstream file(path, std::ios::binary | std::ios::ate);
            if (!file)
                throw std::runtime_error("cannot open " + path.string());
            const auto end = file.tellg();
            if (end < 0)
                throw std::runtime_error("cannot determine size of " + path.string());
            std::vector<uint8_t> bytes(static_cast<std::size_t>(end));
            file.seekg(0);
            if (!bytes.empty() && !file.read(reinterpret_cast<char *>(bytes.data()), static_cast<std::streamsize>(bytes.size())))
                throw std::runtime_error("cannot read " + path.string());
            return bytes;
        }

        void write_atomic(const std::filesystem::path &path, const void *data, std::size_t size)
        {
            auto temp = path;
            temp += ".tmp";
            {
                std::ofstream file(temp, std::ios::binary | std::ios::trunc);
                if (!file || !file.write(static_cast<const char *>(data), static_cast<std::streamsize>(size)))
                    throw std::runtime_error("cannot write " + temp.string());
                file.close();
                if (!file)
                    throw std::runtime_error("cannot close " + temp.string());
            }
            std::filesystem::rename(temp, path);
        }

        void core_log(int level, const char *format, ...)
        {
            std::fprintf(stderr, "[core %d] ", level);
            va_list args;
            va_start(args, format);
            std::vfprintf(stderr, format, args);
            va_end(args);
        }

        struct LogCallback
        {
            void (*log)(int, const char *, ...);
        };
    }

    LibretroHost *LibretroHost::active_ = nullptr;

    LibretroHost::LibretroHost(backend::Backend &backend, dsp::Settings settings, float deadzone,
                               std::filesystem::path system_dir, std::filesystem::path save_dir,
                               bool restore_saves)
        : backend_(backend), pipeline_(settings), mapper_(deadzone),
          system_dir_(std::filesystem::absolute(system_dir).string()),
          save_dir_(std::filesystem::absolute(save_dir).string()),
          restore_saves_(restore_saves)
    {
        if (active_)
            throw std::runtime_error("only one libretro host is supported");
        std::filesystem::create_directories(system_dir_);
        std::filesystem::create_directories(save_dir_);
        active_ = this;
    }

    LibretroHost::~LibretroHost()
    {
        if (loaded_)
            unload_game_();
        if (initialized_)
            deinit_();
        if (library_)
            dlclose(library_);
        active_ = nullptr;
    }

    void LibretroHost::fail(const std::string &message)
    {
        if (error_.empty())
            error_ = message;
        shutdown_ = true;
    }

    void LibretroHost::check_error() const
    {
        if (!error_.empty())
            throw std::runtime_error(error_);
    }

    void LibretroHost::set_display_settings(dsp::Settings settings)
    {
        pipeline_.set_settings(settings);
    }

    void LibretroHost::configure_audio(double sample_rate)
    {
        backend_.configure(sample_rate);
        audio_ready_ = true;
        if (!startup_audio_.empty())
        {
            backend_.submit(startup_audio_.data(), startup_audio_.size() / 2);
            startup_audio_.clear();
        }
    }

    bool LibretroHost::environment(unsigned cmd, void *data)
    {
        auto &h = *active_;
        try
        {
            switch (cmd)
            {
            case 1:
                return data && *static_cast<unsigned *>(data) == 0;
            case 2:
                if (!data)
                    return false;
                *static_cast<bool *>(data) = false;
                return true;
            case 3:
                if (!data)
                    return false;
                *static_cast<bool *>(data) = true;
                return true;
            case 6:
                if (!data)
                    return false;
                std::cerr << "[core] " << static_cast<retro::Message *>(data)->msg << '\n';
                return true;
            case 7:
                h.shutdown_ = true;
                return true;
            case 8:
                return true;
            case 9:
            case 30:
            case 31:
                if (!data)
                    return false;
                *static_cast<const char **>(data) = (cmd == 31 ? h.save_dir_ : h.system_dir_).c_str();
                return true;
            case 10:
            {
                if (!data)
                    return false;
                auto format = *static_cast<retro::PixelFormat *>(data);
                if (format != retro::rgb1555 && format != retro::rgb565 && format != retro::xrgb8888)
                    return false;
                h.format_ = format;
                return true;
            }
            case 11:
            case 35:
            case 37:
                return true;
            case 15:
            {
                if (!data)
                    return false;
                auto *var = static_cast<retro::Variable *>(data);
                if (!var->key)
                    return false;
                auto it = h.options_.find(var->key);
                var->value = it == h.options_.end() ? nullptr : it->second.c_str();
                return it != h.options_.end();
            }
            case 16:
            {
                if (!data)
                    return false;
                auto *vars = static_cast<retro::Variable *>(data);
                for (; vars->key; ++vars)
                {
                    if (!vars->value)
                        continue;
                    std::string description(vars->value);
                    auto start = description.find("; ");
                    if (start == std::string::npos)
                        continue;
                    start += 2;
                    h.options_[vars->key] = description.substr(start, description.find('|', start) - start);
                }
                return true;
            }
            case 17:
                if (!data)
                    return false;
                *static_cast<bool *>(data) = false;
                return true;
            case 24:
                if (!data)
                    return false;
                *static_cast<uint64_t *>(data) = (1ULL << retro::device_joypad) | (1ULL << retro::device_analog);
                return true;
            case 27:
                if (!data)
                    return false;
                static_cast<LogCallback *>(data)->log = core_log;
                return true;
            case 32:
            {
                if (!data)
                    return false;
                const auto &timing = static_cast<retro::AvInfo *>(data)->timing;
                if (!std::isfinite(timing.fps) || timing.fps <= 0 || timing.fps > 1000)
                    throw std::runtime_error("invalid core frame rate");
                h.configure_audio(timing.sample_rate);
                h.fps_ = timing.fps;
                return true;
            }
            case 39:
                if (!data)
                    return false;
                *static_cast<unsigned *>(data) = 0;
                return true;
            case 52:
                if (!data)
                    return false;
                *static_cast<unsigned *>(data) = 0;
                return true;
            default:
                return false;
            }
        }
        catch (const std::exception &e)
        {
            h.fail(e.what());
            return false;
        }
    }

    void LibretroHost::video(const void *data, unsigned width, unsigned height, std::size_t pitch)
    {
        if (!data)
            return;
        auto &h = *active_;
        try
        {
            h.backend_.present(h.pipeline_.process(data, width, height, pitch, h.format_));
        }
        catch (const std::exception &e)
        {
            h.fail(e.what());
        }
    }

    void LibretroHost::audio(int16_t left, int16_t right)
    {
        const int16_t samples[] = {left, right};
        audio_batch(samples, 1);
    }

    std::size_t LibretroHost::audio_batch(const int16_t *data, std::size_t frames)
    {
        auto &h = *active_;
        try
        {
            if (!data && frames)
                throw std::runtime_error("invalid audio samples");
            if (!frames)
                return 0;
            if (!h.audio_ready_)
            {
                // A core can emit boot audio before retro_load_game returns its timing.
                constexpr std::size_t max_samples = 1024 * 1024 / sizeof(int16_t);
                if (frames > (max_samples - h.startup_audio_.size()) / 2)
                    throw std::runtime_error("startup audio exceeds 1 MiB before configuration");
                h.startup_audio_.insert(h.startup_audio_.end(), data, data + frames * 2);
            }
            else
            {
                h.backend_.submit(data, frames);
            }
            return frames;
        }
        catch (const std::exception &e)
        {
            h.fail(e.what());
            return 0;
        }
    }

    void LibretroHost::input_poll() {}
    int16_t LibretroHost::input_state(unsigned port, unsigned device, unsigned index, unsigned id)
    {
        return port == 0 ? active_->mapper_.state(device, index, id) : 0;
    }

    void LibretroHost::load(const std::filesystem::path &core_path, const std::filesystem::path &rom_path)
    {
        if (library_)
            throw std::runtime_error("core already loaded");
        const auto rom = std::filesystem::absolute(rom_path);
        if (!std::filesystem::is_regular_file(rom))
            throw std::runtime_error("ROM is not a regular file: " + rom.string());
        const auto library_path = std::filesystem::absolute(core_path);
        library_ = dlopen(library_path.c_str(), RTLD_NOW | RTLD_LOCAL);
        if (!library_)
            throw std::runtime_error(std::string("cannot load core: ") + dlerror());
#define LOAD(member, name) member = symbol<decltype(member)>(library_, name)
        LOAD(api_version_, "retro_api_version");
        LOAD(set_environment_, "retro_set_environment");
        LOAD(set_video_, "retro_set_video_refresh");
        LOAD(set_audio_, "retro_set_audio_sample");
        LOAD(set_audio_batch_, "retro_set_audio_sample_batch");
        LOAD(set_input_poll_, "retro_set_input_poll");
        LOAD(set_input_state_, "retro_set_input_state");
        LOAD(init_, "retro_init");
        LOAD(deinit_, "retro_deinit");
        LOAD(get_system_info_, "retro_get_system_info");
        LOAD(get_av_info_, "retro_get_system_av_info");
        LOAD(load_game_, "retro_load_game");
        LOAD(unload_game_, "retro_unload_game");
        LOAD(run_, "retro_run");
        LOAD(serialize_size_, "retro_serialize_size");
        LOAD(serialize_, "retro_serialize");
        LOAD(unserialize_, "retro_unserialize");
        LOAD(memory_data_, "retro_get_memory_data");
        LOAD(memory_size_, "retro_get_memory_size");
#undef LOAD
        if (api_version_() != retro::api_version)
            throw std::runtime_error("unsupported libretro API version");
        set_environment_(environment);
        set_video_(video);
        set_audio_(audio);
        set_audio_batch_(audio_batch);
        set_input_poll_(input_poll);
        set_input_state_(input_state);
        init_();
        initialized_ = true;
        check_error();
        retro::SystemInfo info{};
        get_system_info_(&info);
        if (!info.need_fullpath)
            content_ = read_file(rom);
        rom_path_ = rom.string();
        retro::GameInfo game{rom_path_.c_str(), content_.empty() ? nullptr : content_.data(), content_.size(), nullptr};
        if (!load_game_(&game))
            throw std::runtime_error("core rejected game: " + rom_path_);
        loaded_ = true;
        check_error();
        retro::AvInfo av{};
        get_av_info_(&av);
        if (!std::isfinite(av.timing.fps) || av.timing.fps <= 0 || av.timing.fps > 1000)
            throw std::runtime_error("invalid core frame rate");
        fps_ = av.timing.fps;
        configure_audio(av.timing.sample_rate);
        state_path_ = std::filesystem::path(save_dir_) / (rom.stem().string() + ".state");
        sram_path_ = std::filesystem::path(save_dir_) / (rom.stem().string() + ".srm");
        if (restore_saves_)
            restore();
        else
            std::cout << "Save restoration disabled; starting from scratch\n";
        std::cout << "Loaded " << (info.library_name ? info.library_name : "libretro core")
                  << " at " << fps_ << " fps\n";
    }

    void LibretroHost::restore()
    {
        if (std::filesystem::exists(sram_path_))
        {
            const auto data = read_file(sram_path_);
            const auto size = memory_size_(retro::memory_save_ram);
            void *memory = memory_data_(retro::memory_save_ram);
            if (!memory || data.size() != size)
                throw std::runtime_error("save RAM size mismatch: " + sram_path_.string());
            std::memcpy(memory, data.data(), size);
        }
        if (std::filesystem::exists(state_path_))
        {
            const auto data = read_file(state_path_);
            if (data.size() != serialize_size_() || data.empty() || !unserialize_(data.data(), data.size()))
                throw std::runtime_error("cannot restore state: " + state_path_.string());
        }
    }

    void LibretroHost::persist()
    {
        const auto sram_size = memory_size_(retro::memory_save_ram);
        if (sram_size)
        {
            const void *memory = memory_data_(retro::memory_save_ram);
            if (!memory)
                throw std::runtime_error("core returned null save RAM");
            write_atomic(sram_path_, memory, sram_size);
        }
        const auto size = serialize_size_();
        if (size)
        {
            std::vector<uint8_t> state(size);
            if (!serialize_(state.data(), size))
                throw std::runtime_error("core failed to serialize state");
            write_atomic(state_path_, state.data(), state.size());
        }
    }

    void LibretroHost::run(const volatile std::sig_atomic_t &stop)
    {
        if (!loaded_)
            throw std::runtime_error("no game loaded");
        using clock = std::chrono::steady_clock;
        auto next = clock::now();
        while (!stop && !shutdown_ && backend_.poll(mapper_))
        {
            run_();
            check_error();
            next += std::chrono::duration_cast<clock::duration>(std::chrono::duration<double>(1.0 / fps_));
            const auto now = clock::now();
            if (next < now - std::chrono::milliseconds(100))
                next = now;
            std::this_thread::sleep_until(next);
        }
        check_error();
        persist();
    }
    
} // namespace core
