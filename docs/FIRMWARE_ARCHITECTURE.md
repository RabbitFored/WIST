# WIST Genesis — firmware foundation (M0)

WIST is a wearable interface to MANDEVILLA, an extensible personal-device ecosystem.
CALYX (Cat) is the ambient, conservative operating profile; COROLLA (Fox) is a
bounded, explicitly requested higher-resource profile. The profiles are not
separate processors, AI agents, or security roles.

## Hardware baseline and scope

- Current board: Waveshare ESP32-S3-Touch-LCD-1.46B, 412 x 412 LCD, SPD2010.
- Preserve PlatformIO / Arduino C++ and the existing examples; no dependency or
  pin changes in M0. Revisit Rust after baseline measurements and adapter validation.
- Use the current board as a lab platform before designing the second PCB.
- Battery selection, current measurements, mechanical clearance, charger safety
  and wake-source validation are outstanding. No battery runtime claims yet.

## Layers

1. Portable policy core: timeouts, events, ambient/active profile, resource intent.
2. Board adapter (M1): display/backlight, touch, RTC, IMU, power telemetry; one I2C
   owner and error handling. Review example pin mapping and expander writes
   against the exact revision before enabling outputs.
3. WIST UI (M2): low-refresh glance screen, action launcher, status and feedback.
4. MANDEVILLA link (M3): capability discovery, authenticated pairing, typed
   request/result messages, expiry and replay protection, explicit confirmation
   for sensitive actions. An external node can execute compute-heavy tasks.
   A profile transition never grants permission to control another device.

## M0 behavior

| Condition | Policy intent |
| --- | --- |
| Boot or battery unknown | CALYX, no network allowance |
| 15 seconds without activity | Screen off intent |
| Local COROLLA request with known normal battery | Temporary network allowance |
| 60 seconds after COROLLA entry | Return to CALYX |
| Reserve/unknown battery or explicit exit | Cancel COROLLA |
| Screen off and no COROLLA session | Eligible for standby evaluation |

These timeout values are prototype defaults, not measured optimal settings.
The core is allocation-free and hardware independent. A network allowance is
not an instruction to connect. Standby eligibility is not permission to enter
sleep until the board adapter checks wake sources, pending tasks, driver state,
storage and reconnect behavior. This is a 32-bit monotonic millisecond clock;
dispatch must run regularly and elapsed time must not span an entire wrap.

## USB bench bring-up

From the repository root with a desktop C++ compiler:

    g++ -std=c++11 -Wall -Wextra -Werror -pedantic -I firmware/core/include firmware/core/tests/core_test.cpp -o /tmp/wist_core_test
    /tmp/wist_core_test

The tests exercise boot, inactivity, explicit activation, timeout, reserve,
unknown battery, explicit exit and clock rollover. Run with assertions enabled.

After installing PlatformIO (ESP build not tested in the authoring environment):

    pio run -e WIST
    pio run -e WIST -t upload
    pio device monitor -b 115200

Build before uploading. With USB connected, send these single characters:
a = activity, n = normal battery simulation, c = request COROLLA, r = reserve
simulation, u = unknown, x = exit, ? = status. Confirm policy transitions in
the serial monitor. No screen, radio, sleep or charger is physically controlled
by M0. Battery status is purely simulated. Use the next milestone to implement
and test real hardware drivers.

## Hardware acceptance gates

M1: verify board revision and current on USB; initialize display/touch/RTC safely;
measure display/backlight, idle, radio bursts, wake and sleep independently with
appropriate equipment. Do not infer total board current from chip datasheets.
Confirm touch/wake reliability and discard any hardware adapter that writes
unrelated expander outputs. Use a compatible protected battery and verified
charger specifications before wearable battery operation.

M2: implement glance view, action launcher and actual timed display policy;
record latency, current, reset and recovery behavior.

M3: pair to a single MANDEVILLA companion, test one authorized reversible action,
offline behavior, disconnected states and fail-closed permissions.

PCB V2 gate: measured power budget, real user interactions, required radios and
peripherals, mechanical envelope, validated charge/protection design and target
runtime. Only then select components and design a custom PCB.

## References

- Board: https://www.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.46B
- ESP32-S3 sleep modes: https://docs.espressif.com/projects/esp-idf/en/stable/esp32s3/api-reference/system/sleep_modes.html

ESP-IDF documentation describes chip sleep behavior; verify actual feature/API
availability against the Arduino core bundled by the existing PlatformIO setup.
