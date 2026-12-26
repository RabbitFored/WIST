# Subsystem Teardown: I2S Audio (`lowBeep.cpp`)

To get audio out of the W.I.S.T. watch, we don't just flip a pin HIGH and LOW to make a buzzer click. We are actually streaming high-fidelity digital audio to a dedicated amplifier chip!

### 1. I2C vs I2S (Don't confuse them!)
* **I2C (Inter-Integrated Circuit):** We used this in the Scanner. It is a slow, methodical network used to send static packets of data (like "What time is it?").
* **I2S (Inter-IC Sound):** This is a completely different protocol. It is a high-speed, continuous, unbreakable stream of raw audio data. Once you turn it on, water flows out of the pipe forever.

**The I2S Hardware Pins:**
```cpp
#define I2S_LRCK 38 // Left/Right Clock (Tells speaker to play Left or Right channel)
#define I2S_BCK  48 // Bit Clock (The metronome clicking 44,100 times a second)
#define I2S_DIN  47 // Data In (The actual audio wave)
```

### 2. The DMA Engine: Working Without the CPU
Why do we have this massive `i2s_config_t` dictionary in the `setup()` function?
```cpp
.dma_buf_count = 8,
.dma_buf_len = 64,
```
**DMA (Direct Memory Access)** is a magical hardware feature.
If the CPU had to push audio to the speaker 44,100 times a second, it wouldn't have any time to draw graphics or read the touch screen. 
DMA allows us to dump a chunk of audio math into a specific box in RAM. The DMA hardware controller takes over, physically grabbing the data from RAM and shoving it down the wire to the speaker entirely in the background, allowing our CPU to walk away and do other things!

### 3. Creating Sound from Pure Math
Unlike a desktop computer reading an `.mp3` file, this script generates the sound waves out of thin air using Trigonometry.

```cpp
#define WAVE_FREQ_HZ 440  // A4 Note (The "Dial Tone")
#define VOLUME_GAIN  0.1  // 10% Volume
```
In the `loop()`, we want to create a continuous *Sine Wave* at 440Hz.

```cpp
float phase_increment = (2 * PI * WAVE_FREQ_HZ) / SAMPLE_RATE;

for (int i = 0; i < 128; i += 2) {
    int16_t value = (int16_t)(sin(phase) * 32767 * VOLUME_GAIN);
    samples[i] = value;     // Left Channel
    samples[i+1] = value;   // Right Channel
    
    phase += phase_increment;
}
```
* **The Math:** We use the `sin()` function to plot points along a mathematical curve.
* We multiply by `32767` because that is the physical maximum volume of the 16-bit amplifier (from -32,768 to 32,767).
* We multiply by `VOLUME_GAIN (0.1)` to drop the volume to 10% so we don't blow out the tiny watch speaker!
* We shove that data into the `samples[]` list, and then tell the DMA engine to take it using `i2s_write()`.

Because the `loop()` runs endlessly, it continuously calculates the next mathematical slice of the sine wave and feeds the DMA buffer right before it goes empty. The result? A perfectly smooth, continuous beep!
