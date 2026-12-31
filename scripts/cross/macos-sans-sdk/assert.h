/* La libc d'Apple manque sans son SDK ; ring n'en veut que `assert`
 * (SV-508, `just check-cross`). Jamais lié. */
#pragma once
#define assert(cond) ((void)0)
