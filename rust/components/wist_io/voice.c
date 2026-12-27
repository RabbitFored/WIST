#include <stdlib.h>
#include <string.h>
#include <stdatomic.h>
#include "driver/i2s_std.h"
#include "esp_timer.h"
#include "esp_partition.h"
#include "esp_mn_models.h"
#include "esp_mn_speech_commands.h"
#include "model_path.h"

static atomic_bool listening;

bool wist_voice_ready(void)
{
    return listening;
}

// ESP-SR 2.2.2 reads this table without checking it. A watch may still
// have an erased or older model partition after an application-only update.
static bool model_table_present(void)
{
    const esp_partition_t *partition = esp_partition_find_first(
        ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_ANY, "model");
    uint32_t count;
    if (!partition || esp_partition_read(partition, 0, &count, sizeof(count)) != ESP_OK ||
        count < 1 || count > 16) return false;
    size_t cursor = sizeof(count);
    bool english_model = false;
    for (uint32_t i = 0; i < count; i++) {
        struct { char name[SRMODEL_STRING_LENGTH]; uint32_t files; } model;
        if (esp_partition_read(partition, cursor, &model, sizeof(model)) != ESP_OK ||
            !memchr(model.name, 0, sizeof(model.name)) || model.files < 1 || model.files > 32)
            return false;
        cursor += sizeof(model);
        if (strcmp(model.name, "mn7_en") == 0) english_model = true;
        for (uint32_t j = 0; j < model.files; j++) {
            struct { char name[SRMODEL_STRING_LENGTH]; uint32_t start, length; } file;
            if (esp_partition_read(partition, cursor, &file, sizeof(file)) != ESP_OK ||
                !memchr(file.name, 0, sizeof(file.name)) || file.start > partition->size ||
                file.length == 0 || file.length > partition->size - file.start)
                return false;
            cursor += sizeof(file);
        }
    }
    return english_model;
}

// Called on the voice worker. Publish readiness once the microphone starts.
int wist_voice_listen(void)
{
    const int sample_rate = 16000;
    i2s_chan_handle_t mic = NULL;
    srmodel_list_t *models = NULL;
    const esp_mn_iface_t *recognizer = NULL;
    model_iface_data_t *model = NULL;
    int32_t *raw = NULL;
    int16_t *pcm = NULL;
    bool mic_on = false, commands_allocated = false;
    int result = -1;
    if (!model_table_present()) goto cleanup;
    models = esp_srmodel_init("model");
    if (!models) goto cleanup;
    char *name = esp_srmodel_filter(models, "mn7_en", NULL);
    if (!name || !(recognizer = esp_mn_handle_from_name(name))) goto cleanup;
    model = recognizer->create(name, 3000);
    if (!model || esp_mn_commands_alloc(recognizer, model) != ESP_OK) goto cleanup;
    commands_allocated = true;
    if (esp_mn_commands_add(1, "start timer") != ESP_OK) goto cleanup;
    esp_mn_error_t *errors = esp_mn_commands_update();
    if (errors && errors->num) goto cleanup;

    int samples = recognizer->get_samp_chunksize(model);
    if (samples <= 0 || samples > 2048) goto cleanup;
    raw = malloc(samples * 2 * sizeof(*raw));
    pcm = malloc(samples * sizeof(*pcm));
    if (!raw || !pcm) goto cleanup;

    i2s_chan_config_t channel = I2S_CHANNEL_DEFAULT_CONFIG(I2S_NUM_1, I2S_ROLE_MASTER);
    i2s_std_config_t config = {
        .clk_cfg = I2S_STD_CLK_DEFAULT_CONFIG(sample_rate),
        .slot_cfg = I2S_STD_PHILIPS_SLOT_DEFAULT_CONFIG(I2S_DATA_BIT_WIDTH_32BIT, I2S_SLOT_MODE_STEREO),
        .gpio_cfg = {
            .mclk = I2S_GPIO_UNUSED, .bclk = 15, .ws = 2, .dout = I2S_GPIO_UNUSED, .din = 39
        }
    };
    if (i2s_new_channel(&channel, NULL, &mic) != ESP_OK ||
        i2s_channel_init_std_mode(mic, &config) != ESP_OK ||
        i2s_channel_enable(mic) != ESP_OK) goto cleanup;
    mic_on = true;
    listening = true;
    const size_t chunk_bytes = samples * 2 * sizeof(*raw);
    const int64_t deadline = esp_timer_get_time() + 3400000;
    result = 0;
    while (esp_timer_get_time() < deadline) {
        size_t bytes = 0;
        if (i2s_channel_read(mic, raw, chunk_bytes, &bytes, 250) != ESP_OK ||
            bytes != chunk_bytes) {
            result = -1;
            break;
        }
        // The 1.46B microphone drives the right I2S slot.
        for (int i = 0; i < samples; i++) pcm[i] = raw[i * 2 + 1] >> 16;
        esp_mn_state_t state = recognizer->detect(model, pcm);
        if (state == ESP_MN_STATE_TIMEOUT) break;
        if (state == ESP_MN_STATE_DETECTED) {
            esp_mn_results_t *found = recognizer->get_results(model);
            if (found && found->num > 0 && found->command_id[0] == 1) result = 1;
            break;
        }
    }
cleanup:
    listening = false;
    if (mic_on) i2s_channel_disable(mic);
    if (mic) i2s_del_channel(mic);
    free(pcm);
    free(raw);
    if (commands_allocated) esp_mn_commands_free();
    if (model) recognizer->destroy(model);
    if (models) esp_srmodel_deinit(models);
    return result;
}
