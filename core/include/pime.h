#ifndef PIME_H
#define PIME_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* 返回的字符串是 UTF-8 JSON，用完调用 pime_string_free。失败时可能返回空指针。 */
void *pime_open(const char *model_dir, const char *history_path, uint32_t threads);
void pime_close(void *engine);
char *pime_key(void *engine, const char *key, const char *context);
char *pime_reset(void *engine);
void pime_set_english(void *engine, bool on);
void pime_set_association(void *engine, bool on);
void pime_set_hardware_keyboard(void *engine, bool on);
void pime_clear_context(void *engine);
void pime_clear_history(void *engine);
void pime_set_journal(void *engine, bool on);
void pime_string_free(char *s);

/* 手机键盘用：响应里多 all（全部候选）和 syllables（九宫格可选读法）。 */
char *pime_mobile_key(void *engine, const char *key, const char *context, bool more);
char *pime_mobile_select(void *engine, uint32_t index);
char *pime_mobile_pick_syllable(void *engine, const char *syllable);
void pime_set_t9(void *engine, bool on);
void pime_set_learning(void *engine, bool on);

#ifdef __cplusplus
}
#endif

#endif
