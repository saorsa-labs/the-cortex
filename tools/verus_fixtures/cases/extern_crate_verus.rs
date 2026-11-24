extern crate vstd as verus;

use vstd::prelude::*;

verus! {
    proof fn f()
        ensures
            false,
    {
    }
}
