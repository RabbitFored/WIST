# W.I.S.T. Serial Diagnostic Protocol (`proto=1`)

Designed for **P0.2.1-Rust** and **MANDEVILLA DevBridge v0.13 Persistent Serial Engine**, while remaining **100% backward-compatible with DevBridge v0.12.0**.

## Transport
- Native ESP32-S3 **USB Serial/JTAG** (`CONFIG_ESP_CONSOLE_USB_SERIAL_JTAG=y`)
- Interrupt-driven driver (`tx_buffer_size = 1024`, `rx_buffer_size = 1024`) routed through `esp_vfs_usb_serial_jtag_use_driver()`
- Line endings accepted on RX: `LF` (`\n`), `CRLF` (`\r\n`), `CR` (`\r`)
- Max command line length: `64` ASCII printable bytes (excess rejected with `code=line_too_long`)

## Request Format
Plain (DevBridge v0.12.0 compatible):
```text
<cmd>\n
```
Optional correlation ID (v0.13+):
```text
<cmd> #<id>\n
id=<id> <cmd>\n
```
- `<id>` must be 1–32 chars matching `[A-Za-z0-9_-]`. Invalid or omitted IDs emit `id=-`.
- Allowed read-only commands: `help` (`?`), `info`, `mem`, `psram`, `i2c`, `diag` (`periph`).
- No arbitrary command execution or hardware write commands exist.

## Framed Command Response
```text
@WIST CMD BEGIN cmd=<cmd> id=<id|-> proto=1
<human-readable lines>
@WIST CMD END cmd=<cmd> id=<id|-> status=ok
```
Error response:
```text
@WIST CMD BEGIN cmd=<cmd> id=<id|-> proto=1
@WIST CMD ERR cmd=<cmd> id=<id|-> code=<code> msg=<message>
@WIST CMD END cmd=<cmd> id=<id|-> status=error
```
Error codes: `unknown_command`, `line_too_long`, `diag_failed`, `psram_error`, `i2c_unavailable`.

## Unsolicited Telemetry Lines
1. **1 Hz Heartbeat** (unchanged format for DevBridge telemetry compatibility):
   ```text
   [HEARTBEAT #<n>] uptime=<s>s heap_free=<bytes> internal_free=<bytes> psram_free=<bytes>
   ```
2. **60 s Read-Only Summary**:
   ```text
   @WIST SUMMARY BEGIN fw=0.2.1 uptime=<s>s
   Chip: ...
   MEM: ...
   PSRAM verify (cached): ...
   I2C cached addresses (...): ...
   TCA9554 (0x20) : INPUT=... OUTPUT=... POLARITY=... CONFIG=... (read-only)
   PCF85063 (0x51): ...
   QMI8658 (0x6B) : ...
   @WIST SUMMARY END status=ok
   ```
