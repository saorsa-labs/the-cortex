use vstd::prelude::*;

verus! {
    proof fn bad() {
        assume(false);
    }
}
