#include "backend/flipper_hardware_backend.h"
#include <stdexcept>

namespace backend
{

    namespace
    {
        [[noreturn]] void unavailable()
        {
            throw std::runtime_error("Flipper hardware backend is not implemented: evdev, ALSA and display transport require device APIs");
        }
    }

    FlipperHardwareBackend::FlipperHardwareBackend() { unavailable(); }

    void FlipperHardwareBackend::present(const dsp::Frame &frame)
    {
        const auto packed = dsp::pack_6bit(frame);
        send_frame_to_rp2350b(packed.data(), packed.size());
    }
    
    void FlipperHardwareBackend::configure(double) { unavailable(); }
    void FlipperHardwareBackend::submit(const int16_t *, std::size_t) { unavailable(); }
    bool FlipperHardwareBackend::poll(input::InputMapper &) { unavailable(); }
    void FlipperHardwareBackend::send_frame_to_rp2350b(const uint8_t *, std::size_t) { unavailable(); }
} // namespace backend
