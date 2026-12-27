#include <stdatomic.h>
#include "esp_bt.h"
#include "esp_bt_main.h"
#include "esp_gap_ble_api.h"
#include "esp_hidd.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

enum { IDLE, PAIRING, CONNECTED, FAILED };
static atomic_int state;
static atomic_bool adv_ready, hid_ready, adv_pending, release_pending, secure;
static esp_hidd_dev_t *device;
static esp_timer_handle_t pairing_timer;
static atomic_int pause_result;
static bool initialized;

// Consumer Control report 1, a single explicit Pause usage (0xB1).
static const uint8_t pause_map[] = {
    0x05, 0x0c, 0x09, 0x01, 0xa1, 0x01, 0x85, 0x01,
    0x09, 0xb1, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x01, 0x81, 0x02,
    0x75, 0x07, 0x95, 0x01, 0x81, 0x03, 0xc0
};
static esp_hid_raw_report_map_t maps[] = {
    { .data = pause_map, .len = sizeof(pause_map) }
};
static esp_hid_device_config_t config = {
    .vendor_id = 0xffff, .product_id = 1, .version = 1,
    .device_name = "WIST Media", .manufacturer_name = "WIST", .serial_number = "1",
    .report_maps = maps, .report_maps_len = 1
};
static uint8_t hid_uuid[] = {0x12, 0x18};
static esp_ble_adv_data_t adv_data = {
    .include_name = true, .appearance = 0x03c0,
    .service_uuid_len = sizeof(hid_uuid), .p_service_uuid = hid_uuid,
    .flag = ESP_BLE_ADV_FLAG_GEN_DISC | ESP_BLE_ADV_FLAG_BREDR_NOT_SPT
};
static esp_ble_adv_params_t adv = {
    .adv_int_min = 0x30, .adv_int_max = 0x60, .adv_type = ADV_TYPE_IND,
    .own_addr_type = BLE_ADDR_TYPE_PUBLIC, .channel_map = ADV_CHNL_ALL,
    .adv_filter_policy = ADV_FILTER_ALLOW_SCAN_ANY_CON_ANY
};

static void start_advertising(void)
{
    if (state != PAIRING || !adv_ready || !hid_ready ||
        !atomic_exchange(&adv_pending, false)) return;
    if (esp_ble_gap_start_advertising(&adv) != ESP_OK) state = FAILED;
}

static void gap_event(esp_gap_ble_cb_event_t event, esp_ble_gap_cb_param_t *param)
{
    switch (event) {
    case ESP_GAP_BLE_ADV_DATA_SET_COMPLETE_EVT:
        adv_ready = param->adv_data_cmpl.status == ESP_BT_STATUS_SUCCESS;
        if (adv_ready) start_advertising();
        else state = FAILED;
        break;
    case ESP_GAP_BLE_ADV_START_COMPLETE_EVT:
        if (param->adv_start_cmpl.status != ESP_BT_STATUS_SUCCESS) state = FAILED;
        else if (state != PAIRING && state != CONNECTED) esp_ble_gap_stop_advertising();
        break;
    case ESP_GAP_BLE_SEC_REQ_EVT:
        esp_ble_gap_security_rsp(param->ble_security.ble_req.bd_addr, state == PAIRING);
        break;
    case ESP_GAP_BLE_AUTH_CMPL_EVT:
        secure = param->ble_security.auth_cmpl.success && state == PAIRING;
        if (secure) {
            state = CONNECTED;
            esp_timer_stop(pairing_timer);
        } else {
            esp_ble_gap_disconnect(param->ble_security.auth_cmpl.bd_addr);
        }
        break;
    default: break;
    }
}

static void hid_event(void *arg, esp_event_base_t base, int32_t event, void *data)
{
    if (event == ESP_HIDD_START_EVENT) {
        hid_ready = true;
        start_advertising();
    } else if (event == ESP_HIDD_DISCONNECT_EVENT) {
        secure = false;
        state = IDLE;
    }
}

static void finish_pairing(void *arg)
{
    int pairing = PAIRING;
    if (atomic_compare_exchange_strong(&state, &pairing, IDLE)) {
        adv_pending = false;
        esp_ble_gap_stop_advertising();
    }
}

static void send_pause(void *arg)
{
    int result = -1;
    uint8_t value = 1;
    if (secure && esp_hidd_dev_connected(device) &&
        esp_hidd_dev_input_set(device, 0, 1, &value, sizeof(value)) == ESP_OK) {
        vTaskDelay(pdMS_TO_TICKS(80));
        value = 0;
        if (secure && esp_hidd_dev_connected(device) &&
            esp_hidd_dev_input_set(device, 0, 1, &value, sizeof(value)) == ESP_OK) result = 1;
    }
    pause_result = result;
    release_pending = false;
    vTaskDelete(NULL);
}

int wist_media_pause_result(void)
{
    return atomic_exchange(&pause_result, 0);
}

static esp_err_t init_media(void)
{
    esp_bt_controller_config_t controller = BT_CONTROLLER_INIT_CONFIG_DEFAULT();
    esp_ble_auth_req_t auth = ESP_LE_AUTH_BOND;
    esp_ble_io_cap_t io = ESP_IO_CAP_NONE;
    uint8_t keys = ESP_BLE_ENC_KEY_MASK | ESP_BLE_ID_KEY_MASK;
    const esp_timer_create_args_t pairing_args = { .callback = finish_pairing, .name = "media_pair" };
    if (esp_timer_create(&pairing_args, &pairing_timer) != ESP_OK ||
        esp_bt_controller_init(&controller) != ESP_OK ||
        esp_bt_controller_enable(ESP_BT_MODE_BLE) != ESP_OK ||
        esp_bluedroid_init() != ESP_OK || esp_bluedroid_enable() != ESP_OK ||
        esp_ble_gap_register_callback(gap_event) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_AUTHEN_REQ_MODE, &auth, sizeof(auth)) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_IOCAP_MODE, &io, sizeof(io)) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_SET_INIT_KEY, &keys, sizeof(keys)) != ESP_OK ||
        esp_ble_gap_set_security_param(ESP_BLE_SM_SET_RSP_KEY, &keys, sizeof(keys)) != ESP_OK ||
        esp_hidd_dev_init(&config, ESP_HID_TRANSPORT_BLE, hid_event, &device) != ESP_OK ||
        esp_ble_gap_set_device_name(config.device_name) != ESP_OK) return ESP_FAIL;
    return esp_ble_gap_config_adv_data(&adv_data);
}

int wist_media_state(void)
{
    return state;
}

bool wist_media_pair(void)
{
    static bool init_attempted;
    if (state == CONNECTED || state == PAIRING) return true;
    if (!init_attempted) {
        init_attempted = true;
        initialized = init_media() == ESP_OK;
    }
    if (!initialized || esp_timer_start_once(pairing_timer, 60 * 1000000) != ESP_OK) {
        state = FAILED;
        return false;
    }
    state = PAIRING;
    adv_pending = true;
    start_advertising();
    return state != FAILED;
}

bool wist_media_pause(void)
{
    if (state != CONNECTED || !secure || !esp_hidd_dev_connected(device) ||
        atomic_exchange(&release_pending, true)) return false;
    if (xTaskCreate(send_pause, "wist_pause", 3072, NULL, 4, NULL) != pdPASS) {
        release_pending = false;
        return false;
    }
    return true;
}
