#ifndef PIME_H
#define PIME_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* 返回的字符串是 UTF-8 JSON，用完调用 pime_string_free。失败时可能返回空指针。 */
void *pime_open(const char *model_dir, const char *history_path, uint32_t threads);
void pime_close(void *engine);
char *pime_key(void *engine, const char *key, const char *context);
char *pime_reset(void *engine);
void pime_clear_context(void *engine);
void pime_clear_history(void *engine);
void pime_string_free(char *s);

#ifdef __cplusplus
}
#endif

#endif
