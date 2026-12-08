#include "core/libretro_abi.h"
#include <cstdlib>
#include <cstring>

namespace {
retro::Environment environment;
retro::Video video;
retro::Audio audio;
retro::AudioBatch audio_batch;
retro::InputPoll input_poll;
retro::InputState input_state;
unsigned run_count;
uint8_t sram[4];
}
extern "C" {
unsigned retro_api_version() { return 1; }
void retro_set_environment(retro::Environment cb) { environment = cb; }
void retro_set_video_refresh(retro::Video cb) { video = cb; }
void retro_set_audio_sample(retro::Audio cb) { audio = cb; }
void retro_set_audio_sample_batch(retro::AudioBatch cb) { audio_batch = cb; }
void retro_set_input_poll(retro::InputPoll cb) { input_poll = cb; }
void retro_set_input_state(retro::InputState cb) { input_state = cb; }
void retro_init() {
    run_count = 0;
    std::memset(sram, 0, sizeof(sram));
    retro::Variable vars[] = {{"test_option", "Test; enabled|disabled"}, {nullptr, nullptr}};
    environment(16, vars);
    audio(10, 20);
}
void retro_deinit() {}
void retro_get_system_info(retro::SystemInfo* info) {
    *info = {"Mock", "1", "bin", false, false};
}
void retro_get_system_av_info(retro::AvInfo* info) {
    *info = {{1, 1, 1, 1, 1}, {60, 44100}};
}
bool retro_load_game(const retro::GameInfo* game) {
    retro::PixelFormat format = retro::xrgb8888;
    retro::Variable var{"test_option", nullptr};
    bool can_dupe = false;
    const char* system_dir = nullptr;
    const char* save_dir = nullptr;
    const int16_t startup_samples[] = {30, 40, 50, 60};
    if (audio_batch(startup_samples, 2) != 2) return false;
    // Environment contract: can-dupe, directories, pixel format, options and
    // rejection of unknown commands.
    return game && game->path && game->size >= 3 && game->data &&
           std::memcmp(game->data, "rom", 3) == 0 &&
           environment(3, &can_dupe) && can_dupe &&
           environment(9, &system_dir) && system_dir && *system_dir &&
           environment(31, &save_dir) && save_dir && *save_dir &&
           !environment(999999, nullptr) &&
           environment(10, &format) && environment(15, &var) &&
           var.value && std::strcmp(var.value, "enabled") == 0;
}
void retro_unload_game() {}
void retro_run() {
    input_poll();
    const int16_t input = input_state(0, retro::device_joypad, 0, 0);
    // Input on other ports must be isolated to zero; a leak shifts the audio
    // samples and fails the host assertions.
    const int16_t foreign = input_state(1, retro::device_joypad, 0, 0);
    ++run_count;
    sram[0] = static_cast<uint8_t>(sram[0] + 1);
    // A duplicate (null) frame must be ignored by the frontend.
    video(nullptr, 1, 1, 4);
    // The opt-in interactive probe makes controller state visible end-to-end.
    const uint32_t pixel = std::getenv("MOCK_INPUT_VIDEO") && !input ? 0 : 0xffffff;
    video(&pixel, 1, 1, 4);
    const int16_t samples[] = {static_cast<int16_t>(run_count),
                               static_cast<int16_t>(sram[0] + input + foreign)};
    audio_batch(samples, 1);
    if (!std::getenv("MOCK_KEEP_RUNNING")) environment(7, nullptr);
}
std::size_t retro_serialize_size() { return sizeof(run_count); }
bool retro_serialize(void* data, std::size_t size) {
    if (size != sizeof(run_count)) return false;
    std::memcpy(data, &run_count, size);
    return true;
}
bool retro_unserialize(const void* data, std::size_t size) {
    if (size != sizeof(run_count)) return false;
    std::memcpy(&run_count, data, size);
    return true;
}
void* retro_get_memory_data(unsigned id) { return id == retro::memory_save_ram ? sram : nullptr; }
std::size_t retro_get_memory_size(unsigned id) { return id == retro::memory_save_ram ? sizeof(sram) : 0; }
}
