#include "core/libretro_host.h"
#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>

namespace {
void require(bool condition, const char* message) {
    if (!condition) throw std::runtime_error(message);
}
class TestBackend : public backend::Backend {
public:
    int video_frames = 0;
    int16_t left = 0, right = 0;
    bool configured = false;
    std::vector<int16_t> received_audio;
    void present(const dsp::Frame& frame) override {
        require(frame[0] == 63, "video callback conversion");
        ++video_frames;
    }
    void configure(double rate) override {
        require(rate == 44100, "audio configuration");
        configured = true;
    }
    void submit(const int16_t* samples, std::size_t frames) override {
        require(configured, "audio submitted before configuration");
        require(frames > 0, "audio batch");
        received_audio.insert(received_audio.end(), samples, samples + frames * 2);
        left = samples[(frames - 1) * 2];
        right = samples[(frames - 1) * 2 + 1];
    }
    bool poll(input::InputMapper& mapper) override {
        mapper.set_button(input::cross, true);
        return true;
    }
};
struct TempFiles {
    std::filesystem::path dir;
    ~TempFiles() {
        std::error_code ec;
        std::filesystem::remove_all(dir, ec);
    }
};
}
int main(int argc, char** argv) {
    try {
        require(argc == 2, "mock core path required");
        TempFiles temp{std::filesystem::temp_directory_path() /
            ("flipper-host-test-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()))};
        std::filesystem::create_directory(temp.dir);
        const auto rom = temp.dir / "game.bin";
        { std::ofstream file(rom, std::ios::binary); file.write("rom", 3); }
        volatile std::sig_atomic_t stop = 0;
        auto load_fails = [&](const std::filesystem::path& core_path, const std::filesystem::path& rom_path) {
            TestBackend backend;
            core::LibretroHost host(backend, {}, 0.2f, temp.dir, temp.dir);
            try { host.load(core_path, rom_path); } catch (const std::runtime_error&) { return true; }
            return false;
        };
        require(load_fails(temp.dir / "missing-core.so", rom), "missing core must be rejected");
        require(load_fails(argv[1], temp.dir / "missing.bin"), "missing ROM must be rejected");
        require(load_fails(argv[1], temp.dir), "directory ROM must be rejected");
        {
            // Lifecycle misuse must be rejected: run() before load, a second
            // simultaneous host and loading twice into one host.
            TestBackend backend;
            core::LibretroHost host(backend, {}, 0.2f, temp.dir, temp.dir);
            bool threw = false;
            try { host.run(stop); } catch (const std::runtime_error&) { threw = true; }
            require(threw, "run without a loaded game must be rejected");
            threw = false;
            try { core::LibretroHost second(backend, {}, 0.2f, temp.dir, temp.dir); }
            catch (const std::runtime_error&) { threw = true; }
            require(threw, "second simultaneous host must be rejected");
            host.load(argv[1], rom);
            threw = false;
            try { host.load(argv[1], rom); } catch (const std::runtime_error&) { threw = true; }
            require(threw, "double load must be rejected");
        }
        for (int pass = 1; pass <= 2; ++pass) {
            TestBackend backend;
            core::LibretroHost host(backend, {}, 0.2f, temp.dir, temp.dir);
            host.load(argv[1], rom);
            require(backend.received_audio == std::vector<int16_t>{10, 20, 30, 40, 50, 60},
                    "startup audio must be delivered in order after configuration");
            host.run(stop);
            require(backend.video_frames == 1 && backend.left == pass && backend.right == pass + 1,
                    "callbacks or state/SRAM restoration");
            require(backend.received_audio.size() == 8, "runtime audio delivery");
        }
        require(std::filesystem::file_size(temp.dir / "game.state") == sizeof(unsigned), "state persistence");
        require(std::filesystem::file_size(temp.dir / "game.srm") == 4, "SRAM persistence");
        {
            // --no-restore: existing saves must be ignored, so the core starts from scratch.
            TestBackend backend;
            core::LibretroHost host(backend, {}, 0.2f, temp.dir, temp.dir, false);
            host.load(argv[1], rom);
            host.run(stop);
            require(backend.left == 1 && backend.right == 2, "no-restore must start from scratch");
        }
        {
            // A stop flag raised before run() must prevent any frame from
            // executing while still persisting state and SRAM cleanly.
            const auto rom3 = temp.dir / "game3.bin";
            { std::ofstream file(rom3, std::ios::binary); file.write("rom", 3); }
            volatile std::sig_atomic_t stopped = 1;
            TestBackend backend;
            core::LibretroHost host(backend, {}, 0.2f, temp.dir, temp.dir);
            host.load(argv[1], rom3);
            host.run(stopped);
            require(backend.video_frames == 0, "stop flag must prevent frames");
            require(std::filesystem::file_size(temp.dir / "game3.state") == sizeof(unsigned),
                    "stopped run still persists state");
            require(std::filesystem::file_size(temp.dir / "game3.srm") == 4,
                    "stopped run still persists SRAM");
        }
        { std::ofstream file(temp.dir / "game.state", std::ios::binary | std::ios::trunc); file.put(0); }
        bool rejected = false;
        try {
            TestBackend backend;
            core::LibretroHost host(backend, {}, 0.2f, temp.dir, temp.dir);
            host.load(argv[1], rom);
        } catch (const std::runtime_error&) { rejected = true; }
        require(rejected && std::filesystem::file_size(temp.dir / "game.state") == 1, "corrupt state must not be overwritten");
        const auto rom2 = temp.dir / "game2.bin";
        { std::ofstream file(rom2, std::ios::binary); file.write("rom", 3); }
        { std::ofstream file(temp.dir / "game2.srm", std::ios::binary); file.write("xx", 2); }
        require(load_fails(argv[1], rom2), "mismatched SRAM size must be rejected");
        require(std::filesystem::file_size(temp.dir / "game2.srm") == 2, "mismatched SRAM must not be overwritten");
        std::cout << "host integration tests passed\n";
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
