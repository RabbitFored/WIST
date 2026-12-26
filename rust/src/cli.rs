//! Read-only framed serial diagnostic CLI over the bounded direct USB Serial/JTAG driver.

use crate::apps::display_test::DisplayTestStats;
use crate::bsp;
use crate::build_info;
use crate::diagnostics::{self, SystemDiagnostics};
use crate::drivers::{pcf85063, qmi8658, tca9554};
use crate::error::Result;
use crate::hal::i2c::I2cBus;
use crate::hal::usb_serial::{self, write_line, UsbSerialConsole};

const MAX_CMD_LEN: usize = 64;
const MAX_CORR_ID_LEN: usize = 32;
const RX_POLL_TIMEOUT_MS: u64 = 20;

pub struct SerialCli {
    line: String,
    overflowed: bool,
    last_was_cr: bool,
}

impl SerialCli {
    pub fn new() -> Self {
        Self {
            line: String::with_capacity(MAX_CMD_LEN),
            overflowed: false,
            last_was_cr: false,
        }
    }

    pub fn poll(
        &mut self,
        console: &mut UsbSerialConsole,
        bus: &mut Option<I2cBus<'_>>,
        cached_psram_verify: &Result<usize>,
        cached_i2c_addrs: &mut Vec<u8>,
    ) {
        let mut buf = [0u8; 64];
        let n = console.read_bytes(&mut buf, RX_POLL_TIMEOUT_MS);
        for &byte in &buf[..n] {
            match byte {
                b'\r' => {
                    self.last_was_cr = true;
                    self.finish_line(bus, cached_psram_verify, cached_i2c_addrs);
                }
                b'\n' => {
                    if self.last_was_cr {
                        self.last_was_cr = false;
                        continue;
                    }
                    self.finish_line(bus, cached_psram_verify, cached_i2c_addrs);
                }
                b if (0x20..=0x7E).contains(&b) => {
                    self.last_was_cr = false;
                    if self.line.len() < MAX_CMD_LEN {
                        self.line.push(b as char);
                    } else {
                        self.overflowed = true;
                    }
                }
                _ => {
                    self.last_was_cr = false;
                }
            }
        }
    }

    fn finish_line(
        &mut self,
        bus: &mut Option<I2cBus<'_>>,
        cached_psram_verify: &Result<usize>,
        cached_i2c_addrs: &mut Vec<u8>,
    ) {
        if self.overflowed {
            self.line.clear();
            self.overflowed = false;
            emit_begin("?", "-");
            emit_err("?", "-", "line_too_long", "command exceeded 64-byte buffer");
            emit_end("?", "-", "error");
            return;
        }
        if self.line.is_empty() {
            return;
        }
        let raw = self.line.trim().to_string();
        self.line.clear();
        if raw.is_empty() {
            return;
        }
        let (cmd, corr_id) = parse_command_and_id(&raw);
        execute_command(&cmd, &corr_id, bus, cached_psram_verify, cached_i2c_addrs);
    }
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_CORR_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn parse_command_and_id(raw: &str) -> (String, String) {
    let mut parts = raw.split_whitespace();
    let Some(first) = parts.next() else {
        return (String::new(), "-".to_string());
    };
    if let Some(id) = first.strip_prefix("id=") {
        if let Some(cmd) = parts.next() {
            let safe_id = if is_valid_id(id) { id } else { "-" };
            return (cmd.to_ascii_lowercase(), safe_id.to_string());
        }
    }
    let cmd = first.to_ascii_lowercase();
    if let Some(second) = parts.next() {
        if let Some(id) = second.strip_prefix('#') {
            if is_valid_id(id) {
                return (cmd, id.to_string());
            }
        }
    }
    (cmd, "-".to_string())
}

fn emit_begin(cmd: &str, id: &str) {
    write_line(&format!(
        "@WIST CMD BEGIN cmd={} id={} proto={}",
        cmd,
        id,
        build_info::PROTOCOL_VERSION
    ));
}

fn emit_err(cmd: &str, id: &str, code: &str, msg: &str) {
    write_line(&format!(
        "@WIST CMD ERR cmd={} id={} code={} msg={}",
        cmd, id, code, msg
    ));
}

fn emit_end(cmd: &str, id: &str, status: &str) {
    write_line(&format!(
        "@WIST CMD END cmd={} id={} status={}",
        cmd, id, status
    ));
}

pub fn print_help() {
    write_line("Commands (read-only): help | info | mem | psram | i2c | diag");
    write_line("Optional correlation: '<cmd> #<id>' or 'id=<id> <cmd>' (alnum, '-', '_')");
}

pub fn run_i2c_scan(bus: &mut Option<I2cBus<'_>>, cached_addrs: &mut Vec<u8>) -> bool {
    let Some(i2c) = bus.as_mut() else {
        write_line("I2C scan: bus not initialized");
        return false;
    };
    let found = i2c.scan();
    *cached_addrs = found.clone();
    write_line(&format!(
        "I2C scan (SDA={}, SCL={}, {} kHz): {} device(s) found",
        bsp::i2c::SDA_GPIO,
        bsp::i2c::SCL_GPIO,
        bsp::i2c::DIAGNOSTIC_FREQ_HZ / 1000,
        found.len()
    ));
    for addr in found {
        write_line(&format!("  - 0x{addr:02X}: {}", bsp::identify_i2c_device(addr)));
    }
    true
}

pub fn run_peripheral_diagnostics(bus: &mut Option<I2cBus<'_>>) -> bool {
    let Some(i2c) = bus.as_mut() else {
        write_line("Peripherals: I2C bus not initialized");
        return false;
    };
    write_line("--- Onboard Peripheral Diagnostics (read-only) ---");
    tca9554::print_diagnostics(i2c);
    pcf85063::print_diagnostics(i2c);
    qmi8658::print_diagnostics(i2c);
    let touch_ok = i2c.probe(bsp::i2c_addr::SPD2010_TOUCH);
    write_line(&format!(
        "SPD2010 (0x{:02X}) : {}",
        bsp::i2c_addr::SPD2010_TOUCH,
        if touch_ok {
            "ACK (present)"
        } else {
            "NACK (likely held in reset — TCA9554 unchanged)"
        }
    ));
    true
}

pub fn print_periodic_summary(
    boot_diag: Option<&SystemDiagnostics>,
    cached_psram_verify: &Result<usize>,
    cached_i2c_addrs: &[u8],
    display_stats: Option<&DisplayTestStats>,
    touch_summary: Option<&str>,
    bus: &mut Option<I2cBus<'_>>,
) {
    let up_s = diagnostics::uptime_ms() / 1000;
    let m = diagnostics::read_memory_snapshot();
    let tx = usb_serial::tx_stats();
    let hwm = diagnostics::main_stack_high_water_mark_bytes();

    write_line(&format!(
        "@WIST SUMMARY BEGIN fw={} uptime={}s",
        build_info::PKG_VERSION,
        up_s
    ));
    if let Some(d) = boot_diag {
        write_line(&format!(
            "Chip: {} rev {} ({}c @ {}MHz) MAC={:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} reset={} flash={}B",
            d.chip_model, d.chip_revision, d.chip_cores, d.cpu_freq_mhz,
            d.mac[0], d.mac[1], d.mac[2], d.mac[3], d.mac[4], d.mac[5],
            d.reset_reason, d.flash_size_bytes
        ));
    }
    write_line(&format!(
        "MEM: heap_free={} heap_min_free={} internal_free={} psram_total={} psram_free={}",
        m.heap_free, m.heap_min_free, m.internal_free, m.psram_total, m.psram_free
    ));
    write_line(&format!(
        "STACK: main_hwm={}B | USB_TX: written={}B short={} fail={} drop_lines={} conn={}",
        hwm, tx.bytes_written, tx.short_writes, tx.write_failures, tx.dropped_lines, tx.host_connected
    ));
    match cached_psram_verify {
        Ok(bytes) => write_line(&format!("PSRAM verify (cached): OK ({bytes}B R/W)")),
        Err(e) => write_line(&format!("PSRAM verify (cached): ERROR ({e})")),
    }
    if cached_i2c_addrs.is_empty() {
        write_line("I2C cached addresses: none");
    } else {
        let list: Vec<String> = cached_i2c_addrs
            .iter()
            .map(|a| format!("0x{a:02X}"))
            .collect();
        write_line(&format!(
            "I2C cached addresses ({}): {}",
            list.len(),
            list.join(", ")
        ));
    }
    if let Some(ds) = display_stats {
        write_line(&format!(
            "DISPLAY: SPD2010 412x412 init_ms={} patterns={} avg_flush_ms={} last_flush_ms={}",
            ds.init_ms, ds.patterns_rendered, ds.avg_flush_ms, ds.last_flush_ms
        ));
    } else {
        write_line("DISPLAY: NOT INITIALIZED");
    }
    if let Some(ts) = touch_summary {
        write_line(ts);
    } else {
        write_line("TOUCH: NOT INITIALIZED");
    }
    if let Some(i2c) = bus.as_mut() {
        tca9554::print_diagnostics(i2c);
        pcf85063::print_diagnostics(i2c);
        qmi8658::print_diagnostics(i2c);
    }
    write_line("@WIST SUMMARY END status=ok");
}

fn execute_command(
    cmd: &str,
    id: &str,
    bus: &mut Option<I2cBus<'_>>,
    _cached_psram_verify: &Result<usize>,
    cached_i2c_addrs: &mut Vec<u8>,
) {
    match cmd {
        "help" | "?" => {
            emit_begin("help", id);
            print_help();
            emit_end("help", id, "ok");
        }
        "info" => {
            emit_begin("info", id);
            let psram_verify = diagnostics::verify_psram_roundtrip(4096);
            match diagnostics::collect_system_diagnostics() {
                Ok(diag) => {
                    diagnostics::print_boot_banner(&diag, &psram_verify);
                    emit_end("info", id, "ok");
                }
                Err(e) => {
                    emit_err("info", id, "diag_failed", &e.to_string());
                    emit_end("info", id, "error");
                }
            }
        }
        "mem" => {
            emit_begin("mem", id);
            let m = diagnostics::read_memory_snapshot();
            let tx = usb_serial::tx_stats();
            let hwm = diagnostics::main_stack_high_water_mark_bytes();
            write_line(&format!(
                "MEM: heap_free={} heap_min_free={} internal_free={} psram_total={} psram_free={}",
                m.heap_free, m.heap_min_free, m.internal_free, m.psram_total, m.psram_free
            ));
            write_line(&format!(
                "STACK: main_hwm={}B | USB_TX: written={}B short={} fail={} drop_lines={} conn={}",
                hwm, tx.bytes_written, tx.short_writes, tx.write_failures, tx.dropped_lines, tx.host_connected
            ));
            emit_end("mem", id, "ok");
        }
        "psram" => {
            emit_begin("psram", id);
            match diagnostics::verify_psram_roundtrip(4096) {
                Ok(bytes) => {
                    write_line(&format!("PSRAM verify: OK ({bytes} B R/W pattern verified)"));
                    emit_end("psram", id, "ok");
                }
                Err(e) => {
                    emit_err("psram", id, "psram_error", &e.to_string());
                    emit_end("psram", id, "error");
                }
            }
        }
        "i2c" => {
            emit_begin("i2c", id);
            if run_i2c_scan(bus, cached_i2c_addrs) {
                emit_end("i2c", id, "ok");
            } else {
                emit_err("i2c", id, "i2c_unavailable", "I2C bus not initialized");
                emit_end("i2c", id, "error");
            }
        }
        "diag" | "periph" => {
            emit_begin("diag", id);
            if run_peripheral_diagnostics(bus) {
                emit_end("diag", id, "ok");
            } else {
                emit_err("diag", id, "i2c_unavailable", "I2C bus not initialized");
                emit_end("diag", id, "error");
            }
        }
        other => {
            emit_begin(other, id);
            emit_err(other, id, "unknown_command", "command not in read-only allowlist");
            print_help();
            emit_end(other, id, "error");
        }
    }
}
