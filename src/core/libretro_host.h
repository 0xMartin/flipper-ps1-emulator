#pragma once
#include "backend/backend.h"
#include "core/libretro_abi.h"
#include <csignal>
#include <filesystem>
#include <string>
#include <unordered_map>
#include <vector>

namespace core
{
    class LibretroHost
    {
    public:
        LibretroHost(backend::Backend &backend, dsp::Settings settings, float deadzone,
                     std::filesystem::path system_dir, std::filesystem::path save_dir,
                     bool restore_saves = true);
        ~LibretroHost();
        void load(const std::filesystem::path &core_path, const std::filesystem::path &rom_path);
        void run(const volatile std::sig_atomic_t &stop);
        void set_display_settings(dsp::Settings settings);

    private:
        static LibretroHost *active_;
        static bool environment(unsigned command, void *data);
        static void video(const void *data, unsigned width, unsigned height, std::size_t pitch);
        static void audio(int16_t left, int16_t right);
        static std::size_t audio_batch(const int16_t *data, std::size_t frames);
        static void input_poll();
        static int16_t input_state(unsigned port, unsigned device, unsigned index, unsigned id);
        void fail(const std::string &message);
        void check_error() const;
        void restore();
        void persist();
        void configure_audio(double sample_rate);

        backend::Backend &backend_;
        dsp::DisplayPipeline pipeline_;
        input::InputMapper mapper_;
        std::string system_dir_, save_dir_, rom_path_, error_;
        std::filesystem::path state_path_, sram_path_;
        std::unordered_map<std::string, std::string> options_;
        std::vector<uint8_t> content_;
        std::vector<int16_t> startup_audio_;
        void *library_ = nullptr;
        bool initialized_ = false, loaded_ = false, shutdown_ = false;
        bool restore_saves_ = true;
        bool audio_ready_ = false;
        retro::PixelFormat format_ = retro::rgb1555;
        double fps_ = 60.0;

        unsigned (*api_version_)() = nullptr;
        void (*set_environment_)(retro::Environment) = nullptr;
        void (*set_video_)(retro::Video) = nullptr;
        void (*set_audio_)(retro::Audio) = nullptr;
        void (*set_audio_batch_)(retro::AudioBatch) = nullptr;
        void (*set_input_poll_)(retro::InputPoll) = nullptr;
        void (*set_input_state_)(retro::InputState) = nullptr;
        void (*init_)() = nullptr;
        void (*deinit_)() = nullptr;
        void (*get_system_info_)(retro::SystemInfo *) = nullptr;
        void (*get_av_info_)(retro::AvInfo *) = nullptr;
        bool (*load_game_)(const retro::GameInfo *) = nullptr;
        void (*unload_game_)() = nullptr;
        void (*run_)() = nullptr;
        std::size_t (*serialize_size_)() = nullptr;
        bool (*serialize_)(void *, std::size_t) = nullptr;
        bool (*unserialize_)(const void *, std::size_t) = nullptr;
        void *(*memory_data_)(unsigned) = nullptr;
        std::size_t (*memory_size_)(unsigned) = nullptr;
    };
} // namespace core
