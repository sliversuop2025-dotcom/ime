/* Benchmark driver for the songyan .sylm runtime: constrained pinyin generation.
 * stdin lines:  context <TAB> syl1,syl2,... <TAB> allowed1 <TAB> allowed2 ...
 * stdout lines: ms <TAB> text1 <TAB> text2 ...   (best first, up to top_k)
 */
#include "songyan_lm.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define MAX_SYL 64
#define TOP_K 5

static double now_ms(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return ts.tv_sec * 1000.0 + ts.tv_nsec / 1e6;
}

int main(int argc, char** argv) {
  if (argc < 2) {
    fprintf(stderr, "usage: songyan_cli model.sylm\n");
    return 1;
  }
  sylm_model_t* model = sylm_model_load_mmap(argv[1]);
  if (!model) {
    fprintf(stderr, "cannot load %s\n", argv[1]);
    return 1;
  }
  sylm_session_t* session = sylm_session_create(model);
  char* line = NULL;
  size_t cap = 0;
  ssize_t len;
  while ((len = getline(&line, &cap, stdin)) > 0) {
    while (len > 0 && (line[len - 1] == '\n' || line[len - 1] == '\r')) line[--len] = '\0';
    /* Fields are separated by tabs; the context may be empty. */
    char* fields[MAX_SYL + 2];
    size_t nf = 0;
    char* cur = line;
    while (nf < MAX_SYL + 2) {
      fields[nf++] = cur;
      char* tab = strchr(cur, '\t');
      if (!tab) break;
      *tab = '\0';
      cur = tab + 1;
    }
    if (nf < 3) {
      printf("0\n");
      fflush(stdout);
      continue;
    }
    const char* context = fields[0];
    const char* syllables[MAX_SYL];
    const char* allowed[MAX_SYL];
    size_t n = 0, m = 0;
    char* syls = fields[1];
    while (n < MAX_SYL) {
      syllables[n++] = syls;
      char* comma = strchr(syls, ',');
      if (!comma) break;
      *comma = '\0';
      syls = comma + 1;
    }
    for (size_t i = 2; i < nf && m < MAX_SYL; ++i) allowed[m++] = fields[i];
    if (n == 0 || n != m) {
      printf("0\n");
      fflush(stdout);
      continue;
    }
    sylm_session_set_context(session, context, strlen(context));
    sylm_hypothesis_t hyps[TOP_K];
    memset(hyps, 0, sizeof hyps);
    double t0 = now_ms();
    int got = sylm_generate_from_pinyin(session, syllables, allowed, n, 8, TOP_K, hyps);
    double ms = now_ms() - t0;
    printf("%.3f", ms);
    for (int i = 0; i < got; ++i) printf("\t%s", hyps[i].text);
    printf("\n");
    fflush(stdout);
  }
  free(line);
  sylm_session_free(session);
  sylm_model_free(model);
  return 0;
}
