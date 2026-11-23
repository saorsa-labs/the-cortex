import Band.Sound

namespace Band

/-- The rule's choice lies in the band: subtracting a non-negative margin cannot
    raise its rule score. -/
theorem ruleChoice_inBand {F : Type} (cs : List (Candidate F)) (rs : List Int)
    (margin : Int) {rc : Nat}
    (h : bestIndex cs rs (fun _ => true) none = some rc) :
    rc < cs.length ∧ rs.getD rc 0 - max margin 0 ≤ rs.getD rc 0 := by
  have hspec := bestIndex_spec cs rs (fun _ => true) none h
  exact ⟨hspec.1, Int.sub_le_self _ (Int.le_max_right margin 0)⟩

theorem bandPick_ruleChoice_policy_indep {F : Type} (rule : F → Int)
    (policy₁ policy₂ : Option (F → Int)) (cs : List (Candidate F)) (margin : Int) :
    (bandPick rule policy₁ cs margin).ruleChoice =
      (bandPick rule policy₂ cs margin).ruleChoice := by
  simp only [bandPick]
  cases bestIndex cs (cs.map (fun c => rule c.features)) (fun _ => true) none <;> rfl

theorem bestIndex_ext {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed₁ allowed₂ : Nat → Bool) (prefer : Option Nat)
    (h : ∀ i, i < cs.length → allowed₁ i = allowed₂ i) :
    bestIndex cs scores allowed₁ prefer = bestIndex cs scores allowed₂ prefer := by
  have hidx :
      (List.range cs.length).filter allowed₁ = (List.range cs.length).filter allowed₂ :=
    List.filter_congr fun i hi => h i (List.mem_range.mp hi)
  simp only [bestIndex, hidx]
  cases prefer with
  | none => rfl
  | some p =>
    by_cases hp : p < cs.length
    · simp [h p hp]
    · have hdec : decide (p < cs.length) = false := by
        simpa [decide_eq_false_iff_not] using hp
      simp [hdec]

private theorem filter_score_length {F : Type} (rule : F → Int) (floor : Int) :
    ∀ cs : List (Candidate F),
      (cs.filter (fun c => decide (floor ≤ rule c.features))).length =
        ((cs.map (fun c => rule c.features)).filter (fun s => decide (floor ≤ s))).length
  | [] => rfl
  | c :: cs => by
    simp only [List.filter_cons, List.map_cons]
    split <;> simp [filter_score_length rule floor cs]

theorem bandPick_eligible {F : Type} (rule : F → Int) (policy : Option (F → Int))
    (cs : List (Candidate F)) (margin : Int) (hne : cs ≠ []) :
    (bandPick rule policy cs margin).eligible =
        (cs.filter (fun c => decide ((bandPick rule policy cs margin).ruleBestScore -
          max margin 0 ≤ rule c.features))).length ∧
      1 ≤ (bandPick rule policy cs margin).eligible ∧
      (bandPick rule policy cs margin).eligible ≤ cs.length := by
  let scores := cs.map (fun c => rule c.features)
  cases hrc : bestIndex cs scores (fun _ => true) none with
  | none =>
    cases hcs : cs with
    | nil => exact absurd hcs hne
    | cons _ _ =>
      have hall := (bestIndex_eq_none_iff cs scores (fun _ => true) none).mp hrc
      have := hall 0 (by simp [hcs])
      simp at this
  | some rc =>
    have hin := ruleChoice_inBand cs scores margin hrc
    have hs : scores = cs.map (fun c => rule c.features) := rfl
    have helig : (bandPick rule policy cs margin).eligible =
        (scores.filter (fun s => decide (scores.getD rc 0 - max margin 0 ≤ s))).length := by
      unfold bandPick
      simp only [← hs, hrc]
    have hbest : (bandPick rule policy cs margin).ruleBestScore = scores.getD rc 0 := by
      unfold bandPick
      simp only [← hs, hrc]
    refine ⟨?_, ?_, ?_⟩
    · rw [helig, ← filter_score_length, hbest]
    · rw [helig]
      have hmem : scores.getD rc 0 ∈
          scores.filter (fun s => decide (scores.getD rc 0 - max margin 0 ≤ s)) := by
        refine List.mem_filter.mpr ⟨?_, ?_⟩
        · rw [map_score_getD rule cs hin.1]
          exact List.mem_map.mpr ⟨cs[rc], List.getElem_mem hin.1, rfl⟩
        · exact decide_eq_true hin.2
      exact List.length_pos_iff_exists_mem.mpr ⟨_, hmem⟩
    · rw [helig]
      have hlen : scores.length = cs.length := by simp [scores, List.length_map]
      simpa [hlen] using List.length_filter_le
        (fun s => decide (scores.getD rc 0 - max margin 0 ≤ s)) scores

theorem bestIndex_leKey_of_not_prefer {F : Type} (cs : List (Candidate F)) (scores : List Int)
    (allowed : Nat → Bool) (p i : Nat)
    (h : bestIndex cs scores allowed (some p) = some i)
    (hnot : ¬ (allowed p = true ∧ p < cs.length ∧ scores.getD p 0 = scores.getD i 0)) :
    ∀ j, j < cs.length → allowed j = true → scores.getD j 0 = scores.getD i 0 →
      leKey cs i j := by
  unfold bestIndex at h
  generalize hidx : (List.range cs.length).filter allowed = idx at h
  cases hmax : (idx.map (fun n => (scores[n]?).getD 0)).max? with
  | none =>
    simp [hmax] at h
  | some best =>
    simp [hmax] at h
    by_cases hcond : (allowed p = true ∧ p < cs.length) ∧ (scores[p]?).getD 0 = best
    · simp [hcond] at h
      subst h
      exact False.elim <| hnot ⟨hcond.1.1, hcond.1.2, by
        rw [scoreGet scores p, hcond.2]⟩
    · simp [hcond] at h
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

/-- When a policy is present, the chosen candidate maximises that policy inside
    the band. A tie that includes the rule's choice goes to the rule's choice.
    Any other tie goes to the least `(id, index)`. -/
theorem bandPick_policyOptimal {F : Type} (rule : F → Int) (pol : F → Int)
    (cs : List (Candidate F)) (margin : Int) (i : Nat)
    (h : (bandPick rule (some pol) cs margin).chosen = some i) :
    ∃ rc, ∃ hi : i < cs.length, ∃ hr : rc < cs.length,
      (bandPick rule (some pol) cs margin).ruleChoice = some rc ∧
      let floor := (bandPick rule (some pol) cs margin).ruleBestScore - max margin 0
      floor ≤ rule (cs[i]'hi).features ∧
      (∀ j (hj : j < cs.length), floor ≤ rule (cs[j]'hj).features →
        pol (cs[j]'hj).features ≤ pol (cs[i]'hi).features) ∧
      ((floor ≤ rule (cs[rc]'hr).features ∧
          pol (cs[rc]'hr).features = pol (cs[i]'hi).features → i = rc) ∧
        (¬ (floor ≤ rule (cs[rc]'hr).features ∧
            pol (cs[rc]'hr).features = pol (cs[i]'hi).features) →
          ∀ j (hj : j < cs.length), floor ≤ rule (cs[j]'hj).features →
            pol (cs[j]'hj).features = pol (cs[i]'hi).features →
              (cs[i]'hi).id < (cs[j]'hj).id ∨
                (cs[i]'hi).id = (cs[j]'hj).id ∧ i ≤ j)) := by
  let scores := cs.map (fun c => rule c.features)
  have hs : scores = cs.map (fun c => rule c.features) := rfl
  cases hrc : bestIndex cs scores (fun _ => true) none with
  | none =>
    unfold bandPick at h
    simp only [← hs, hrc] at h
    cases h
  | some rc =>
    have hin := ruleChoice_inBand cs scores margin hrc
    let m := max margin 0
    let floor := scores.getD rc 0 - m
    let ps := cs.map (fun c => pol c.features)
    have hps : ps = cs.map (fun c => pol c.features) := rfl
    let allowed : Nat → Bool := fun n => decide (floor ≤ scores.getD n 0)
    have ha : allowed rc = true := by
      simpa [allowed, decide_eq_true_eq, floor, m] using hin.2
    obtain ⟨j, hj⟩ := bestIndex_isSome_of_exists cs ps allowed (some rc) hin.1 ha
    have hsp := bestIndex_spec cs ps allowed (some rc) hj
    have hchosen : (bandPick rule (some pol) cs margin).chosen = some j := by
      unfold bandPick
      simp only [allowed, floor, m, ← hs, ← hps, hrc, hj, Option.getD_some]
    have hi_eq : i = j := by
      injection h.symm.trans hchosen
    subst hi_eq
    -- `j` was identified with `i`.
    have hrule : (bandPick rule (some pol) cs margin).ruleChoice = some rc := by
      unfold bandPick
      simp only [← hs, hrc]
    have hfloor_out : (bandPick rule (some pol) cs margin).ruleBestScore = scores.getD rc 0 := by
      unfold bandPick
      simp only [← hs, hrc]
    refine ⟨rc, hsp.1, hin.1, hrule, ?_, ?_, ?_, ?_⟩
    · have hineq : floor ≤ scores.getD i 0 := by
        simpa [allowed, decide_eq_true_eq] using hsp.2.1
      rw [hfloor_out, ← map_score_getD rule cs hsp.1]
      simpa [floor, m, hs, List.getD_eq_getElem?_getD] using hineq
    · intro t ht hband
      have ht_ok : allowed t = true := by
        simp only [allowed, decide_eq_true_eq, floor, m]
        rw [hfloor_out, ← map_score_getD rule cs ht] at hband
        exact hband
      have hle := hsp.2.2 t ht ht_ok
      rw [← map_score_getD pol cs ht, ← map_score_getD pol cs hsp.1]
      simpa [hps] using hle
    · intro htie
      have hub : ∀ t, t < cs.length → allowed t = true → ps.getD t 0 ≤ ps.getD rc 0 := by
        intro t ht hallowed
        have hle := hsp.2.2 t ht hallowed
        have hrc_score : ps.getD rc 0 = ps.getD i 0 := by
          rw [map_score_getD pol cs hin.1, map_score_getD pol cs hsp.1]
          exact htie.2
        rw [hrc_score]
        exact hle
      have hpick := bestIndex_of_prefer cs ps allowed hin.1 ha hub
      rw [hpick] at hj
      injection hj with hji
      exact hji.symm
    · intro hnot t ht hband heq
      have hdeny : ¬ (allowed rc = true ∧ rc < cs.length ∧ ps.getD rc 0 = ps.getD i 0) := by
        intro hcond
        apply hnot
        constructor
        · have hfloor_rc : floor ≤ scores.getD rc 0 := by
            simpa [allowed, decide_eq_true_eq] using hcond.1
          rw [hfloor_out, ← map_score_getD rule cs hin.1]
          simpa [floor, m, hs, List.getD_eq_getElem?_getD] using hfloor_rc
        · rw [← map_score_getD pol cs hin.1, ← map_score_getD pol cs hsp.1]
          exact hcond.2.2
      have ht_ok : allowed t = true := by
        simp only [allowed, decide_eq_true_eq, floor, m]
        rw [hfloor_out, ← map_score_getD rule cs ht] at hband
        exact hband
      have heq_ps : ps.getD t 0 = ps.getD i 0 := by
        rw [map_score_getD pol cs ht, map_score_getD pol cs hsp.1]
        exact heq
      have hkey := bestIndex_leKey_of_not_prefer cs ps allowed rc i hj hdeny t ht ht_ok heq_ps
      exact (leKey_of_lt cs hsp.1 ht).mp hkey

end Band
