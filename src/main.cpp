#include <Arduino.h>
#include "../firmware/core/include/wist/core.hpp"

using namespace wist;
// USB-only policy bring-up. Battery events are simulated; outputs are not actuated.
static Core core(0);

static const char* batteryName(Battery battery) {
    switch (battery) {
    case Battery::Normal: return "normal (simulated)";
    case Battery::Reserve: return "reserve (simulated)";
    default: return "unknown";
    }
}

static void report() {
    const auto policy = core.policy();
    Serial.printf("mode=%s battery=%s screen=%s network_allowed=%s standby_eligible=%s\n",
        core.mode() == Mode::Calyx ? "CALYX" : "COROLLA",
        batteryName(core.battery()),
        policy.screen ? "on" : "off",
        policy.network_allowed ? "yes" : "no",
        policy.standby_eligible ? "yes" : "no");
}

void setup() {
    Serial.begin(115200);
    core = Core(millis());
    Serial.println("WIST Genesis: USB policy diagnostics only.");
    Serial.println("a=activity c=Corolla x=exit n=normal r=reserve u=unknown ?=status");
    report();
}

void loop() {
    const auto before = core.policy();
    const auto before_mode = core.mode();
    const uint32_t now = millis();
    core.dispatch(Event::Tick, now);
    const auto after = core.policy();
    if (before.screen != after.screen || before_mode != core.mode() ||
        before.network_allowed != after.network_allowed ||
        before.standby_eligible != after.standby_eligible) report();
    if (Serial.available()) {
        const char input = Serial.read();
        switch (input) {
        case 'a': core.dispatch(Event::Activity, now); break;
        case 'c': core.dispatch(Event::LocalCorollaRequest, now); break;
        case 'x': core.dispatch(Event::EndCorolla, now); break;
        case 'n': core.dispatch(Event::BatteryNormal, now); break;
        case 'r': core.dispatch(Event::BatteryReserve, now); break;
        case 'u': core.dispatch(Event::BatteryUnknown, now); break;
        case '?': break;
        default: delay(10); return;
        }
        report();
    }
    delay(10);
}
