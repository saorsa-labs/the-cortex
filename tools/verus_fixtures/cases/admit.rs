use vstd::prelude::*;

verus! {
    proof fn bad() {
        admit();
    }
}
