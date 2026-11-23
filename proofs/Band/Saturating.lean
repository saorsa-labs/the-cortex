import Band.Basic

namespace Band

/-!
V1c. `bandPick` draws its floor with unbounded `Int` subtraction. The Rust
reference uses `i64::saturating_sub`. These are the same predicate on scores
that fit in `i64`.

Saturation does not widen the set of `i64` scores inside the band. When
`best - margin` is below `i64::MIN`, the Rust floor rises to `i64::MIN`, but
every `i64` score is already at least `i64::MIN`, and it is also at least the
lower mathematical floor. The two tests accept the same candidates. The
mathematical floor is never strictly above the saturating floor, so an `Int`
proof of `score ≥ best - margin` is a proof of the Rust inequality as well.
-/

def i64Min : Int := -(2 ^ 63)

def i64Max : Int := 2 ^ 63 - 1

def inI64 (z : Int) : Prop := i64Min ≤ z ∧ z ≤ i64Max

/-- `i64::saturating_sub`, written on `Int`. -/
def saturatingSub (a m : Int) : Int :=
  let d := a - m
  if d < i64Min then i64Min else if i64Max < d then i64Max else d

theorem sub_le_i64Max {a m : Int} (hm : 0 ≤ m) (ha : a ≤ i64Max) : a - m ≤ i64Max :=
  Int.le_trans (Int.sub_le_self a hm) ha

/-- The saturating floor is never strictly below the mathematical floor. -/
theorem sub_le_saturatingSub {a m : Int} (hm : 0 ≤ m) (ha : a ≤ i64Max) :
    a - m ≤ saturatingSub a m := by
  unfold saturatingSub
  by_cases hlow : a - m < i64Min
  · simp [hlow, Int.le_of_lt hlow]
  · simp [hlow]
    by_cases hhigh : i64Max < a - m
    · exact False.elim (Int.lt_irrefl _ (Int.lt_of_lt_of_le hhigh (sub_le_i64Max hm ha)))
    · simp [hhigh]

/-- On scores that fit in `i64`, `s ≥ best.saturating_sub(margin)` and
    `s ≥ best - margin` are the same statement. `margin` is already clamped
    to be non-negative, as in `band_pick`. -/
theorem i64_eligible_iff {best margin score : Int} (hm : 0 ≤ margin)
    (hb : inI64 best) (hs : inI64 score) :
    saturatingSub best margin ≤ score ↔ best - margin ≤ score := by
  constructor
  · intro h
    exact Int.le_trans (sub_le_saturatingSub hm hb.2) h
  · intro h
    unfold saturatingSub
    by_cases hlow : best - margin < i64Min
    · simp [hlow]
      exact hs.1
    · simp [hlow]
      by_cases hhigh : i64Max < best - margin
      · exact False.elim
          (Int.lt_irrefl _ (Int.lt_of_lt_of_le hhigh (sub_le_i64Max hm hb.2)))
      · simp [hhigh]
        exact h

end Band
