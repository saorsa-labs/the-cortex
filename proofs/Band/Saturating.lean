import Band.Policy
import Band.Traverse

namespace Band

/-!
V1c. `bandPick` draws its floor with unbounded `Int` subtraction. The Rust
reference uses `i64::saturating_sub`.

`sub_le_saturatingSub` is the Rust-implies-`Int` direction: the saturating
floor is at least the mathematical floor, so a score that clears the Rust
floor clears `best - margin`. The converse needs every score to be at least
`i64::MIN`. That is the other direction of `i64_eligible_iff`. On scores that
fit in `i64` the two floors accept the same candidates, and `bandPickSat`
below is `bandPick` with the saturating floor. `bandPickSat_eq_bandPick` is
the theorem that ties the floor to the pick.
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

/-- `bandPick` with Rust's saturating floor in place of `best - margin`. -/
def bandPickSat {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) : PickOutcome :=
  (pickFrom saturatingSub (pureStep rule) (policy.map pureStep) cs margin ()).1

private theorem decide_floor_eq {best m s : Int} (hm : 0 ≤ m) (hb : inI64 best) (hs : inI64 s) :
    decide (saturatingSub best m ≤ s) = decide (best - m ≤ s) := by
  have hiff := i64_eligible_iff (best := best) (margin := m) (score := s) hm hb hs
  by_cases hsat : saturatingSub best m ≤ s
  · have hsub : best - m ≤ s := hiff.mp hsat
    simp [hsat, hsub]
  · have hsub : ¬ best - m ≤ s := fun h => hsat (hiff.mpr h)
    simp [hsat, hsub]

theorem bandPickSat_eq_bandPick {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int)
    (hall : ∀ c ∈ cs, inI64 (rule c.features)) :
    bandPickSat rule policy cs margin = bandPick rule policy cs margin := by
  rw [← pickFrom_sub_eq]
  simp only [bandPickSat, pickFrom, scoreAll_pure, subFloor]
  let scores := cs.map (fun c => rule c.features)
  have hs : scores = cs.map (fun c => rule c.features) := rfl
  cases hrc : bestIndex cs scores (fun _ => true) none with
  | none =>
    cases policy <;> rfl
  | some rc =>
    have hm : 0 ≤ max margin 0 := Int.le_max_right _ _
    have hrc_lt : rc < cs.length := (ruleChoice_inBand cs scores margin hrc).1
    have hbest : inI64 (scores.getD rc 0) := by
      rw [map_score_getD rule cs hrc_lt]
      exact hall _ (List.getElem_mem hrc_lt)
    have hpred : ∀ s ∈ scores, decide (saturatingSub (scores.getD rc 0) (max margin 0) ≤ s) =
        decide (scores.getD rc 0 - max margin 0 ≤ s) := by
      intro s hsmem
      obtain ⟨c, hc, rfl⟩ := List.mem_map.mp hsmem
      exact decide_floor_eq hm hbest (hall c hc)
    have hfilter :
        (scores.filter (fun s => decide (saturatingSub (scores.getD rc 0) (max margin 0) ≤ s))).length =
        (scores.filter (fun s => decide (scores.getD rc 0 - max margin 0 ≤ s))).length := by
      have := List.filter_congr (l := scores) hpred
      simpa using congrArg List.length this
    have hallow : ∀ i, i < cs.length →
        decide (saturatingSub (scores.getD rc 0) (max margin 0) ≤ scores.getD i 0) =
        decide (scores.getD rc 0 - max margin 0 ≤ scores.getD i 0) := by
      intro i hi
      exact hpred _ (by
        rw [map_score_getD rule cs hi]
        exact List.mem_map.mpr ⟨cs[i], List.getElem_mem hi, rfl⟩)
    cases policy with
    | none =>
      simpa [hs, List.getD_eq_getElem?_getD] using hfilter
    | some p =>
      have hlist : scoreAll (pureStep p) cs () = (cs.map (fun c => p c.features), ()) :=
        scoreAll_pure p cs ()
      have hallow' : ∀ i, i < cs.length →
          decide (saturatingSub ((cs[rc]?.map (fun c => rule c.features)).getD 0) (max margin 0) ≤
              (cs[i]?.map (fun c => rule c.features)).getD 0) =
            decide ((cs[rc]?.map (fun c => rule c.features)).getD 0 - max margin 0 ≤
              (cs[i]?.map (fun c => rule c.features)).getD 0) := by
        intro i hi
        simpa [hs, List.getElem?_map, List.getD_eq_getElem?_getD] using hallow i hi
      have hbi := bestIndex_ext cs (cs.map (fun c => p c.features))
        (fun i => decide (saturatingSub ((cs[rc]?.map (fun c => rule c.features)).getD 0)
            (max margin 0) ≤ (cs[i]?.map (fun c => rule c.features)).getD 0))
        (fun i => decide ((cs[rc]?.map (fun c => rule c.features)).getD 0 - max margin 0 ≤
            (cs[i]?.map (fun c => rule c.features)).getD 0))
        (some rc) hallow'
      simp [hlist, List.getD_eq_getElem?_getD, hbi]
      simpa [hs, List.getD_eq_getElem?_getD] using hfilter

end Band
