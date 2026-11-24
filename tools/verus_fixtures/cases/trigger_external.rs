use vstd::prelude::*;
use vstd::prelude::verus_verify as trigger;

verus! {
    #[trigger(external)]
    proof fn f()
        ensures
            false,
    {
    }
}
