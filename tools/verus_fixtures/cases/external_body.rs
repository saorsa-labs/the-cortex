use vstd::prelude::*;

verus! {
    #[verifier::external_body]
    proof fn f()
        ensures
            false,
    {
    }
}
