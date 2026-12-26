# W.I.S.T. Research: I2C Enterprise Diagnostics

This document compiles our foundational teardown of the internal I2C bus and the logic required to accurately probe the W.I.S.T. motherboard.

## 1. The I2C Network
The ESP32-S3 `Wire.h` library manages a miniature "telephone network" across Pins `10 (SCL)` and `11 (SDA)`. 
A pure I2C diagnostic scan works by iterating sequentially through all `127` possible hex addresses, opening a transmission, and immediately ending it with zero data bytes sent.

### Analyzing the `Wire.endTransmission()` Return Codes
The electrical physics of the bus return specific integers:
* **Code `0` (Success):** The hardware chip located at the address pulled the physical voltage down to `0V` to scream `ACK` (Acknowledge).
* **Code `1` (Buffer Overflow):** The dataset exceeded memory queues (usually `128 bytes`). In a raw scanner, this is mathematically impossible to hit because we send `0` bytes of data payload.
* **Code `2` / `3` (NACK - No Acknowledge):** An empty address. The ping went out, but the voltage stayed at `3.3V` because nobody answered. This happens for ~123 empty addresses during a scan, so we silently ignore these to prevent terminal spam.
* **Code `4` (Catastrophic Error):** Handled separately in our scanner. This means the hardware is physically broken (e.g., clock wire short-circuited to ground, two chips colliding). An engineer must be explicitly alerted if `4` occurs.

## 2. The Custom Hardware Flaw (TCA9554 IO Expander)
A textbook, raw Arduino I2C scanner fails on the W.I.S.T. motherboard because of its custom power architecture.

* **The Problem:** The display's Touch Screen (`0x53`) receives its electrical power/reset trigger not from the main battery, but from the **TCA9554 IO Expander** (`0x20`). 
* **The Result:** If you run a textbook I2C scan, it will cleanly locate the Expander (`0x20`), the RTC (`0x51`), and the IMU (`0x6B`), but completely fail to find the Touch Screen. The Touch Screen silicon is asleep!
* **The Enterprise Fix:** We permanently patched `examples/i2cscan.cpp` to explicitly turn on the IO Expander's master power (`0xFF`) and delay for `100ms` before commencing the radar sweep. This ensures all sleeping components boot up and dynamically prove their presence on the bus.

---
*Ensuring dynamic boot phases in all hardware interaction.*
