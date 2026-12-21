#include "wist/core.hpp"
#include <cassert>
#include <cstdio>
#include <cstdint>

using namespace wist;
int main() {
    Core core(0);
    assert(core.mode() == Mode::Calyx && core.battery() == Battery::Unknown);
    assert(core.policy().screen && !core.policy().network_allowed);
    core.dispatch(Event::LocalCorollaRequest, 1);
    assert(core.mode() == Mode::Calyx);
    core.dispatch(Event::Tick, 15001);
    assert(!core.policy().screen && core.policy().standby_eligible);
    core.dispatch(Event::Activity, 15002);
    assert(core.policy().screen);
    core.dispatch(Event::BatteryNormal, 15003);
    assert(core.mode() == Mode::Calyx);
    core.dispatch(Event::LocalCorollaRequest, 15004);
    assert(core.mode() == Mode::Corolla && core.policy().network_allowed);
    core.dispatch(Event::LocalCorollaRequest, 75003);
    assert(core.policy().network_allowed);
    core.dispatch(Event::Tick, 75004);
    assert(core.mode() == Mode::Calyx && !core.policy().network_allowed);
    core.dispatch(Event::LocalCorollaRequest, 75005);
    core.dispatch(Event::BatteryReserve, 75006);
    assert(core.mode() == Mode::Calyx && !core.policy().network_allowed);
    core.dispatch(Event::LocalCorollaRequest, 75007);
    assert(core.mode() == Mode::Calyx);
    core.dispatch(Event::BatteryNormal, 75008);
    core.dispatch(Event::LocalCorollaRequest, 75009);
    core.dispatch(Event::BatteryUnknown, 75010);
    assert(core.mode() == Mode::Calyx);
    core.dispatch(Event::BatteryNormal, 75011);
    core.dispatch(Event::LocalCorollaRequest, 75012);
    core.dispatch(Event::EndCorolla, 75013);
    assert(!core.policy().network_allowed);
    // millis() wrap across both timeout boundaries.
    Core wrap(UINT32_MAX - 10000u);
    wrap.dispatch(Event::BatteryNormal, UINT32_MAX - 9999u);
    wrap.dispatch(Event::LocalCorollaRequest, UINT32_MAX - 9998u);
    wrap.dispatch(Event::Tick, 5002u);
    assert(!wrap.policy().screen && wrap.policy().network_allowed);
    wrap.dispatch(Event::Activity, 50001u);
    assert(wrap.mode() == Mode::Calyx && wrap.policy().screen);
    // Expired screen remains dark through later wraps with regular dispatch.
    Core dark(0);
    dark.dispatch(Event::Tick, 15000);
    dark.dispatch(Event::Tick, UINT32_MAX - 1);
    dark.dispatch(Event::Tick, 10);
    assert(!dark.policy().screen);
    std::puts("WIST core scenarios passed");
}
