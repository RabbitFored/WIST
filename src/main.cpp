#include <Arduino.h>
#include <esp_system.h>

static const uint32_t SERIAL_BAUD = 115200;
static const uint32_t USB_WAIT_TIMEOUT_MS = 2000;
static const uint32_t HEARTBEAT_INTERVAL_MS = 1000;

static uint32_t last_heartbeat_ms = 0;
static uint32_t heartbeat_count = 0;

static const char *reset_reason_to_str(esp_reset_reason_t reason) {
    switch (reason) {
        case ESP_RST_POWERON:   return "POWERON";
        case ESP_RST_EXT:       return "EXT";
        case ESP_RST_SW:        return "SW";
        case ESP_RST_PANIC:     return "PANIC";
        case ESP_RST_INT_WDT:   return "INT_WDT";
        case ESP_RST_TASK_WDT:  return "TASK_WDT";
        case ESP_RST_WDT:       return "WDT";
        case ESP_RST_DEEPSLEEP: return "DEEPSLEEP";
        case ESP_RST_BROWNOUT:  return "BROWNOUT";
        case ESP_RST_SDIO:      return "SDIO";
        default:                return "UNKNOWN";
    }
}

static void print_system_info() {
    const uint64_t chip_id = ESP.getEfuseMac();

    Serial.println();
    Serial.println("========================================");
    Serial.println("  W.I.S.T. P0.1 - Minimal Boot Firmware ");
    Serial.println("========================================");
    Serial.printf("Boot status    : OK (reset_reason=%s)\n", reset_reason_to_str(esp_reset_reason()));
    Serial.printf("Chip           : %s rev %u (%u cores @ %u MHz)\n",
                  ESP.getChipModel(),
                  ESP.getChipRevision(),
                  ESP.getChipCores(),
                  ESP.getCpuFreqMHz());
    Serial.printf("Chip ID (MAC)  : %04X%08X\n",
                  (uint16_t)(chip_id >> 32),
                  (uint32_t)chip_id);
    Serial.printf("SDK / IDF      : %s\n", ESP.getSdkVersion());

    const uint32_t flash_bytes = ESP.getFlashChipSize();
    Serial.printf("Flash          : %u bytes (%.2f MB) @ %u MHz\n",
                  flash_bytes,
                  flash_bytes / (1024.0f * 1024.0f),
                  ESP.getFlashChipSpeed() / 1000000U);
    Serial.printf("Sketch         : %u bytes used, %u bytes free\n",
                  ESP.getSketchSize(),
                  ESP.getFreeSketchSpace());

    if (psramFound()) {
        Serial.printf("PSRAM          : AVAILABLE (%u bytes total, %u bytes free)\n",
                      ESP.getPsramSize(),
                      ESP.getFreePsram());
    } else {
        Serial.println("PSRAM          : NOT FOUND");
    }

    Serial.printf("Heap           : %u bytes total, %u bytes free, %u bytes min free\n",
                  ESP.getHeapSize(),
                  ESP.getFreeHeap(),
                  ESP.getMinFreeHeap());
    Serial.println("Peripherals    : NOT INITIALISED (minimal P0.1)");
    Serial.println("========================================");
}

void setup() {
    Serial.begin(SERIAL_BAUD);

    // Non-blocking wait for USB CDC host so boot proceeds even without a monitor.
    const uint32_t start_ms = millis();
    while (!Serial && (millis() - start_ms) < USB_WAIT_TIMEOUT_MS) {
        delay(10);
    }

    print_system_info();
    last_heartbeat_ms = millis();
}

void loop() {
    const uint32_t now_ms = millis();
    if (now_ms - last_heartbeat_ms >= HEARTBEAT_INTERVAL_MS) {
        last_heartbeat_ms += HEARTBEAT_INTERVAL_MS;
        heartbeat_count++;

        Serial.printf("[HEARTBEAT #%lu] uptime=%lus heap_free=%u psram_free=%u\n",
                      (unsigned long)heartbeat_count,
                      (unsigned long)(now_ms / 1000UL),
                      ESP.getFreeHeap(),
                      psramFound() ? ESP.getFreePsram() : 0U);
    }
    delay(10);
}
