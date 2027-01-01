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
/* 模糊音，按位组合，0 是全关，只对全拼有效。
 * 1 z/zh，2 c/ch，4 s/sh，8 n/l，16 f/h，32 r/l，64 an/ang，128 en/eng，256 in/ing，512 ian/iang，1024 uan/uang */
void pime_set_fuzzy(void *engine, uint32_t flags);
void pime_string_free(char *s);

/* 手机键盘用：响应里多 all（全部候选）和 syllables（九宫格可选读法）。 */
char *pime_mobile_key(void *engine, const char *key, const char *context, bool more);
/* 分两步出候选：响应里 draft 为真时候选还没经过打分模型，再调 settle 拿定稿；后面又有按键时不用调。 */
char *pime_mobile_draft(void *engine, const char *key, const char *context, bool more);
char *pime_mobile_settle(void *engine);
/* text 是用户点到的文字，index 是它在 all 里的序号。 */
char *pime_mobile_select(void *engine, uint32_t index, const char *text);
char *pime_mobile_pick_syllable(void *engine, const char *syllable);
void pime_set_t9(void *engine, bool on);
void pime_set_learning(void *engine, bool on);

#ifdef __cplusplus
}
#endif

#endif
