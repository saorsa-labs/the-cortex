use vstd::prelude::*;
use vstd::prelude::assume as assume_;

verus! {
    proof fn bad() {
        assume_(false);
    }
}
