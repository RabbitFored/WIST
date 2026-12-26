# W.I.S.T. Official Pinout & Hardware Map

Because the ESP32-S3 module lacks sufficient exposed GPIO pins, the hardware utilizes both direct silicon routing and an integrated I2C IO Expander (TCA9554). This document serves as the master reference for C++ component instantiation.

## Direct ESP32-S3 GPIO Connections

| Component | Pin Number | Protocol / Notes |
| :--- | :--- | :--- |
| **I2C SDA** | `11` | Master Data Line (Shares multiple devices) |
| **I2C SCL** | `10` | Master Clock Line (Shares multiple devices) |
| **LCD CS** | `21` | SPI Chip Select |
| **LCD SCK** | `40` | SPI Clock |
| **LCD D0** | `46` | QSPI Data 0 |
| **LCD D1** | `45` | QSPI Data 1 |
| **LCD D2** | `42` | QSPI Data 2 |
| **LCD D3** | `41` | QSPI Data 3 |
| **LCD Backlight** | `5` | Digital Output (HIGH = On, LOW = Off) |
| **Touch Interrupt** | `4` | Digital Input (Triggers LOW on physical screen tap) |
| **I2S LRCK** | `38` | Audio Clock |
| **I2S BCK** | `48` | Audio Bit Clock |
| **I2S DIN** | `47` | Audio Data In |
| **Power Button** | `6` | Digital Input Pullup (Used for wake-from-deep-sleep) |
| **Power Latch** | `7` | Digital Output (Must remain HIGH to keep device powered) |
| **Battery ADC** | `8` | Analog Read (Voltage conversion math required) |

## I2C Bus Address Map (Pins 10 & 11)

| Subsystem | I2C Address | Function |
| :--- | :--- | :--- |
| **TCA9554** | `0x20` | Core IO Expander (Power routing) |
| **PCF8563** | `0x51` | RTC (Real Time Clock) |
| **SPD2010** | `0x53` | Touch Screen TDDI Controller |
| **QMI8658** | `0x6B` | IMU (Gyroscope & Accelerometer) |

## TCA9554 IO Expander Internal Pin Mapping
The TCA9554 at `0x20` expands our pin count. We must send I2C commands to toggle these.

* **`EXIO_TP_RST` (Bit 1):** Touch Screen Reset Line. Must be toggled HIGH to boot the touch engine.
* **`EXIO_LCD_RST` (Bit 2):** LCD Controller Reset Line. Must be toggled HIGH to boot the display engine.
* **Audio Amplifier Power:** Controlled by pulling all expander signals HIGH (`0xFF`).
* **SD Card Power Switch:** Conflicts with the Touch Engine power routing; requires software multiplexing.
