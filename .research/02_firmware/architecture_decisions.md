# W.I.S.T. Architecture & Hardware Research Log 

This document tracks the foundational engineering decisions, hardware quirks, and configuration logic for Project W.I.S.T. (Wireless Interface for Security & Telemetry).

## 1. Core Framework Decisions
* **Why Arduino C++ over Pure C (ESP-IDF) or Rust?**
  While Rust offers memory safety and ESP-IDF offers bare-metal performance, Arduino C++ was selected as the optimal wrapper. It provides direct, highly optimized access to the hardware while allowing us to utilize the massive open-source ecosystem for the **LVGL Graphics Library**. Writing custom graphics and sensor drivers in Rust for the ESP32 is still highly experimental and lacks community support.
* **Why PlatformIO over the Arduino IDE?**
  PlatformIO allows us to manage complex multi-file compilation, specific memory mapping, and dependency locking (`lvgl@8.3.11`) safely through `platformio.ini` instead of hidden global configs.

## 2. Hardware Architecture & `platformio.ini` Logic

### Memory Wiring (The `qio_opi` Decision)
* **The Problem:** The Waveshare ESP32-S3 module uses a mixed-bandwidth memory architecture. 
* **The Decision (`board_build.arduino.memory_type = qio_opi`):** The Flash memory chip uses 4 physical wires (QIO), while the ultra-premium PSRAM chip uses 8 wires (OPI). We explicitly define `qio_opi` because assigning uniform bandwidth causes the CPU to request data on non-existent physical traces, resulting in instant fatal crashes.

### Partitioning & The 16MB Limit
* **The Setup:** `partitions.csv` breaks the 16MB silicon down into strict walls:
  * `factory` (3MB): The compiled C++ OS.
  * `ffat` (528KB): A FAT filesystem segment.
  * `model` (5.9MB): A SPIFFS filesystem.
* **Why SPIFFS for `model`?** SPIFFS is resilient against power-loss corruption compared to FAT. This section is explicitly for storing AI models, custom UI assets, and logging.
* **Why leave free space?** We intentionally utilize less than 10MB of the 16MB total. This prevents premature wear-leveling failure on the flash chip and gives us massive expansion room if the OS requires a 4MB physical partition later.

## 3. Peripheral Hardware Quirks

### I2C Bus & The TCA9554 IO Expander
The ESP32-S3 severely lacks enough physical GPIO pins for a smartwatch.
* **The Decision:** We use the TCA9554 IO Expander (Address `0x20`) as a physical traffic light. It handles the raw reset electrical switches for the Touch Screen and the Display. 

### The Touch Screen vs. SD Card Conflict
* **The Discovery:** Testing in `tapButton.cpp` revealed that pushing all TCA9554 pins HIGH powers the Touch system but *disables* the SD Card slot.
* **The Implication:** The manufacturer wired the SD Card reader and the Touch FPC ribbon to share or contest the same power/SPI rails. 
* **The Future Setup:** The OS architecture will require a C++ state machine capable of gracefully multiplexing power between the Touch engine and SD engine without the user noticing.

## 4. Advanced PC Interface Decisions

### USB Native Mode (MSC Support)
* **The Configuration:** `-D ARDUINO_USB_CDC_ON_BOOT=1` and `-D ARDUINO_USB_MODE=1`.
* **The "Why":** Standard ESP32 boards require a secondary chip (like a CH340) to negotiate with a PC. Because we enabled Native USB modes, the ESP32-S3 directly routes its brain to the USB cable. 
* **The Ultimate Goal:** This decision unlocks **USB MSC (Mass Storage Class)**. It ensures that down the roadmap, we can program a mode where W.I.S.T. acts like a standard thumb drive when plugged into a PC. A user can drag-and-drop massive AI models or MP3s to the onboard SD card via their laptop's native file explorer with zero extra software required.

## 5. LVGL Graphics Rules
* **No `lv_conf.h`:** We use `-D LV_CONF_SKIP=1` to eliminate the massive, bloated 1000-line configuration file typical of LVGL. Instead, we command standard macros globally.
* **Color Depth (`LV_COLOR_DEPTH=16`):** The physical circular screen has hardware physics mapped to RGB565 (16-bit color). Sending 32-bit graphical signals results in a corrupted "psychedelic" split-screen state.

---
*Document formulated during the initial architectural teardown phase.*
