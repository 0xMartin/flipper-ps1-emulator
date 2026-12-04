#pragma once
#include "dsp/display_pipeline.h"
#include "input/input_mapper.h"
#include <cstddef>
#include <cstdint>

namespace backend
{
    
    class IDisplayBackend
    {
    public:
        virtual ~IDisplayBackend() = default;
        virtual void present(const dsp::Frame &frame) = 0;
    };

    class IAudioBackend
    {
    public:
        virtual ~IAudioBackend() = default;
        virtual void configure(double sample_rate) = 0;
        virtual void submit(const int16_t *samples, std::size_t frames) = 0;
    };

    class IInputBackend
    {
    public:
        virtual ~IInputBackend() = default;
        virtual bool poll(input::InputMapper &mapper) = 0;
    };

    class Backend : public IDisplayBackend, public IAudioBackend, public IInputBackend
    {
    public:
        ~Backend() override = default;
    };

} // namespace backend
