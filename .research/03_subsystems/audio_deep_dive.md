# Subsystem Deep Dive: Embedded Audio & Synthesis

If you want to master audio in embedded systems, you have to understand the bridge between software mathematics and acoustic physics. Here is the complete breakdown of how the W.I.S.T. audio system actually works.

---

## 1. Why `44100`? The Nyquist Theorem
In the code, we set `#define SAMPLE_RATE 44100`. But why exactly 44,100 times a second?

* **The Physics limit:** Human ears can physically hear sound frequencies up to roughly **20,000 Hz** (20kHz).
* **The Nyquist-Shannon Theorem:** This is a fundamental law of physics and digital signal processing. It proves that to perfectly digitally record and reproduce an analog wave, you must capture snapshots (samples) at exactly **double** the peak frequency. 
  * Double 20,000 is 40,000. So we need at least 40,000 samples per second.
* **The Weird History:** In the late 1970s, before hard drives were big enough, Sony and Philips originally stored digital audio by recording the 1s and 0s onto raw analog TV Video tapes (VCRs). The math required to fit the audio inside the exact number of horizontal scan lines of a television screen at 30 frames-per-second worked out to exactly **44,100 points**. It was adopted as the CD standard, and over 40 years later, we still use it in microcontrollers!

---

## 2. What actually is DMA? (Direct Memory Access)
Imagine your ESP32's **CPU** is an incredibly busy head chef in a restaurant. He has to calculate Wi-Fi passwords, read the touchscreen, and draw LVGL graphics.
* I2S audio demands a completely flawless delivery of data exactly 44,100 times a second.
* If the head chef had to stop cooking and walk a plate of audio to a customer 44,100 times every second, the restaurant would immediately grind to a halt. Nothing else would get done.

**DMA (Direct Memory Access)** is a dedicated conveyor belt mechanism built directly into the silicon. 
* The CPU (chef) calculates a massive batch of 1,000 audio samples all at once.
* The CPU drops this batch onto the DMA conveyor belt and walks away to go back to drawing LVGL graphics.
* The DMA hardware physically takes over the RAM. It mechanically pulses out one audio sample exactly 44,100 times a second to the speaker without ever bothering the CPU. 
* Right before the batch runs out, the DMA hardware triggers a microscopic alarm (an interrupt) to tap the CPU on the shoulder: *"Hey, feed the belt another batch."*

---

## 3. The Hardware Pipeline: CPU -> DAC -> Amplifier -> Speaker
How does code turn into physical pressure waves in the air?

1. **The ESP32 (CPU):** Can only output digital `1`s and `0`s. It sends the digital math (I2S stream) out of the chip.
2. **The DAC (Digital to Analog Converter):** The Waveshare board has another separate microchip. This chip reads the digital 1s and 0s and converts them into a smooth, analog voltage curve (like a physical wave).
3. **The Amplifier:** The analog voltage from the DAC is incredibly weak. A tiny Audio Amplifier chip takes that weak wave and injects high current from the battery to scale it up.
4. **The Speaker:** The amplified voltage pushes against a literal magnet wrapped in a coil of wire attached to a paper cone, throwing actual air molecules forward to hit your eardrums.
 
---

## 4. The Code Breakdown: `lowBeep.cpp` vs `beep.cpp`
Both examples use the exact same DMA and I2S configuration. The only difference is the **Trigonometry** inside the `loop()` which changes the pitch of the speaker.

### A) The Standard "Dial Tone" (`lowBeep.cpp`)
```cpp
// 1. We want an A4 musical note (440Hz)
float phase_increment = (2 * PI * 440) / 44100;

for (int i = 0; i < 128; i += 2) {
    // 2. We trace points along a standard sine wave curve
    int16_t value = (int16_t)(sin(phase) * 32767 * 0.1); // 0.1 is 10% volume!
    samples[i] = value;
    phase += phase_increment;
}
```
Because the wavelength frequency is locked at exactly 440Hz, the watch produces a perfectly flat, endless monotone beep.

### B) The "Sci-Fi Repulsor Charge" (`beep.cpp`)
Instead of a flat tone, `beep.cpp` actually changes the note's pitch extremely fast to create a sound effect.
```cpp
float currentFreq = 100.0; // Starts deep like a bass
float stepSize = 10.0;     // Pitch goes up on every cycle

void loop() {
    float phase_increment = (2 * PI * currentFreq) / 44100;
    
    // ... Generate the sine wave ... 
    
    // 3. The magic! We forcefully speed up the wave frequency.
    currentFreq += stepSize;
    
    // 4. Once it gets incredibly high-pitched, instantly reset it to deep bass!
    if (currentFreq > 1500.0) {
        currentFreq = 100.0; 
    }
}
```
By sweeping the frequency from `100Hz` to `1500Hz` extremely rapidly, the physical speaker plays a highly recognizable "charging up" laser sound effect!
