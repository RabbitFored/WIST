use esp_idf_sys as sys;

use super::{ssid_label, ApEntry, ScanResult};

const MAX_AP_RESULTS: usize = 6;

#[derive(Default)]
pub(super) struct Radio {
    initialized: bool,
    stop_pending: bool,
}

fn check(code: sys::esp_err_t, message: &'static str) -> Result<(), &'static str> {
    if code == sys::ESP_OK {
        Ok(())
    } else {
        log_error(message, code);
        Err(message)
    }
}

fn log_error(message: &str, code: sys::esp_err_t) {
    crate::hal::usb_serial::write_line(&format!("[WARN] RADAR {message} (ESP code {code})"));
}

fn ensure_event_loop() -> Result<(), &'static str> {
    // Radar scans at the Wi-Fi driver layer and does not create an IP interface.
    let code = unsafe { sys::esp_event_loop_create_default() };
    if code == sys::ESP_ERR_INVALID_STATE {
        Ok(())
    } else {
        check(code, "EVENT LOOP FAILED")
    }
}

fn init_wifi() -> Result<(), &'static str> {
    let cfg = sys::wifi_init_config_t {
        osi_funcs: core::ptr::addr_of_mut!(sys::g_wifi_osi_funcs),
        wpa_crypto_funcs: unsafe { sys::g_wifi_default_wpa_crypto_funcs },
        static_rx_buf_num: sys::CONFIG_ESP_WIFI_STATIC_RX_BUFFER_NUM as i32,
        dynamic_rx_buf_num: sys::CONFIG_ESP_WIFI_DYNAMIC_RX_BUFFER_NUM as i32,
        tx_buf_type: sys::CONFIG_ESP_WIFI_TX_BUFFER_TYPE as i32,
        static_tx_buf_num: 0,
        dynamic_tx_buf_num: sys::CONFIG_ESP_WIFI_DYNAMIC_TX_BUFFER_NUM as i32,
        rx_mgmt_buf_type: 0,
        rx_mgmt_buf_num: 5,
        cache_tx_buf_num: 0,
        csi_enable: 0,
        ampdu_rx_enable: 0,
        ampdu_tx_enable: 0,
        amsdu_tx_enable: 0,
        nvs_enable: 0,
        nano_enable: 0,
        rx_ba_win: 6,
        wifi_task_core_id: 0,
        beacon_max_len: 752,
        mgmt_sbuf_num: 32,
        feature_caps: sys::WIFI_FEATURE_CAPS as u64,
        sta_disconnected_pm: false,
        espnow_max_encrypt_num: 0,
        tx_hetb_queue_num: 0,
        dump_hesigb_enable: false,
        wifi_task_stack_size: 4096,
        magic: sys::WIFI_INIT_CONFIG_MAGIC as i32,
    };
    check(unsafe { sys::esp_wifi_init(&cfg) }, "WIFI INIT FAILED")
}

impl Radio {
    pub(super) fn scan(&mut self) -> ScanResult {
        // Retry unfinished cleanup before starting a new scan.
        self.shutdown()?;
        ensure_event_loop()?;
        init_wifi()?;
        self.initialized = true;

        let result = self.start_and_collect();
        self.shutdown().and(result)
    }

    fn start_and_collect(&mut self) -> ScanResult {
        check(
            unsafe { sys::esp_wifi_set_mode(sys::wifi_mode_t_WIFI_MODE_STA) },
            "WIFI MODE FAILED",
        )?;
        self.stop_pending = true;
        check(unsafe { sys::esp_wifi_start() }, "WIFI START FAILED")?;
        let result = collect_results();
        if result.is_err() {
            // A failed scan or record fetch may leave a scan or its AP list behind.
            unsafe {
                let _ = sys::esp_wifi_scan_stop();
                let _ = sys::esp_wifi_clear_ap_list();
            }
        }
        result
    }

    fn shutdown(&mut self) -> Result<(), &'static str> {
        if self.stop_pending {
            let code = unsafe { sys::esp_wifi_stop() };
            if code == sys::ESP_ERR_WIFI_NOT_INIT {
                self.initialized = false;
            } else if code != sys::ESP_ERR_WIFI_NOT_STARTED {
                check(code, "WIFI STOP FAILED")?;
            }
            self.stop_pending = false;
        }
        if self.initialized {
            let code = unsafe { sys::esp_wifi_deinit() };
            if code != sys::ESP_ERR_WIFI_NOT_INIT {
                check(code, "WIFI CLEANUP FAILED")?;
            }
            self.initialized = false;
        }
        Ok(())
    }
}

fn collect_results() -> ScanResult {
    let scan_cfg: sys::wifi_scan_config_t = unsafe { core::mem::zeroed() };
    check(
        unsafe { sys::esp_wifi_scan_start(&scan_cfg, true) },
        "SCAN FAILED",
    )?;
    let mut count = 0u16;
    check(
        unsafe { sys::esp_wifi_scan_get_ap_num(&mut count) },
        "SCAN COUNT FAILED",
    )?;
    if count == 0 {
        check(
            unsafe { sys::esp_wifi_clear_ap_list() },
            "SCAN CLEANUP FAILED",
        )?;
        return Ok(Vec::new());
    }

    let mut records: [sys::wifi_ap_record_t; MAX_AP_RESULTS] = unsafe { core::mem::zeroed() };
    count = count.min(MAX_AP_RESULTS as u16);
    check(
        unsafe { sys::esp_wifi_scan_get_ap_records(&mut count, records.as_mut_ptr()) },
        "SCAN RESULTS FAILED",
    )?;
    let mut aps: Vec<_> = records
        .iter()
        .take(usize::from(count))
        .map(|record| ApEntry {
            ssid: ssid_label(&record.ssid),
            rssi: record.rssi,
        })
        .collect();
    aps.sort_by(|a, b| b.rssi.cmp(&a.rssi));
    Ok(aps)
}
