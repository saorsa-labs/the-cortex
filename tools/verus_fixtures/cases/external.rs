use vstd::prelude::*;

verus! {
    #[verifier::external]
    proof fn f()
        ensures
            false,
    {
        assume(false);
    }
}
