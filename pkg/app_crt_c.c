/* Minimal C startup for PS5 native app module (matches app_crt.cpp contract). */
#include <stddef.h>
#include <stdint.h>

typedef void (*Destructor)(void);
typedef void (*Initializer)(void);

extern void _init_env(void *process_parameters);
extern int atexit(Destructor callback);
extern _Noreturn void exit(int status);
extern int main(int argc, char **argv, char **envp);

extern Initializer __preinit_array_start[] __attribute__((weak));
extern Initializer __preinit_array_end[] __attribute__((weak));
extern Initializer __init_array_start[] __attribute__((weak));
extern Initializer __init_array_end[] __attribute__((weak));
extern Initializer __fini_array_start[] __attribute__((weak));
extern Initializer __fini_array_end[] __attribute__((weak));

static void run_forward(Initializer *first, Initializer *last) {
  if (!first || !last) return;
  while (first != last) (*first++)();
}

static void run_reverse(Initializer *first, Initializer *last) {
  if (!first || !last) return;
  while (last != first) (*--last)();
}

__attribute__((weak)) void catchReturnFromMain(int status) { (void)status; }

void _init(void) {
  run_forward(__preinit_array_start, __preinit_array_end);
  run_forward(__init_array_start, __init_array_end);
}

void _fini(void) {
  run_reverse(__fini_array_start, __fini_array_end);
}

_Noreturn __attribute__((visibility("default"))) void
_start(void *process_parameters, Destructor loader_teardown) {
  int argc = *(const int *)process_parameters;
  uint8_t *params = (uint8_t *)process_parameters;
  char **argv = (char **)(params + sizeof(uint64_t));

  _init_env(process_parameters);
  if (loader_teardown) (void)atexit(loader_teardown);
  (void)atexit(_fini);
  _init();
  int status = main(argc, argv, NULL);
  catchReturnFromMain(status);
  exit(status);
}
