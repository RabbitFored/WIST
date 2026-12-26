# W.I.S.T. Research Wiki

This folder is the single source of truth for all hardware discoveries, architectural decisions, subsystem teardowns, and engineering lessons for Project W.I.S.T.

---

## 📌 Structure

```
.research/
├── 01_hardware/        ← Physical chips, GPIO pins, I2C wiring
├── 02_firmware/        ← Code architecture and framework decisions  
├── 03_subsystems/      ← Per-chip teardowns (display, touch, rtc, imu...)
├── 04_os_design/       ← FreeRTOS, state machines, power management strategy
└── 05_lessons_learned/ ← Bugs, hardware quirks, and hard-earned fixes
```

---

## 📙 01 — Hardware
* **[Pinout Map](./01_hardware/pinout_map.md)**: Master reference for all GPIO pins and I2C addresses.
* **[I2C Fundamentals](./01_hardware/i2c_fundamentals.md)**: I2C bus physics, return codes, and the hardware wakeup sequencing requirement.

## ⚙️ 02 — Firmware
* **[Architecture Decisions](./02_firmware/architecture_decisions.md)**: Why Arduino C++, `qio_opi` memory mapping, USB MSC plans, and LVGL configuration.

## 🔬 03 — Subsystems
* *(Populated as we teardown each peripheral example file)*

## 🗺️ 04 — OS Design
* **[Roadmap](./04_os_design/roadmap.md)**: The 4-phase master plan from isolated examples to a unified FreeRTOS Operating System.

## 🐛 05 — Lessons Learned
* *(Populated as we encounter and resolve hardware/software quirks)*
