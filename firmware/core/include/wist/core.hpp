#pragma once
#include <stdint.h>

namespace wist {

enum class Mode : uint8_t { Calyx, Corolla };
enum class Battery : uint8_t { Unknown, Normal, Reserve };
enum class Event : uint8_t {
    Activity, LocalCorollaRequest, EndCorolla, Tick,
    BatteryNormal, BatteryReserve, BatteryUnknown
};

struct Policy {
    bool screen;
    bool network_allowed;
    bool standby_eligible;
};

class Core {
public:
    static constexpr uint32_t screen_timeout_ms = 15000;
    static constexpr uint32_t corolla_timeout_ms = 60000;

    explicit Core(uint32_t now)
        : last_activity_(now), corolla_started_(now) {}

    void dispatch(Event event, uint32_t now) {
        // Apply time limits even when an event arrives without a periodic tick.
        if (mode_ == Mode::Corolla && now - corolla_started_ >= corolla_timeout_ms)
            mode_ = Mode::Calyx;
        switch (event) {
        case Event::Activity:
            last_activity_ = now;
            break;
        case Event::LocalCorollaRequest:
            last_activity_ = now;
            if (battery_ == Battery::Normal && mode_ != Mode::Corolla) {
                mode_ = Mode::Corolla;
                corolla_started_ = now;
            }
            break;
        case Event::EndCorolla:
            mode_ = Mode::Calyx;
            break;
        case Event::BatteryNormal:
            battery_ = Battery::Normal;
            break;
        case Event::BatteryReserve:
            battery_ = Battery::Reserve;
            mode_ = Mode::Calyx;
            break;
        case Event::BatteryUnknown:
            battery_ = Battery::Unknown;
            mode_ = Mode::Calyx;
            break;
        case Event::Tick:
            break;
        }
        screen_ = (now - last_activity_ < screen_timeout_ms);
        // Reset an expired activity timer to avoid a spurious wake on clock wrap.
        if (!screen_) last_activity_ = now - screen_timeout_ms;
    }

    Mode mode() const { return mode_; }
    Battery battery() const { return battery_; }
    Policy policy() const {
        const bool active = mode_ == Mode::Corolla && battery_ == Battery::Normal;
        return {screen_, active, !screen_ && !active};
    }

private:
    Mode mode_ = Mode::Calyx;
    Battery battery_ = Battery::Unknown;
    bool screen_ = true;
    uint32_t last_activity_;
    uint32_t corolla_started_;
};
} // namespace wist
