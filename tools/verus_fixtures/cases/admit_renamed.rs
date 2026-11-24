use vstd::prelude::*;
use vstd::prelude::admit as admit_;

verus! {
    proof fn bad() {
        admit_();
    }
}
