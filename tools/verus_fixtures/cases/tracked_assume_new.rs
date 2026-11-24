use vstd::prelude::*;

verus! {
    proof fn bad() {
        let _t = Tracked::assume_new();
    }
}
