/* Les déclarations de `string.h` que ring appelle, sans le SDK d'Apple
 * (SV-508, `just check-cross`). Jamais lié. */
#pragma once
#include <stddef.h>
void *memcpy(void *, const void *, size_t);
void *memmove(void *, const void *, size_t);
void *memset(void *, int, size_t);
int memcmp(const void *, const void *, size_t);
size_t strlen(const char *);
