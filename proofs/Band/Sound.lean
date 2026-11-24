import Init
import Band.Basic

namespace Band

/-!
Lemmas for `argminIdThenIndex`, `bestIndex`, and `bandPick`.

`Int` is given the standard maximum laws so `List.max?_eq_some_iff` applies.
Lean's core library already proves these equations for `Int`; it does not
register the typeclass bundle `List.max?` asks for.
-/

local instance : Std.LawfulOrderMax Int where
  max_le_iff a b c := Int.max_le
  max_eq_or a b := by
    cases Int.le_total a b with
    | inl h => exact Or.inr (Int.max_eq_right h)
    | inr h => exact Or.inl (Int.max_eq_left h)

theorem List.getD_of_lt {α : Type} {l : List α} {i : Nat} {d : α} (h : i < l.length) :
    l.getD i d = l[i] := by
  rw [List.getD_eq_getElem?_getD, getElem?_pos l i h, Option.getD_some]

theorem map_score_getD {F : Type} (score : F → Int) (cs : List (Candidate F))
    {i : Nat} (hi : i < cs.length) :
    (cs.map (fun c => score c.features)).getD i 0 = score cs[i].features := by
  have hlen : i < (cs.map (fun c => score c.features)).length := by
    simpa [List.length_map] using hi
  rw [List.getD_of_lt hlen, List.getElem_map]

/-- Identifier used by the tie-break. Out-of-range indices contribute `0`,
    matching `argminIdThenIndex`. Every index `bestIndex` feeds it is in range. -/
def idAt {F : Type} (cs : List (Candidate F)) (i : Nat) : Nat :=
  (cs[i]?.map (·.id)).getD 0

/-- Lexicographic `(id, index)` order, non-strict. -/
def leKey {F : Type} (cs : List (Candidate F)) (i j : Nat) : Prop :=
  idAt cs i < idAt cs j ∨ idAt cs i = idAt cs j ∧ i ≤ j

/-- Lexicographic `(id, index)` order, strict. -/
def ltKey {F : Type} (cs : List (Candidate F)) (i j : Nat) : Prop :=
  idAt cs i < idAt cs j ∨ idAt cs i = idAt cs j ∧ i < j

def argminStep {F : Type} (cs : List (Candidate F)) (acc : Option Nat) (i : Nat) : Option Nat :=
  match acc with
  | none => some i
  | some j =>
    let idi := (cs[i]?.map (·.id)).getD 0
    let idj := (cs[j]?.map (·.id)).getD 0
    if idi < idj || (idi == idj && i < j) then some i else some j

theorem argmin_eq_foldl {F : Type} (cs : List (Candidate F)) (l : List Nat) :
    argminIdThenIndex cs l = l.foldl (argminStep cs) none := rfl

theorem idAt_of_lt {F : Type} (cs : List (Candidate F)) {i : Nat} (hi : i < cs.length) :
    idAt cs i = cs[i].id := by
  simp [idAt, getElem?_pos cs i hi]

theorem leKey_of_lt {F : Type} (cs : List (Candidate F)) {i j : Nat}
    (hi : i < cs.length) (hj : j < cs.length) :
    leKey cs i j ↔ cs[i].id < cs[j].id ∨ cs[i].id = cs[j].id ∧ i ≤ j := by
  simp [leKey, idAt_of_lt cs hi, idAt_of_lt cs hj]

private theorem cond_eq_true_iff_ltKey {F : Type} (cs : List (Candidate F)) (i j : Nat) :
    ((cs[i]?.map (·.id)).getD 0 < (cs[j]?.map (·.id)).getD 0 ||
        ((cs[i]?.map (·.id)).getD 0 == (cs[j]?.map (·.id)).getD 0 && (i < j))) = true ↔
      ltKey cs i j := by
  simp [ltKey, idAt, Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq]

theorem leKey_refl {F : Type} (cs : List (Candidate F)) (i : Nat) : leKey cs i i :=
  Or.inr ⟨rfl, Nat.le_refl _⟩

theorem leKey_trans {F : Type} (cs : List (Candidate F)) {i j k : Nat}
    (hij : leKey cs i j) (hjk : leKey cs j k) : leKey cs i k := by
  cases hij with
  | inl hij =>
    cases hjk with
    | inl hjk => exact Or.inl (Nat.lt_trans hij hjk)
    | inr hjk =>
      obtain ⟨heq, _⟩ := hjk
      exact Or.inl (heq ▸ hij)
  | inr hij =>
    obtain ⟨heq, hle⟩ := hij
    cases hjk with
    | inl hjk => exact Or.inl (heq ▸ hjk)
    | inr hjk =>
      obtain ⟨heq', hle'⟩ := hjk
      exact Or.inr ⟨heq.trans heq', Nat.le_trans hle hle'⟩

theorem ltKey_imp_leKey {F : Type} (cs : List (Candidate F)) {i j : Nat}
    (h : ltKey cs i j) : leKey cs i j := by
  cases h with
  | inl h => exact Or.inl h
  | inr h =>
    obtain ⟨heq, hij⟩ := h
    exact Or.inr ⟨heq, Nat.le_of_lt hij⟩

theorem not_ltKey_iff_leKey {F : Type} (cs : List (Candidate F)) (i j : Nat) :
    ¬ ltKey cs i j ↔ leKey cs j i := by
  constructor
  · intro h
    by_cases hlt : idAt cs i < idAt cs j
    · exact False.elim (h (Or.inl hlt))
    · by_cases heq : idAt cs i = idAt cs j
      · have hle : j ≤ i := by
          by_cases hij : i < j
          · exact False.elim (h (Or.inr ⟨heq, hij⟩))
          · exact Nat.le_of_not_lt hij
        exact Or.inr ⟨heq.symm, hle⟩
      · exact Or.inl (Nat.lt_of_le_of_ne (Nat.le_of_not_lt hlt) (fun h' => heq h'.symm))
  · intro h hlt
    cases hlt with
    | inl hlt =>
      cases h with
      | inl h' => exact Nat.lt_irrefl _ (Nat.lt_trans hlt h')
      | inr h' =>
        obtain ⟨heq, _⟩ := h'
        exact Nat.lt_irrefl _ (heq ▸ hlt)
    | inr hlt =>
      obtain ⟨heq, hij⟩ := hlt
      cases h with
      | inl h' => exact Nat.lt_irrefl _ (heq.symm ▸ h')
      | inr h' =>
        obtain ⟨_, hji⟩ := h'
        exact Nat.lt_irrefl _ (Nat.lt_of_lt_of_le hij hji)

private theorem argminStep_some_true {F : Type} (cs : List (Candidate F)) {i j : Nat}
    (h : ltKey cs i j) : argminStep cs (some j) i = some i := by
  have hcond := (cond_eq_true_iff_ltKey cs i j).2 h
  unfold argminStep
  simp [hcond]

private theorem argminStep_some_false {F : Type} (cs : List (Candidate F)) {i j : Nat}
    (h : ¬ ltKey cs i j) : argminStep cs (some j) i = some j := by
  have hcond :
      ((cs[i]?.map (·.id)).getD 0 < (cs[j]?.map (·.id)).getD 0 ||
        ((cs[i]?.map (·.id)).getD 0 == (cs[j]?.map (·.id)).getD 0 && (i < j))) = false := by
    cases hb :
        ((cs[i]?.map (·.id)).getD 0 < (cs[j]?.map (·.id)).getD 0 ||
          ((cs[i]?.map (·.id)).getD 0 == (cs[j]?.map (·.id)).getD 0 && (i < j))) with
    | true => exact False.elim (h ((cond_eq_true_iff_ltKey cs i j).1 hb))
    | false => rfl
  unfold argminStep
  simp [hcond]

private structure FoldInv {F : Type} (cs : List (Candidate F)) (l : List Nat)
    (acc r : Option Nat) : Prop where
  none_iff : r = none ↔ acc = none ∧ l = []
  some_cover : ∀ i, r = some i →
    match acc with
    | none => i ∈ l
    | some a => i = a ∨ i ∈ l
  le_list : ∀ i, r = some i → ∀ j, j ∈ l → leKey cs i j
  le_acc : ∀ i, r = some i → ∀ a, acc = some a → leKey cs i a

private theorem foldInv_go {F : Type} (cs : List (Candidate F)) (l : List Nat)
    (acc : Option Nat) : FoldInv cs l acc (l.foldl (argminStep cs) acc) := by
  induction l generalizing acc with
  | nil =>
    cases acc with
    | none =>
      refine ⟨by simp, ?_, ?_, ?_⟩
      · intro i hi
        simp at hi
      · intro i _ j hj
        simp at hj
      · intro i _ a ha
        simp at ha
    | some a =>
      refine ⟨?_, ?_, ?_, ?_⟩
      · simp
      · intro i hi
        simp at hi
        exact Or.inl hi.symm
      · intro i _ j hj
        simp at hj
      · intro i hi b hb
        have hi : a = i := by simpa using hi
        have hb : a = b := by simpa using hb
        rw [← hi, ← hb]
        exact leKey_refl cs a
  | cons x xs ih =>
    rw [List.foldl_cons]
    cases acc with
    | none =>
      rw [show argminStep cs none x = some x from rfl]
      have inv := ih (some x)
      refine ⟨?_, ?_, ?_, ?_⟩
      · constructor
        · intro hr
          have hfalse := inv.none_iff.mp hr
          simp at hfalse
        · intro h
          simp at h
      · intro i hi
        have hmem := inv.some_cover i hi
        rcases hmem with rfl | hmem
        · exact List.mem_cons_self
        · exact List.mem_cons_of_mem _ hmem
      · intro i hi j hj
        rw [List.mem_cons] at hj
        rcases hj with rfl | hj
        · exact inv.le_acc i hi j rfl
        · exact inv.le_list i hi j hj
      · intro i _ a ha
        simp at ha
    | some a =>
      by_cases hlt : ltKey cs x a
      · rw [argminStep_some_true cs hlt]
        have inv := ih (some x)
        refine ⟨?_, ?_, ?_, ?_⟩
        · constructor
          · intro hr
            have hfalse := inv.none_iff.mp hr
            simp at hfalse
          · intro h
            simp at h
        · intro i hi
          have hmem := inv.some_cover i hi
          rcases hmem with rfl | hmem
          · exact Or.inr List.mem_cons_self
          · exact Or.inr (List.mem_cons_of_mem _ hmem)
        · intro i hi j hj
          rw [List.mem_cons] at hj
          rcases hj with rfl | hj
          · exact inv.le_acc i hi j rfl
          · exact inv.le_list i hi j hj
        · intro i hi b hb
          cases hb
          exact leKey_trans cs (inv.le_acc i hi x rfl) (ltKey_imp_leKey cs hlt)
      · rw [argminStep_some_false cs hlt]
        have hle : leKey cs a x := (not_ltKey_iff_leKey cs x a).mp hlt
        have inv := ih (some a)
        refine ⟨?_, ?_, ?_, ?_⟩
        · constructor
          · intro hr
            have hfalse := inv.none_iff.mp hr
            simp at hfalse
          · intro h
            simp at h
        · intro i hi
          have hmem := inv.some_cover i hi
          rcases hmem with rfl | hmem
          · exact Or.inl rfl
          · exact Or.inr (List.mem_cons_of_mem _ hmem)
        · intro i hi j hj
          rw [List.mem_cons] at hj
          rcases hj with rfl | hj
          · exact leKey_trans cs (inv.le_acc i hi a rfl) hle
          · exact inv.le_list i hi j hj
        · intro i hi b hb
          cases hb
          exact inv.le_acc i hi a rfl

theorem argminIdThenIndex_nil {F : Type} (cs : List (Candidate F)) :
    argminIdThenIndex cs [] = none := rfl

/-- On `[]` the fold is `none`. On a non-empty list it is `some i` with
    `i ∈ l`, and `(id, index)` at `i` is ≤ the key of every index in `l`. -/
theorem argminIdThenIndex_spec {F : Type} (cs : List (Candidate F)) (l : List Nat) :
    match argminIdThenIndex cs l with
    | none => l = []
    | some i => i ∈ l ∧ ∀ j, j ∈ l → leKey cs i j := by
  have inv := foldInv_go cs l none
  rw [argmin_eq_foldl]
  cases hres : l.foldl (argminStep cs) none with
  | none =>
    exact (inv.none_iff.mp hres).2
  | some i =>
    exact ⟨by simpa using inv.some_cover i hres, inv.le_list i hres⟩

theorem argminIdThenIndex_isSome_of_ne_nil {F : Type} (cs : List (Candidate F))
    {l : List Nat} (hne : l ≠ []) : ∃ i, argminIdThenIndex cs l = some i := by
  have hspec := argminIdThenIndex_spec cs l
  cases h : argminIdThenIndex cs l with
  | none =>
    simp [h] at hspec
    exact absurd hspec hne
  | some i =>
    exact ⟨i, rfl⟩

private theorem mem_allowed_idx {F : Type} (cs : List (Candidate F))
    (allowed : Nat → Bool) {i : Nat} :
    i ∈ (List.range cs.length).filter allowed ↔ i < cs.length ∧ allowed i = true := by
  simp [List.mem_filter, List.mem_range]

theorem scoreGet (scores : List Int) (n : Nat) :
    scores.getD n 0 = (scores[n]?).getD 0 :=
  List.getD_eq_getElem?_getD

private theorem exists_score_max {scores : List Int} {idx : List Nat} {best : Int}
    (h : (idx.map (fun n => (scores[n]?).getD 0)).max? = some best) :
    ∃ n, n ∈ idx ∧ (scores[n]?).getD 0 = best := by
  have hmem := (List.max?_eq_some_iff.mp h).1
  simpa [List.mem_map] using hmem

private theorem score_le_max {scores : List Int} {idx : List Nat} {best : Int}
    (h : (idx.map (fun n => (scores[n]?).getD 0)).max? = some best)
    {t : Nat} (ht : t ∈ idx) : (scores[t]?).getD 0 ≤ best :=
  (List.max?_eq_some_iff.mp h).2 ((scores[t]?).getD 0) (List.mem_map.mpr ⟨t, ht, rfl⟩)

theorem mem_tied {scores : List Int} {idx : List Nat} {best : Int} {t : Nat} :
    t ∈ idx.filter (fun n => (scores[n]?).getD 0 == best) ↔
      t ∈ idx ∧ (scores[t]?).getD 0 = best := by
  simp [List.mem_filter, beq_iff_eq]

theorem idx_mem {F : Type} {cs : List (Candidate F)} {allowed : Nat → Bool}
    {idx : List Nat} (hidx : (List.range cs.length).filter allowed = idx) {t : Nat} :
    t ∈ idx ↔ t < cs.length ∧ allowed t = true := by
  rw [← hidx]
  exact mem_allowed_idx cs allowed

/-- If `bestIndex` returns `i`, then `i` is in range and allowed, and its score
    is at least the score of every other allowed in-range index. -/
theorem bestIndex_spec {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed : Nat → Bool) (prefer : Option Nat) {i : Nat}
    (h : bestIndex cs scores allowed prefer = some i) :
    i < cs.length ∧ allowed i = true ∧
      ∀ j, j < cs.length → allowed j = true → scores.getD j 0 ≤ scores.getD i 0 := by
  unfold bestIndex at h
  generalize hidx : (List.range cs.length).filter allowed = idx at h
  cases hmax : (idx.map (fun n => (scores[n]?).getD 0)).max? with
  | none =>
    simp [hmax] at h
  | some best =>
    simp [hmax] at h
    cases prefer with
    | none =>
      simp at h
      have hspec :=
        argminIdThenIndex_spec cs (idx.filter (fun n => (scores[n]?).getD 0 == best))
      rw [h] at hspec
      obtain ⟨hmem, _⟩ := hspec
      obtain ⟨hidxmem, hs⟩ := mem_tied.mp hmem
      obtain ⟨hlt, ha⟩ := (idx_mem hidx).mp hidxmem
      refine ⟨hlt, ha, ?_⟩
      intro j hj haj
      have hjmem : j ∈ idx := (idx_mem hidx).mpr ⟨hj, haj⟩
      rw [scoreGet scores j, scoreGet scores i, hs]
      exact score_le_max hmax hjmem
    | some p =>
      simp at h
      by_cases hcond : (allowed p = true ∧ p < cs.length) ∧ (scores[p]?).getD 0 = best
      · simp [hcond] at h
        subst h
        obtain ⟨⟨ha, hlt⟩, hs⟩ := hcond
        refine ⟨hlt, ha, ?_⟩
        intro j hj haj
        have hjmem : j ∈ idx := (idx_mem hidx).mpr ⟨hj, haj⟩
        rw [scoreGet scores j, scoreGet scores p, hs]
        exact score_le_max hmax hjmem
      · simp [hcond] at h
        have hspec :=
          argminIdThenIndex_spec cs (idx.filter (fun n => (scores[n]?).getD 0 == best))
        rw [h] at hspec
        obtain ⟨hmem, _⟩ := hspec
        obtain ⟨hidxmem, hs⟩ := mem_tied.mp hmem
        obtain ⟨hlt, ha⟩ := (idx_mem hidx).mp hidxmem
        refine ⟨hlt, ha, ?_⟩
        intro j hj haj
        have hjmem : j ∈ idx := (idx_mem hidx).mpr ⟨hj, haj⟩
        rw [scoreGet scores j, scoreGet scores i, hs]
        exact score_le_max hmax hjmem

/-- With no preferred index, ties break toward the smaller `(id, index)` key. -/
theorem bestIndex_leKey {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed : Nat → Bool) {i : Nat}
    (h : bestIndex cs scores allowed none = some i) :
    ∀ j, j < cs.length → allowed j = true → scores.getD j 0 = scores.getD i 0 →
      leKey cs i j := by
  unfold bestIndex at h
  generalize hidx : (List.range cs.length).filter allowed = idx at h
  cases hmax : (idx.map (fun n => (scores[n]?).getD 0)).max? with
  | none =>
    simp [hmax] at h
  | some best =>
    simp [hmax] at h
    have hspec :=
      argminIdThenIndex_spec cs (idx.filter (fun n => (scores[n]?).getD 0 == best))
    rw [h] at hspec
    obtain ⟨hmem, hle⟩ := hspec
    obtain ⟨_, hs⟩ := mem_tied.mp hmem
    intro j hj haj heq
    have hjmem : j ∈ idx := (idx_mem hidx).mpr ⟨hj, haj⟩
    have hjeq : (scores[j]?).getD 0 = best := by
      rw [← scoreGet scores j, heq, scoreGet scores i, hs]
    exact hle j (mem_tied.mpr ⟨hjmem, hjeq⟩)

/-- `bestIndex` is `none` exactly when no in-range index is allowed. -/
theorem bestIndex_eq_none_iff {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed : Nat → Bool) (prefer : Option Nat) :
    bestIndex cs scores allowed prefer = none ↔
      ∀ i, i < cs.length → allowed i = false := by
  constructor
  · intro h i hi
    cases ha : allowed i with
    | false => rfl
    | true =>
      unfold bestIndex at h
      generalize hidx : (List.range cs.length).filter allowed = idx at h
      cases hmax : (idx.map (fun n => (scores[n]?).getD 0)).max? with
      | none =>
        have hidx_empty : idx = [] := by
          simpa [List.max?_eq_none_iff, List.map_eq_nil_iff] using hmax
        have hmem : i ∈ idx := (idx_mem hidx).mpr ⟨hi, ha⟩
        simp [hidx_empty] at hmem
      | some best =>
        simp [hmax] at h
        cases prefer with
        | none =>
          simp at h
          obtain ⟨t, ht, hs⟩ := exists_score_max hmax
          obtain ⟨j, hj⟩ := argminIdThenIndex_isSome_of_ne_nil cs
            (List.ne_nil_of_mem (mem_tied.mpr ⟨ht, hs⟩))
          simp [hj] at h
        | some p =>
          by_cases hcond : (allowed p = true ∧ p < cs.length) ∧ (scores[p]?).getD 0 = best
          · simp [hcond] at h
          · obtain ⟨t, ht, hs⟩ := exists_score_max hmax
            obtain ⟨j, hj⟩ := argminIdThenIndex_isSome_of_ne_nil cs
              (List.ne_nil_of_mem (mem_tied.mpr ⟨ht, hs⟩))
            simp [hcond, hj] at h
  · intro hall
    unfold bestIndex
    have hempty : (List.range cs.length).filter allowed = [] := by
      rw [List.filter_eq_nil_iff]
      intro i hi
      rw [List.mem_range] at hi
      simp [hall i hi]
    simp [hempty]

theorem bestIndex_isSome_of_exists {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed : Nat → Bool) (prefer : Option Nat) {i : Nat}
    (hi : i < cs.length) (ha : allowed i = true) :
    ∃ j, bestIndex cs scores allowed prefer = some j := by
  have hne : bestIndex cs scores allowed prefer ≠ none := by
    intro h
    have hall := (bestIndex_eq_none_iff cs scores allowed prefer).mp h i hi
    cases ha.symm.trans hall
  cases h : bestIndex cs scores allowed prefer with
  | none => exact absurd h hne
  | some j => exact ⟨j, rfl⟩

/-- If `p` is allowed and already has the best allowed score, preferring `p`
    selects `p`. This is the branch the rule's choice takes inside the band. -/
theorem bestIndex_of_prefer {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed : Nat → Bool) {p : Nat} (hp : p < cs.length) (ha : allowed p = true)
    (hub : ∀ j, j < cs.length → allowed j = true → scores.getD j 0 ≤ scores.getD p 0) :
    bestIndex cs scores allowed (some p) = some p := by
  unfold bestIndex
  generalize hidx : (List.range cs.length).filter allowed = idx
  have hpidx : p ∈ idx := (idx_mem hidx).mpr ⟨hp, ha⟩
  cases hmax : (idx.map (fun n => (scores[n]?).getD 0)).max? with
  | none =>
    have hidx_empty : idx = [] := by
      simpa [List.max?_eq_none_iff, List.map_eq_nil_iff] using hmax
    simp [hidx_empty] at hpidx
  | some best =>
    have hsp : (scores[p]?).getD 0 ≤ best := score_le_max hmax hpidx
    have hbest_le : best ≤ (scores[p]?).getD 0 := by
      obtain ⟨t, ht, hs⟩ := exists_score_max hmax
      obtain ⟨hlt, hat⟩ := (idx_mem hidx).mp ht
      have hle : scores.getD t 0 ≤ scores.getD p 0 := hub t hlt hat
      rw [scoreGet scores t, scoreGet scores p] at hle
      simpa [hs] using hle
    have hs : (scores[p]?).getD 0 = best := Int.le_antisymm hsp hbest_le
    have hcond : (allowed p = true ∧ p < cs.length) ∧ (scores[p]?).getD 0 = best :=
      ⟨⟨ha, hp⟩, hs⟩
    simp [hmax, hcond]

theorem bandPick_nil {F : Type} (rule : F → Int) (policy : Option (F → Int)) (margin : Int) :
    bandPick rule policy ([] : List (Candidate F)) margin = ⟨none, none, 0, 0, 0⟩ := by
  simp [bandPick, bestIndex, List.range_zero, List.filter_nil, List.map_nil, List.max?_nil]

theorem bandPick_noPolicy {F : Type} (rule : F → Int) (cs : List (Candidate F)) (margin : Int) :
    (bandPick rule none cs margin).chosen = (bandPick rule none cs margin).ruleChoice := by
  simp [bandPick]
  split <;> simp

/-- A negative margin is clamped to zero before the band is drawn. -/
theorem bandPick_negMargin {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) (h : margin ≤ 0) :
    bandPick rule policy cs margin = bandPick rule policy cs 0 := by
  have hm : max margin 0 = 0 := Int.max_eq_right h
  have h0 : max (0 : Int) 0 = 0 := Int.max_self 0
  simp [bandPick, hm, h0]

/-- The rule's choice is a maximum of the rule score, and among ties the least
    `(id, index)`. It does not depend on the policy. -/
theorem bandPick_ruleChoice {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) :
    ((bandPick rule policy cs margin).ruleChoice = none → cs = []) ∧
    (∀ k, (bandPick rule policy cs margin).ruleChoice = some k →
      ∃ hk : k < cs.length,
        (∀ j (hj : j < cs.length), rule cs[j].features ≤ rule cs[k].features) ∧
        (∀ j (hj : j < cs.length),
          rule cs[j].features = rule cs[k].features →
            cs[k].id < cs[j].id ∨ cs[k].id = cs[j].id ∧ k ≤ j)) := by
  let scores := cs.map (fun c => rule c.features)
  have hs : scores = cs.map (fun c => rule c.features) := rfl
  cases hrc : bestIndex cs scores (fun _ => true) none with
  | none =>
    have hall := (bestIndex_eq_none_iff cs scores (fun _ => true) none).mp hrc
    have hnil : cs = [] := by
      cases cs with
      | nil => rfl
      | cons _ _ =>
        have := hall 0 (by simp)
        simp at this
    have hchoice : (bandPick rule policy cs margin).ruleChoice = none := by
      simp [hnil, bandPick_nil]
    refine ⟨fun _ => hnil, ?_⟩
    intro k hk
    simp [hchoice] at hk
  | some rc =>
    have hspec := bestIndex_spec cs scores (fun _ => true) none hrc
    have hkey := bestIndex_leKey cs scores (fun _ => true) hrc
    have hchoice : (bandPick rule policy cs margin).ruleChoice = some rc := by
      unfold bandPick
      simp only [← hs, hrc]
    refine ⟨?_, ?_⟩
    · intro hnone
      simp [hchoice] at hnone
    · intro k hk
      have hkrc : rc = k := by
        simpa [hchoice] using hk
      subst hkrc
      refine ⟨hspec.1, ?_, ?_⟩
      · intro j hj
        have hle := hspec.2.2 j hj rfl
        rw [map_score_getD rule cs hj, map_score_getD rule cs hspec.1] at hle
        exact hle
      · intro j hj heq
        have hscores : scores.getD j 0 = scores.getD rc 0 := by
          rw [map_score_getD rule cs hj, map_score_getD rule cs hspec.1]
          exact heq
        exact (leKey_of_lt cs hspec.1 hj).mp (hkey j hj rfl hscores)

theorem bandPick_fields {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) (i : Nat) (hi : i < cs.length)
    (h : (bandPick rule policy cs margin).chosen = some i) :
    (bandPick rule policy cs margin).chosenRuleScore = rule cs[i].features ∧
      (∀ j (hj : j < cs.length),
        rule cs[j].features ≤ (bandPick rule policy cs margin).ruleBestScore) ∧
      (∃ k, ∃ hk : k < cs.length,
        (bandPick rule policy cs margin).ruleBestScore = rule cs[k].features) := by
  let scores := cs.map (fun c => rule c.features)
  have hs : scores = cs.map (fun c => rule c.features) := rfl
  cases hrc : bestIndex cs scores (fun _ => true) none with
  | none =>
    unfold bandPick at h
    simp only [← hs, hrc] at h
    cases h
  | some rc =>
    have hspec := bestIndex_spec cs scores (fun _ => true) none hrc
    have hbest : (bandPick rule policy cs margin).ruleBestScore = scores.getD rc 0 := by
      unfold bandPick
      simp only [← hs, hrc]
    cases policy with
    | none =>
      have hchosen : (bandPick rule none cs margin).chosen = some rc := by
        unfold bandPick
        simp only [← hs, hrc]
      have hi_eq : i = rc := by
        injection h.symm.trans hchosen
      refine ⟨?_, ?_, ?_⟩
      · have hscore : (bandPick rule none cs margin).chosenRuleScore = scores.getD rc 0 := by
          unfold bandPick
          simp only [← hs, hrc]
        rw [hscore, hi_eq.symm]
        exact map_score_getD rule cs hi
      · intro j hj
        rw [hbest, map_score_getD rule cs hspec.1]
        have hle := hspec.2.2 j hj rfl
        rw [map_score_getD rule cs hj, map_score_getD rule cs hspec.1] at hle
        exact hle
      · rw [hbest]
        exact ⟨rc, hspec.1, map_score_getD rule cs hspec.1⟩
    | some pfun =>
      have hm : 0 ≤ max margin 0 := Int.le_max_right margin 0
      let ps := cs.map (fun c => pfun c.features)
      have hps : ps = cs.map (fun c => pfun c.features) := rfl
      let allowed : Nat → Bool := fun n =>
        decide (scores.getD rc 0 - max margin 0 ≤ scores.getD n 0)
      have ha : allowed rc = true := by
        simp [allowed, decide_eq_true_eq]
        exact Int.sub_le_self _ hm
      obtain ⟨j, hj⟩ := bestIndex_isSome_of_exists cs ps allowed (some rc) hspec.1 ha
      have hchosen : (bandPick rule (some pfun) cs margin).chosen = some j := by
        unfold bandPick
        simp only [allowed, ← hs, ← hps, hrc, hj, Option.getD_some]
      have hscore : (bandPick rule (some pfun) cs margin).chosenRuleScore = scores.getD j 0 := by
        unfold bandPick
        simp only [allowed, ← hs, ← hps, hrc, hj, Option.getD_some]
      have hi_eq : i = j := by
        injection h.symm.trans hchosen
      refine ⟨?_, ?_, ?_⟩
      · rw [hscore, hi_eq.symm]
        exact map_score_getD rule cs hi
      · intro t ht
        rw [hbest, map_score_getD rule cs hspec.1]
        have hle := hspec.2.2 t ht rfl
        rw [map_score_getD rule cs ht, map_score_getD rule cs hspec.1] at hle
        exact hle
      · rw [hbest]
        exact ⟨rc, hspec.1, map_score_getD rule cs hspec.1⟩

/-- V1. On a non-empty list the pick is some candidate, and that candidate's
    rule score is at least every other rule score minus `max margin 0`. -/
theorem bandPick_sound {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) (hne : cs ≠ []) :
    ∃ i, ∃ hi : i < cs.length,
      (bandPick rule policy cs margin).chosen = some i ∧
        ∀ j (hj : j < cs.length),
          rule cs[j].features - max margin 0 ≤ rule cs[i].features := by
  let scores := cs.map (fun c => rule c.features)
  have hs : scores = cs.map (fun c => rule c.features) := rfl
  cases hrc : bestIndex cs scores (fun _ => true) none with
  | none =>
    have hall := (bestIndex_eq_none_iff cs scores (fun _ => true) none).mp hrc
    cases cs with
    | nil => exact absurd rfl hne
    | cons _ _ =>
      have := hall 0 (by simp)
      simp at this
  | some rc =>
    have hspec := bestIndex_spec cs scores (fun _ => true) none hrc
    have hm : 0 ≤ max margin 0 := Int.le_max_right margin 0
    cases policy with
    | none =>
      have hchosen : (bandPick rule none cs margin).chosen = some rc := by
        unfold bandPick
        simp only [← hs, hrc]
      refine ⟨rc, hspec.1, hchosen, ?_⟩
      intro j hj
      have hle := hspec.2.2 j hj rfl
      rw [map_score_getD rule cs hj, map_score_getD rule cs hspec.1] at hle
      exact Int.le_trans (Int.sub_le_sub_right hle (max margin 0))
        (Int.sub_le_self _ hm)
    | some pfun =>
      let ps := cs.map (fun c => pfun c.features)
      have hps : ps = cs.map (fun c => pfun c.features) := rfl
      let allowed : Nat → Bool := fun n =>
        decide (scores.getD rc 0 - max margin 0 ≤ scores.getD n 0)
      have ha : allowed rc = true := by
        simp [allowed, decide_eq_true_eq]
        exact Int.sub_le_self _ hm
      obtain ⟨j, hj⟩ := bestIndex_isSome_of_exists cs ps allowed (some rc) hspec.1 ha
      have hsp := bestIndex_spec cs ps allowed (some rc) hj
      have hchosen : (bandPick rule (some pfun) cs margin).chosen = some j := by
        unfold bandPick
        simp only [allowed, ← hs, ← hps, hrc, hj, Option.getD_some]
      have hin : scores.getD rc 0 - max margin 0 ≤ scores.getD j 0 := by
        simpa [allowed, decide_eq_true_eq] using hsp.2.1
      refine ⟨j, hsp.1, hchosen, ?_⟩
      intro t ht
      have ht_le := hspec.2.2 t ht rfl
      rw [map_score_getD rule cs ht, map_score_getD rule cs hspec.1] at ht_le
      have hin_rule : rule cs[rc].features - max margin 0 ≤ rule cs[j].features := by
        rw [map_score_getD rule cs hspec.1, map_score_getD rule cs hsp.1] at hin
        exact hin
      exact Int.le_trans (Int.sub_le_sub_right ht_le (max margin 0)) hin_rule

theorem bandPick_flatPolicy {F : Type} (rule : F → Int) (c : Int)
    (cs : List (Candidate F)) (margin : Int) :
    (bandPick rule (some (fun _ => c)) cs margin).chosen =
      (bandPick rule (some (fun _ => c)) cs margin).ruleChoice := by
  let scores := cs.map (fun cand => rule cand.features)
  have hs : scores = cs.map (fun cand => rule cand.features) := rfl
  cases hrc : bestIndex cs scores (fun _ => true) none with
  | none =>
    unfold bandPick
    simp only [← hs, hrc]
  | some rc =>
    have hspec := bestIndex_spec cs scores (fun _ => true) none hrc
    have hm : 0 ≤ max margin 0 := Int.le_max_right margin 0
    let ps := cs.map (fun _ : Candidate F => c)
    have hps : ps = cs.map (fun cand => (fun _ => c) cand.features) := rfl
    let allowed : Nat → Bool := fun n =>
      decide (scores.getD rc 0 - max margin 0 ≤ scores.getD n 0)
    have ha : allowed rc = true := by
      simp [allowed, decide_eq_true_eq]
      exact Int.sub_le_self _ hm
    have hub : ∀ j, j < cs.length → allowed j = true → ps.getD j 0 ≤ ps.getD rc 0 := by
      intro j hj _
      rw [map_score_getD (fun _ => c) cs hj, map_score_getD (fun _ => c) cs hspec.1]
      exact Int.le_refl c
    have hpick := bestIndex_of_prefer cs ps allowed hspec.1 ha hub
    have hchosen : (bandPick rule (some (fun _ => c)) cs margin).chosen = some rc := by
      unfold bandPick
      simp only [allowed, ← hs, ← hps, hrc, hpick, Option.getD_some]
    have hrule : (bandPick rule (some (fun _ => c)) cs margin).ruleChoice = some rc := by
      unfold bandPick
      simp only [← hs, hrc]
    exact hchosen.trans hrule.symm

end Band
