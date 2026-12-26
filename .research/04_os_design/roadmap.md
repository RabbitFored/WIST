# W.I.S.T. Engineering Roadmap & System Strategy

Based on the isolated hardware tests in `examples/commons/`, we have verified that every peripheral (Display, Touch, RTC, IMU, Audio, BLE, WiFi) functions correctly in an isolated environment. 

This document outlines the strategy for moving from isolated script tests to a unified, production-ready Operating System inside `src/main.cpp`.

## Phase 1: The Hardware Abstraction Layer (HAL)
Currently, every example file re-writes the raw `Wire.beginTransmission(0x20)` logic to toggle the IO Expander and power switches. This monolithic style is unsustainable for a real OS.
* **Goal:** Create a `src/hal/` directory.
* **Architecture:** We will create decoupled C++ classes (e.g., `HAL_Display`, `HAL_Touch`, `HAL_Power`). This abstracts the raw hexadecimal I2C commands away from the core OS logic, allowing `main.cpp` to simply call `Hardware.Display.turnOn()`.

## Phase 2: FreeRTOS Task Dispatcher (Core OS)
The ESP32-S3 has a dual-core processor. An empty `void loop()` is not sufficient for a complex smartwatch. 
* **Goal:** Implement the FreeRTOS scheduler inside `src/main.cpp`.
* **Architecture:**
  * **Core 1 (The UI Thread):** Dedicated entirely to running the `lv_timer_handler()` for the LVGL Graphics engine. This ensures that UI animations never lag, even if the watch is downloading a large file.
  * **Core 0 (The Background Thread):** Dedicated to background network tasks (Wi-Fi NTP syncs, BLE Radar scanning, and IMU Raise-To-Wake polling).

## Phase 3: The Universal Power State Machine
The watch must survive on battery power. Currently, power logic is scattered.
* **Goal:** Create a unified `PowerManager` that controls device sleep states.
* **Architecture:** 
  * The OS will track an "Awake Timeout" clock. 
  * If the IMU `raiseToWake` triggers, the clock resets to 5 seconds.
  * If the timeout hits zero, the OS commands the HAL to shut down the LVGL display, cut power to the SD card, and drop the ESP32 CPU into `Deep Sleep` mode.

## Phase 4: UI Development (Cat Mode vs Fox Mode)
Once the underlying FreeRTOS and HAL layers are perfectly stable, we can utilize LVGL to build the Dual-Personality interface.
* **Cat Mode:** The default, battery-optimized GUI. Standard watch face, weather, and light notifications.
* **Fox Mode:** The advanced telemetry GUI. Requires building graphical interfaces for the BLE Radar (`scanner.cpp`), raw I2C logging, and potentially USB MSC mode toggling for PC interactions.
