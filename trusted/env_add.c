#include <lean/lean.h>

/* Insert one replayed ConstantInfo into an elaborator environment.
   The Lean checker looks this symbol up while it is interpreted. */
LEAN_EXPORT lean_object *lake_environment_add(lean_object *, lean_object *);

LEAN_EXPORT lean_object *l_addUnchecked(lean_object *env, lean_object *ci) {
  return lake_environment_add(env, ci);
}
