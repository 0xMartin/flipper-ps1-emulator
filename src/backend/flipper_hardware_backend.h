#pragma once
#include "backend/backend.h"

namespace backend
{

    class FlipperHardwareBackend final : public Backend
    {
    public:
        FlipperHardwareBackend();
        void present(const dsp::Frame &frame) override;
        void configure(double sample_rate) override;
        void submit(const int16_t *samples, std::size_t frames) override;
        bool poll(input::InputMapper &mapper) override;

    private:
        void send_frame_to_rp2350b(const uint8_t *data, std::size_t len);
    };
    
} // namespace backend
