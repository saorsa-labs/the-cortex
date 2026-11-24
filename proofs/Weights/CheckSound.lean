import Init
import Band.Basic
import Band.Sound
import Band.Saturating
import Weights.Checker

namespace Weights

/-! Consequences of `checkOk`. The reading of checker soundness is the limits,
the directions, and the lexicographic role of the tie features. -/

private theorem maxStep_eq : MAX_STEP = 20000 := by
  unfold MAX_STEP QUANT
  decide

private theorem satAbs_le_nat {w : Int} {lim : Nat} (hlim : lim ≤ 2 ^ 62)
    (h : satAbs w ≤ (lim : Int)) : w.natAbs ≤ lim := by
  by_cases hbig : w.natAbs ≤ 2 ^ 63 - 1
  · have hin : inI64 ↑(w.natAbs) := by
      unfold inI64 i64Min i64Max
      refine ⟨Int.le_trans (by decide) (Int.natCast_nonneg _), ?_⟩
      simpa [i64Max] using (Int.ofNat_le.mpr hbig)
    have hsat : satAbs w = ↑(w.natAbs) := by
      unfold satAbs
      exact clampI64_of_inI64 hin
    rw [hsat] at h
    exact Int.ofNat_le.mp h
  · have hgt : 2 ^ 63 - 1 < w.natAbs := Nat.lt_of_not_le hbig
    have heq : satAbs w = i64Max := by
      unfold satAbs clampI64 i64Min i64Max
      have hnot : ¬ (↑(w.natAbs) < -(2 ^ 63 : Int)) :=
        Int.not_lt.mpr (Int.le_trans (by decide) (Int.natCast_nonneg _))
      have hhi : (2 ^ 63 - 1 : Int) < ↑(w.natAbs) := Int.ofNat_lt.mpr hgt
      rw [ite_eq_right hnot, ite_eq_left hhi]
    rw [heq, i64Max] at h
    have hlim' : (lim : Int) < 2 ^ 63 - 1 := by
      exact Int.lt_of_le_of_lt (Int.ofNat_le.mpr hlim) (by decide)
    omega

private theorem step_natAbs (k : Feature) (w : Int) (h : stepOk k w) :
    w.natAbs ≤ (if k.isPrimary = true then 20000 else 16) := by
  have hsat := h.2.2
  cases hp : k.isPrimary with
  | true =>
    simp [hp, maxStep_eq] at hsat
    simpa [hp] using satAbs_le_nat (lim := 20000) (by decide) hsat
  | false =>
    simp [hp, MAX_TIE_STEP] at hsat
    simpa [hp] using satAbs_le_nat (lim := 16) (by decide) hsat

private theorem step_nonpos (w : Int) (h : stepOk .rtt w ∨ stepOk .loss w) : w ≤ 0 := by
  cases h with
  | inl h => simpa [stepOk] using h.1
  | inr h => simpa [stepOk] using h.1

private theorem step_delivery_nonneg (w : Int) (h : stepOk .delivery w) : 0 ≤ w := by
  simpa [stepOk] using h.1

private theorem step_quant (k : Feature) (w : Int) (h : stepOk k w) (hp : k.isPrimary = true) :
    QUANT ∣ w := by
  have hmod := h.2.1 hp
  exact (Int.dvd_iff_emod_eq_zero).mpr hmod

private theorem foldl_acc (l : List Int) (acc : Int) :
    l.foldl (· + ·) acc = acc + l.foldl (· + ·) 0 := by
  induction l generalizing acc with
  | nil => simp
  | cons x l ih =>
    simp only [List.foldl_cons]
    rw [ih (acc + x), ih (0 + x)]
    simp [Int.zero_add]
    omega

private theorem foldl_append_sum (l₁ l₂ : List Int) :
    (l₁ ++ l₂).foldl (· + ·) 0 = l₁.foldl (· + ·) 0 + l₂.foldl (· + ·) 0 := by
  rw [List.foldl_append, foldl_acc]

private theorem fold_nonpos (l : List Int) (h : ∀ w ∈ l, w ≤ 0) :
    l.foldl (· + ·) 0 ≤ 0 := by
  induction l with
  | nil => simp
  | cons x l ih =>
    rw [List.foldl_cons, foldl_acc]
    have hx : x ≤ 0 := h x List.mem_cons_self
    have hl : ∀ w ∈ l, w ≤ 0 := fun w hw => h w (List.mem_cons_of_mem x hw)
    have := ih hl
    omega

private theorem fold_nonneg (l : List Int) (h : ∀ w ∈ l, 0 ≤ w) :
    0 ≤ l.foldl (· + ·) 0 := by
  induction l with
  | nil => simp
  | cons x l ih =>
    rw [List.foldl_cons, foldl_acc]
    have hx : 0 ≤ x := h x List.mem_cons_self
    have hl : ∀ w ∈ l, 0 ≤ w := fun w hw => h w (List.mem_cons_of_mem x hw)
    have := ih hl
    omega

private theorem take_append (l : List Int) (a b : Nat) (hab : a ≤ b) :
    l.take b = l.take a ++ (l.drop a).take (b - a) := by
  induction a generalizing l b with
  | zero => simp
  | succ a ih =>
    cases l with
    | nil => simp
    | cons x l =>
      cases b with
      | zero => omega
      | succ b =>
        simp
        exact ih l b (Nat.le_of_succ_le_succ hab)

private theorem mem_of_mem_drop_take {α : Type} {l : List α} {a b : Nat} {x : α}
    (h : x ∈ (l.drop a).take b) : x ∈ l :=
  List.mem_of_mem_drop (List.mem_of_mem_take h)

private theorem plain_antitone (steps : List Int) (h : ∀ w ∈ steps, w ≤ 0)
    (a b : Nat) (hab : a ≤ b) :
    (steps.take b).foldl (· + ·) 0 ≤ (steps.take a).foldl (· + ·) 0 := by
  rw [take_append steps a b hab, foldl_append_sum]
  have hextra : ((steps.drop a).take (b - a)).foldl (· + ·) 0 ≤ 0 :=
    fold_nonpos _ fun w hw => h w (mem_of_mem_drop_take hw)
  omega

private theorem plain_mono (steps : List Int) (h : ∀ w ∈ steps, 0 ≤ w)
    (a b : Nat) (hab : a ≤ b) :
    (steps.take a).foldl (· + ·) 0 ≤ (steps.take b).foldl (· + ·) 0 := by
  rw [take_append steps a b hab, foldl_append_sum]
  have hextra : 0 ≤ ((steps.drop a).take (b - a)).foldl (· + ·) 0 :=
    fold_nonneg _ fun w hw => h w (mem_of_mem_drop_take hw)
  omega

private theorem fold_abs (l : List Int) (acc : Int) (A B : Nat)
    (hacc : acc.natAbs ≤ A) (hw : ∀ w ∈ l, w.natAbs ≤ B) :
    (l.foldl (· + ·) acc).natAbs ≤ A + l.length * B := by
  induction l generalizing acc A with
  | nil => simpa using hacc
  | cons x l ih =>
    rw [List.foldl_cons]
    have hx : x.natAbs ≤ B := hw x List.mem_cons_self
    have hsum : (acc + x).natAbs ≤ A + B :=
      Nat.le_trans (Int.natAbs_add_le acc x) (Nat.add_le_add hacc hx)
    have := ih (acc + x) (A + B) hsum fun w hwmem => hw w (List.mem_cons_of_mem x hwmem)
    apply Nat.le_trans this
    simp only [List.length_cons, Nat.add_mul, Nat.one_mul]
    omega

private theorem inI64_small {z : Int} (h : z.natAbs ≤ 10000000) : inI64 z := by
  unfold inI64 i64Min i64Max
  rcases Int.natAbs_eq z with hp | hn
  · rw [hp]
    exact ⟨Int.le_trans (by decide) (Int.natCast_nonneg _),
      Int.le_trans (Int.ofNat_le.mpr h) (by decide)⟩
  · rw [hn]
    refine ⟨?_, Int.le_trans (Int.neg_nonpos_of_nonneg (Int.natCast_nonneg _)) (by decide)⟩
    exact Int.le_trans (by decide) (Int.neg_le_neg (Int.ofNat_le.mpr h))

private theorem satFold_eq (xs : List Int) (acc : Int)
    (h : ∀ i, i ≤ xs.length → inI64 ((xs.take i).foldl (· + ·) acc)) :
    xs.foldl satAdd acc = xs.foldl (· + ·) acc := by
  induction xs generalizing acc with
  | nil => simp
  | cons x xs ih =>
    have hx : inI64 (acc + x) := by
      have := h 1 (Nat.succ_le_succ (Nat.zero_le _))
      simpa [List.take_succ_cons, List.take_zero] using this
    simp only [List.foldl_cons]
    rw [satAdd_eq hx]
    apply ih
    intro i hi
    have := h (i + 1) (Nat.succ_le_succ hi)
    simpa [List.take_succ_cons, List.foldl_cons] using this

private theorem plain_sat (steps : List Int) (B : Nat)
    (hw : ∀ w ∈ steps, w.natAbs ≤ B) (hB : steps.length * B ≤ 2000000) (level : Nat) :
    (steps.take level).foldl satAdd 0 = (steps.take level).foldl (· + ·) 0 := by
  have hpre : ∀ i, i ≤ (steps.take level).length →
      inI64 (((steps.take level).take i).foldl (· + ·) 0) := by
    intro i _
    have hsub : ∀ w ∈ (steps.take level).take i, w.natAbs ≤ B :=
      fun w hm => hw w (List.mem_of_mem_take (List.mem_of_mem_take hm))
    have habs := fold_abs ((steps.take level).take i) 0 0 B (by simp) hsub
    have hilen : ((steps.take level).take i).length ≤ steps.length :=
      Nat.le_trans (List.length_take_le' i _) (List.length_take_le' level steps)
    have hmul : ((steps.take level).take i).length * B ≤ steps.length * B :=
      Nat.mul_le_mul_right B hilen
    exact inI64_small (Nat.le_trans (by simpa using habs)
      (Nat.le_trans hmul (Nat.le_trans hB (by decide))))
  exact satFold_eq (steps.take level) 0 hpre

private theorem steps_short (t : PointsTable) (k : Feature) : (t.steps.of k).length ≤ 15 := by
  cases k <;> simp [FeatureSteps.of, Vector.toList, Array.length_toList, Vector.size_toArray]

private theorem contribution_plain (t : PointsTable) (k : Feature)
    (hw : ∀ w ∈ t.steps.of k, w.natAbs ≤ 20000) (level : Nat) :
    t.contribution k level = plainContribution t k level := by
  unfold PointsTable.contribution plainContribution
  have hB : (t.steps.of k).length * 20000 ≤ 300000 := by
    have := steps_short t k
    have : (t.steps.of k).length * 20000 ≤ 15 * 20000 := Nat.mul_le_mul_right 20000 this
    omega
  exact plain_sat (t.steps.of k) 20000 hw (Nat.le_trans hB (by decide)) level

private theorem steps_len (t : PointsTable) (k : Feature) :
    (t.steps.of k).length = k.levels - 1 := by
  cases k <;>
    simp [FeatureSteps.of, Vector.toList, Array.length_toList, Vector.size_toArray, Feature.levels]

private theorem contrib_natAbs (t : PointsTable) (k : Feature) (level B n : Nat)
    (hw : ∀ w ∈ t.steps.of k, w.natAbs ≤ B) (hlen : (t.steps.of k).length ≤ n) :
    (plainContribution t k level).natAbs ≤ n * B := by
  unfold plainContribution
  have habs := fold_abs ((t.steps.of k).take level) 0 0 B (by simp)
    (fun w hm => hw w (List.mem_of_mem_take hm))
  have htake : ((t.steps.of k).take level).length ≤ n :=
    Nat.le_trans (List.length_take_le' level _) hlen
  exact Nat.le_trans (by simpa using habs) (Nat.mul_le_mul_right B htake)

private theorem natAbs_add {a b : Int} {A B : Nat} (ha : a.natAbs ≤ A) (hb : b.natAbs ≤ B) :
    (a + b).natAbs ≤ A + B :=
  Nat.le_trans (Int.natAbs_add_le a b) (Nat.add_le_add ha hb)

/-- V2-L. A passing table never saturates, and every score is within 1,580,224. -/
theorem check_noSaturation (t : PointsTable) (h : checkOk t = true) (f : Features) :
    t.score f = tablePrimary t f + tableTie t f ∧
    (t.score f).natAbs ≤ 1580224 := by
  have hp := checkOk_passes t h
  have hstep : ∀ k, ∀ w ∈ t.steps.of k, w.natAbs ≤ 20000 := by
    intro k w hw
    have habs := step_natAbs k w (hp.1 k w hw)
    cases hp' : k.isPrimary <;> simp [hp'] at habs <;> omega
  have hcon : ∀ k level, t.contribution k level = plainContribution t k level :=
    fun k level => contribution_plain t k (hstep k) level
  have hbase : t.base.natAbs ≤ 1000000 :=
    satAbs_le_nat (lim := 1000000) (by decide) (by simpa [MAX_BASE] using hp.2.2)
  have hR := contrib_natAbs t .rtt f.rtt.val 20000 15 (hstep .rtt)
    (by simp [steps_len t .rtt, Feature.levels])
  have hL := contrib_natAbs t .loss f.loss.val 20000 7 (hstep .loss)
    (by simp [steps_len t .loss, Feature.levels])
  have hD := contrib_natAbs t .delivery f.delivery.val 20000 7 (hstep .delivery)
    (by simp [steps_len t .delivery, Feature.levels])
  have hAge : ∀ w ∈ t.steps.of .age, w.natAbs ≤ 16 := by
    intro w hw
    have habs := step_natAbs .age w (hp.1 .age w hw)
    simp [Feature.isPrimary] at habs
    exact habs
  have hBal : ∀ w ∈ t.steps.of .balance, w.natAbs ≤ 16 := by
    intro w hw
    have habs := step_natAbs .balance w (hp.1 .balance w hw)
    simp [Feature.isPrimary] at habs
    exact habs
  have hA := contrib_natAbs t .age f.age.val 16 7 hAge
    (by simp [steps_len t .age, Feature.levels])
  have hB := contrib_natAbs t .balance f.balance.val 16 7 hBal
    (by simp [steps_len t .balance, Feature.levels])
  simp only [PointsTable.score, Feature.all, List.foldl_cons, List.foldl_nil, hcon,
    tablePrimary, tableTie, Features.get]
  let R := plainContribution t .rtt f.rtt.val
  let L := plainContribution t .loss f.loss.val
  let D := plainContribution t .delivery f.delivery.val
  let A := plainContribution t .age f.age.val
  let B := plainContribution t .balance f.balance.val
  have p1 := natAbs_add (a := t.base) (b := R) hbase (by simpa [R] using hR)
  have s1 : inI64 (t.base + R) := inI64_small (Nat.le_trans p1 (by decide))
  rw [satAdd_eq s1]
  have p2 := natAbs_add p1 (by simpa [L] using hL)
  have s2 : inI64 (t.base + R + L) := inI64_small (Nat.le_trans p2 (by decide))
  rw [satAdd_eq s2]
  have p3 := natAbs_add p2 (by simpa [D] using hD)
  have s3 : inI64 (t.base + R + L + D) := inI64_small (Nat.le_trans p3 (by decide))
  rw [satAdd_eq s3]
  have p4 := natAbs_add p3 (by simpa [A] using hA)
  have s4 : inI64 (t.base + R + L + D + A) := inI64_small (Nat.le_trans p4 (by decide))
  rw [satAdd_eq s4]
  have p5 := natAbs_add p4 (by simpa [B] using hB)
  have s5 : inI64 (t.base + R + L + D + A + B) := inI64_small (Nat.le_trans p5 (by decide))
  rw [satAdd_eq s5]
  refine ⟨?_, ?_⟩
  · simp [R, L, D, A, B]
    omega
  · simpa [R, L, D, A, B] using Nat.le_trans p5 (by decide)

private theorem score_sum (t : PointsTable) (h : checkOk t = true) (f : Features) :
    t.score f = t.base + plainContribution t .rtt f.rtt.val + plainContribution t .loss f.loss.val +
      plainContribution t .delivery f.delivery.val + plainContribution t .age f.age.val +
      plainContribution t .balance f.balance.val := by
  have hs := (check_noSaturation t h f).1
  simp only [tablePrimary, tableTie, Features.get] at hs
  omega

private theorem rtt_nonpos (t : PointsTable) (h : checkOk t = true) :
    ∀ w ∈ t.steps.of .rtt, w ≤ 0 := by
  intro w hw
  simpa [stepOk] using ((checkOk_passes t h).1 .rtt w hw).1

private theorem loss_nonpos (t : PointsTable) (h : checkOk t = true) :
    ∀ w ∈ t.steps.of .loss, w ≤ 0 := by
  intro w hw
  simpa [stepOk] using ((checkOk_passes t h).1 .loss w hw).1

private theorem delivery_nonneg (t : PointsTable) (h : checkOk t = true) :
    ∀ w ∈ t.steps.of .delivery, 0 ≤ w := by
  intro w hw
  simpa [stepOk] using ((checkOk_passes t h).1 .delivery w hw).1

/-- V2-D. A passing table never scores higher as rtt or loss rises, and never
    lower as delivery rises. -/
theorem check_directions (t : PointsTable) (h : checkOk t = true) (f : Features) :
    (∀ (a b : Fin 16), a ≤ b → t.score { f with rtt := b } ≤ t.score { f with rtt := a }) ∧
    (∀ (a b : Fin 8), a ≤ b → t.score { f with loss := b } ≤ t.score { f with loss := a }) ∧
    (∀ (a b : Fin 8), a ≤ b → t.score { f with delivery := a } ≤ t.score { f with delivery := b }) := by
  refine ⟨?_, ?_, ?_⟩
  · intro a b hab
    have hplain := plain_antitone (t.steps.of .rtt) (rtt_nonpos t h) a.val b.val hab
    rw [score_sum t h, score_sum t h]
    simp only [plainContribution]
    omega
  · intro a b hab
    have hplain := plain_antitone (t.steps.of .loss) (loss_nonpos t h) a.val b.val hab
    rw [score_sum t h, score_sum t h]
    simp only [plainContribution]
    omega
  · intro a b hab
    have hplain := plain_mono (t.steps.of .delivery) (delivery_nonneg t h) a.val b.val hab
    rw [score_sum t h, score_sum t h]
    simp only [plainContribution]
    omega

private theorem dvd_fold (l : List Int) (h : ∀ w ∈ l, QUANT ∣ w) : QUANT ∣ l.foldl (· + ·) 0 := by
  induction l with
  | nil => simp [Int.dvd_zero]
  | cons x l ih =>
    rw [List.foldl_cons, foldl_acc]
    simp only [Int.zero_add]
    exact Int.dvd_add (h x List.mem_cons_self)
      (ih fun w hw => h w (List.mem_cons_of_mem x hw))

private theorem primary_quant (t : PointsTable) (h : checkOk t = true) (k : Feature)
    (hk : k.isPrimary = true) (level : Nat) :
    QUANT ∣ plainContribution t k level := by
  have hp := checkOk_passes t h
  refine dvd_fold _ ?_
  intro w hw
  exact step_quant k w (hp.1 k w (List.mem_of_mem_take hw)) hk

private theorem quant_le_of_pos {d : Int} (hd : QUANT ∣ d) (hpos : 0 < d) : QUANT ≤ d := by
  by_cases hlt : d < QUANT
  · have hnat : d.natAbs < 100 := by
      have heq : (d.natAbs : Int) = d := Int.natAbs_of_nonneg (Int.le_of_lt hpos)
      have hlt' : (d.natAbs : Int) < 100 := by
        rw [heq]
        simpa [QUANT] using hlt
      exact Int.ofNat_lt.mp hlt'
    have hqd : QUANT.natAbs = 100 := by unfold QUANT; decide
    exact absurd (Int.eq_zero_of_dvd_of_natAbs_lt_natAbs hd (by simpa [hqd] using hnat))
      (Int.ne_of_gt hpos)
  · exact Int.not_lt.mp hlt

theorem fixedRuleTable_checkOk : checkOk fixedRuleTable = true := by
  decide

private def stepRun (st : Int × Int × Int) (s : Int) : Int × Int × Int :=
  let acc := st.1 + s
  (acc, min st.2.1 acc, max st.2.2 acc)

private def runSpread (steps : List Int) : Int × Int × Int :=
  steps.foldl stepRun (0, 0, 0)

private def satRun (steps : List Int) : Int × Int × Int :=
  steps.foldl (fun st s =>
    let acc := satAdd st.1 s
    (acc, min st.2.1 acc, max st.2.2 acc)) (0, 0, 0)

private theorem min_abs {a b : Int} : (min a b).natAbs ≤ max a.natAbs b.natAbs := by
  by_cases h : a ≤ b
  · simp [Int.min_def, h, Nat.le_max_left]
  · simp [Int.min_def, h, Nat.le_max_right]

private theorem max_abs {a b : Int} : (max a b).natAbs ≤ max a.natAbs b.natAbs := by
  by_cases h : a ≤ b
  · simp [Int.max_def, h, Nat.le_max_right]
  · simp [Int.max_def, h, Nat.le_max_left]

private theorem satRun_eq_go (steps : List Int) (st : Int × Int × Int) (hw : ∀ w ∈ steps, w.natAbs ≤ 16)
      (ha : st.1.natAbs ≤ (7 - steps.length) * 16)
      (hl : st.2.1.natAbs ≤ (7 - steps.length) * 16)
      (hh : st.2.2.natAbs ≤ (7 - steps.length) * 16)
      (hn : steps.length ≤ 7) :
      steps.foldl (fun st s =>
        let acc := satAdd st.1 s
        (acc, min st.2.1 acc, max st.2.2 acc)) st =
      steps.foldl stepRun st :=
    match steps with
    | [] => by rfl
    | s :: rest => by
      have hs : s.natAbs ≤ 16 := hw s List.mem_cons_self
      have hlen1 : rest.length + 1 ≤ 7 := by simpa [List.length_cons] using hn
      have ha0 : st.1.natAbs ≤ (7 - (rest.length + 1)) * 16 := by
        simpa [List.length_cons] using ha
      have hbudget : st.1.natAbs + 16 ≤ (7 - rest.length) * 16 := by
        have hsub : 7 - rest.length = (7 - (rest.length + 1)) + 1 := by
          omega
        rw [hsub, Nat.add_mul, Nat.one_mul]
        omega
      have hsum : (st.1 + s).natAbs ≤ st.1.natAbs + s.natAbs := Int.natAbs_add_le _ _
      have hnew : (st.1 + s).natAbs ≤ (7 - rest.length) * 16 :=
        Nat.le_trans hsum (Nat.le_trans (Nat.add_le_add_left hs _) hbudget)
      have hin : inI64 (st.1 + s) :=
        inI64_small (Nat.le_trans hnew (Nat.le_trans
          (Nat.mul_le_mul_right 16 (Nat.sub_le 7 rest.length)) (by decide)))
      have hstep : satAdd st.1 s = st.1 + s := satAdd_eq hin
      simp only [List.foldl_cons, hstep, stepRun]
      apply satRun_eq_go rest (st.1 + s, min st.2.1 (st.1 + s), max st.2.2 (st.1 + s))
      · intro w hm
        exact hw w (List.mem_cons_of_mem s hm)
      · simpa using hnew
      · have hlo : (min st.2.1 (st.1 + s)).natAbs ≤ (7 - rest.length) * 16 := by
          have hmax : max st.2.1.natAbs (st.1 + s).natAbs ≤ (7 - rest.length) * 16 := by
            have hl0 : st.2.1.natAbs ≤ (7 - (rest.length + 1)) * 16 := by
              simpa [List.length_cons] using hl
            have : (7 - (rest.length + 1)) * 16 ≤ (7 - rest.length) * 16 := by
              have hsub : 7 - (rest.length + 1) ≤ 7 - rest.length := by omega
              exact Nat.mul_le_mul_right 16 hsub
            exact Nat.max_le.mpr ⟨Nat.le_trans hl0 this, hnew⟩
          exact Nat.le_trans min_abs hmax
        exact hlo
      · have hhi : (max st.2.2 (st.1 + s)).natAbs ≤ (7 - rest.length) * 16 := by
          have hmax : max st.2.2.natAbs (st.1 + s).natAbs ≤ (7 - rest.length) * 16 := by
            have hh0 : st.2.2.natAbs ≤ (7 - (rest.length + 1)) * 16 := by
              simpa [List.length_cons] using hh
            have : (7 - (rest.length + 1)) * 16 ≤ (7 - rest.length) * 16 := by
              have hsub : 7 - (rest.length + 1) ≤ 7 - rest.length := by omega
              exact Nat.mul_le_mul_right 16 hsub
            exact Nat.max_le.mpr ⟨Nat.le_trans hh0 this, hnew⟩
          exact Nat.le_trans max_abs hmax
        exact hhi
      · omega

private theorem satRun_eq (steps : List Int) (hw : ∀ w ∈ steps, w.natAbs ≤ 16)
    (hlen : steps.length ≤ 7) : satRun steps = runSpread steps := by
  simpa [satRun, runSpread] using
    satRun_eq_go steps (0, 0, 0) hw (by simp) (by simp) (by simp) hlen

private structure SpreadInv (pre : List Int) (st : Int × Int × Int) : Prop where
  lo0 : st.2.1 ≤ 0
  hi0 : 0 ≤ st.2.2
  acc : st.1 = pre.foldl (· + ·) 0
  bound : ∀ i, i ≤ pre.length →
    st.2.1 ≤ (pre.take i).foldl (· + ·) 0 ∧ (pre.take i).foldl (· + ·) 0 ≤ st.2.2

private theorem spreadInv_nil : SpreadInv [] (0, 0, 0) where
  lo0 := by decide
  hi0 := by decide
  acc := by simp
  bound i hi := by
    simp at hi
    subst hi
    simp

private theorem spreadInv_step {pre : List Int} {st : Int × Int × Int} {s : Int}
    (h : SpreadInv pre st) : SpreadInv (pre ++ [s]) (stepRun st s) where
  lo0 := by
    simp [stepRun]
    exact Int.le_trans (Int.min_le_left _ _) h.lo0
  hi0 := by
    simp [stepRun]
    exact Int.le_trans h.hi0 (Int.le_max_left _ _)
  acc := by
    simp [stepRun, h.acc, List.foldl_append, List.foldl_cons, List.foldl_nil]
  bound i hi := by
    by_cases hle : i ≤ pre.length
    · rw [List.take_append_of_le_length hle]
      refine ⟨?_, ?_⟩
      · simpa [stepRun] using Int.le_trans (Int.min_le_left _ _) (h.bound i hle).1
      · simpa [stepRun] using Int.le_trans (h.bound i hle).2 (Int.le_max_left _ _)
    · have hi' : i = pre.length + 1 := by
        simp [List.length_append, List.length_cons] at hi
        omega
      subst hi'
      have htake : (pre ++ [s]).take (pre.length + 1) = pre ++ [s] := by
        rw [List.take_of_length_le]
        simp [List.length_append]
      rw [htake]
      simp [stepRun, List.foldl_append, List.foldl_cons, List.foldl_nil, h.acc]
      exact ⟨Int.min_le_right _ _, Int.le_max_right _ _⟩

private theorem spreadInv_run_go (pre steps : List Int) (h : SpreadInv pre (runSpread pre)) :
      SpreadInv (pre ++ steps) (steps.foldl stepRun (runSpread pre)) := by
    induction steps generalizing pre with
    | nil => simpa using h
    | cons s steps ih =>
      have hstep := spreadInv_step (st := runSpread pre) (s := s) h
      have hrun : runSpread (pre ++ [s]) = stepRun (runSpread pre) s := by
        simp [runSpread, List.foldl_append, stepRun]
      have hstep' : SpreadInv (pre ++ [s]) (runSpread (pre ++ [s])) := by
        simpa [hrun] using hstep
      simp only [List.foldl_cons]
      rw [← hrun]
      simpa [List.append_assoc] using ih (pre ++ [s]) hstep'

private theorem spreadInv_run (steps : List Int) : SpreadInv steps (runSpread steps) := by
  have h := spreadInv_run_go [] steps spreadInv_nil
  simpa [runSpread] using h

private theorem partial_diff_le (steps : List Int) (i j : Nat)
    (hi : i ≤ steps.length) (hj : j ≤ steps.length) :
    (steps.take i).foldl (· + ·) 0 - (steps.take j).foldl (· + ·) 0 ≤
      (runSpread steps).2.2 - (runSpread steps).2.1 := by
  have hinv := spreadInv_run steps
  have hi' := (hinv.bound i hi).2
  have hj' := (hinv.bound j hj).1
  omega

private theorem run_final_abs_go (steps : List Int) (st : Int × Int × Int) (hw : ∀ w ∈ steps, w.natAbs ≤ 16)
      (ha : st.1.natAbs ≤ (7 - steps.length) * 16)
      (hl : st.2.1.natAbs ≤ (7 - steps.length) * 16)
      (hh : st.2.2.natAbs ≤ (7 - steps.length) * 16)
      (hn : steps.length ≤ 7) :
      let r := steps.foldl stepRun st
      r.1.natAbs ≤ 112 ∧ r.2.1.natAbs ≤ 112 ∧ r.2.2.natAbs ≤ 112 :=
    match steps with
    | [] => by
      exact ⟨Nat.le_trans ha (by decide), Nat.le_trans hl (by decide), Nat.le_trans hh (by decide)⟩
    | s :: rest => by
      have hs : s.natAbs ≤ 16 := hw s List.mem_cons_self
      have hlen1 : rest.length + 1 ≤ 7 := by simpa [List.length_cons] using hn
      have hbudget : st.1.natAbs + 16 ≤ (7 - rest.length) * 16 := by
        have hsub : 7 - rest.length = (7 - (rest.length + 1)) + 1 := by omega
        have ha0 : st.1.natAbs ≤ (7 - (rest.length + 1)) * 16 := by
          simpa [List.length_cons] using ha
        rw [hsub, Nat.add_mul, Nat.one_mul] at *
        omega
      have hsum : (st.1 + s).natAbs ≤ st.1.natAbs + s.natAbs := Int.natAbs_add_le _ _
      have hnew : (st.1 + s).natAbs ≤ (7 - rest.length) * 16 :=
        Nat.le_trans hsum (Nat.le_trans (Nat.add_le_add_left hs _) hbudget)
      have hlo : (min st.2.1 (st.1 + s)).natAbs ≤ (7 - rest.length) * 16 := by
        have hl0 : st.2.1.natAbs ≤ (7 - (rest.length + 1)) * 16 := by
          simpa [List.length_cons] using hl
        have hgrow : (7 - (rest.length + 1)) * 16 ≤ (7 - rest.length) * 16 := by
          have : 7 - (rest.length + 1) ≤ 7 - rest.length := by omega
          exact Nat.mul_le_mul_right 16 this
        exact Nat.le_trans min_abs (Nat.max_le.mpr ⟨Nat.le_trans hl0 hgrow, hnew⟩)
      have hhi : (max st.2.2 (st.1 + s)).natAbs ≤ (7 - rest.length) * 16 := by
        have hh0 : st.2.2.natAbs ≤ (7 - (rest.length + 1)) * 16 := by
          simpa [List.length_cons] using hh
        have hgrow : (7 - (rest.length + 1)) * 16 ≤ (7 - rest.length) * 16 := by
          have : 7 - (rest.length + 1) ≤ 7 - rest.length := by omega
          exact Nat.mul_le_mul_right 16 this
        exact Nat.le_trans max_abs (Nat.max_le.mpr ⟨Nat.le_trans hh0 hgrow, hnew⟩)
      simpa [List.foldl_cons, stepRun] using
        run_final_abs_go rest (st.1 + s, min st.2.1 (st.1 + s), max st.2.2 (st.1 + s))
          (fun w hm => hw w (List.mem_cons_of_mem s hm)) hnew hlo hhi
          (by omega)

private theorem run_final_abs (steps : List Int) (hw : ∀ w ∈ steps, w.natAbs ≤ 16)
    (hlen : steps.length ≤ 7) :
    (runSpread steps).1.natAbs ≤ 112 ∧ (runSpread steps).2.1.natAbs ≤ 112 ∧
      (runSpread steps).2.2.natAbs ≤ 112 := by
  simpa [runSpread] using
    run_final_abs_go steps (0, 0, 0) hw (by simp) (by simp) (by simp) hlen

private theorem spread_eq_gap (steps : List Int) (hw : ∀ w ∈ steps, w.natAbs ≤ 16)
    (hlen : steps.length ≤ 7) :
    spread steps = (runSpread steps).2.2 - (runSpread steps).2.1 := by
  have hrun := satRun_eq steps hw hlen
  have habs := run_final_abs steps hw hlen
  have hsub : inI64 ((runSpread steps).2.2 - (runSpread steps).2.1) := by
    have hdiff : ((runSpread steps).2.2 - (runSpread steps).2.1).natAbs ≤ 224 := by
      have := Int.natAbs_sub_le (runSpread steps).2.2 (runSpread steps).2.1
      exact Nat.le_trans this (by
        have hhi := habs.2.2
        have hlo := habs.2.1
        omega)
    exact inI64_small (Nat.le_trans hdiff (by decide))
  simp only [satRun] at hrun
  simp only [spread]
  rw [hrun]
  exact satSub_eq hsub

private theorem tie_step_abs (t : PointsTable) (h : checkOk t = true) (k : Feature)
    (hk : k = .age ∨ k = .balance) : ∀ w ∈ t.steps.of k, w.natAbs ≤ 16 := by
  intro w hw
  have habs := step_natAbs k w ((checkOk_passes t h).1 k w hw)
  cases hk with
  | inl hk => simp [Feature.isPrimary, hk] at habs; exact habs
  | inr hk => simp [Feature.isPrimary, hk] at habs; exact habs

private theorem tie_len (t : PointsTable) (k : Feature) (hk : k = .age ∨ k = .balance) :
    (t.steps.of k).length = 7 := by
  cases hk with
  | inl hk => subst hk; simp [steps_len t .age, Feature.levels]
  | inr hk => subst hk; simp [steps_len t .balance, Feature.levels]

theorem check_roles_tiePart (t : PointsTable) (h : checkOk t = true) (f g : Features) :
    tableTie t f - tableTie t g < QUANT := by
  have hage := tie_step_abs t h .age (by simp)
  have hbal := tie_step_abs t h .balance (by simp)
  have hlenA := tie_len t .age (by simp)
  have hlenB := tie_len t .balance (by simp)
  have hdiffA := partial_diff_le (t.steps.of .age) f.age.val g.age.val
    (by rw [hlenA]; exact Nat.le_sub_one_of_lt f.age.isLt)
    (by rw [hlenA]; exact Nat.le_sub_one_of_lt g.age.isLt)
  have hdiffB := partial_diff_le (t.steps.of .balance) f.balance.val g.balance.val
    (by rw [hlenB]; exact Nat.le_sub_one_of_lt f.balance.isLt)
    (by rw [hlenB]; exact Nat.le_sub_one_of_lt g.balance.isLt)
  have hgapA := spread_eq_gap (t.steps.of .age) hage (Nat.le_of_eq hlenA)
  have hgapB := spread_eq_gap (t.steps.of .balance) hbal (Nat.le_of_eq hlenB)
  have hnonnegA : 0 ≤ spread (t.steps.of .age) := by
    rw [hgapA]
    have hinv := spreadInv_run (t.steps.of .age)
    have hlo := hinv.lo0
    have hhi := hinv.hi0
    omega
  have hnonnegB : 0 ≤ spread (t.steps.of .balance) := by
    rw [hgapB]
    have hinv := spreadInv_run (t.steps.of .balance)
    have hlo := hinv.lo0
    have hhi := hinv.hi0
    omega
  have hsum : inI64 (spread (t.steps.of .age) + spread (t.steps.of .balance)) := by
    have ha : (spread (t.steps.of .age)).natAbs ≤ 224 := by
      rw [hgapA]
      have habs := run_final_abs (t.steps.of .age) hage (Nat.le_of_eq hlenA)
      have hsub := Int.natAbs_sub_le (runSpread (t.steps.of .age)).2.2
        (runSpread (t.steps.of .age)).2.1
      have hlo := habs.2.1
      have hhi := habs.2.2
      omega
    have hb : (spread (t.steps.of .balance)).natAbs ≤ 224 := by
      rw [hgapB]
      have habs := run_final_abs (t.steps.of .balance) hbal (Nat.le_of_eq hlenB)
      have hsub := Int.natAbs_sub_le (runSpread (t.steps.of .balance)).2.2
        (runSpread (t.steps.of .balance)).2.1
      have hlo := habs.2.1
      have hhi := habs.2.2
      omega
    exact inI64_small (Nat.le_trans (Int.natAbs_add_le _ _) (by omega))
  have hts : tieSpread t = spread (t.steps.of .age) + spread (t.steps.of .balance) := by
    simp [tieSpread, satAdd_eq hsum]
  have hlt : tableTie t f - tableTie t g ≤ tieSpread t := by
    simp only [tableTie, plainContribution, Features.get, hgapA, hgapB, hts]
    omega
  have hcheck := (checkOk_passes t h).2.1
  omega

/-- V2-R. Tie features reorder only inputs whose primary scores are equal. -/
theorem check_roles (t : PointsTable) (h : checkOk t = true) (f g : Features) :
    tablePrimary t g < tablePrimary t f → t.score g < t.score f := by
  intro hlt
  have hdvd : QUANT ∣ tablePrimary t f - tablePrimary t g := by
    have hdiff : tablePrimary t f - tablePrimary t g =
        (plainContribution t .rtt f.rtt.val - plainContribution t .rtt g.rtt.val) +
          (plainContribution t .loss f.loss.val - plainContribution t .loss g.loss.val) +
          (plainContribution t .delivery f.delivery.val -
            plainContribution t .delivery g.delivery.val) := by
      simp [tablePrimary, Features.get]
      omega
    rw [hdiff]
    exact Int.dvd_add
      (Int.dvd_add
        (Int.dvd_sub (primary_quant t h .rtt (by simp [Feature.isPrimary]) f.rtt.val)
          (primary_quant t h .rtt (by simp [Feature.isPrimary]) g.rtt.val))
        (Int.dvd_sub (primary_quant t h .loss (by simp [Feature.isPrimary]) f.loss.val)
          (primary_quant t h .loss (by simp [Feature.isPrimary]) g.loss.val)))
      (Int.dvd_sub (primary_quant t h .delivery (by simp [Feature.isPrimary]) f.delivery.val)
        (primary_quant t h .delivery (by simp [Feature.isPrimary]) g.delivery.val))
  have hge := quant_le_of_pos hdvd (Int.sub_pos.mpr hlt)
  have htie : -QUANT < tableTie t f - tableTie t g := by
    have hswap := check_roles_tiePart t h g f
    omega
  have hf := score_sum t h f
  have hg := score_sum t h g
  have hscore : t.score f - t.score g =
      (tablePrimary t f - tablePrimary t g) + (tableTie t f - tableTie t g) := by
    rw [hf, hg]
    simp [tablePrimary, tableTie, Features.get]
    omega
  omega

/-- All five features at once. A weakly worse primary (higher rtt, higher
    loss, lower delivery) cannot raise the score by a full quantum, because
    the primary part does not rise and the tie part moves by less than
    `QUANT`. With age and balance fixed, the score does not rise at all. -/
theorem check_dominance (t : PointsTable) (h : checkOk t = true) (f g : Features)
    (hrtt : f.rtt ≤ g.rtt) (hloss : f.loss ≤ g.loss) (hdel : g.delivery ≤ f.delivery) :
    t.score g < t.score f + QUANT ∧
      (f.age = g.age → f.balance = g.balance → t.score g ≤ t.score f) := by
  have hR := plain_antitone (t.steps.of .rtt) (rtt_nonpos t h) f.rtt.val g.rtt.val hrtt
  have hL := plain_antitone (t.steps.of .loss) (loss_nonpos t h) f.loss.val g.loss.val hloss
  have hD := plain_mono (t.steps.of .delivery) (delivery_nonneg t h)
    g.delivery.val f.delivery.val hdel
  have hprim : tablePrimary t g ≤ tablePrimary t f := by
    simp only [tablePrimary, Features.get, plainContribution]
    omega
  have htie : tableTie t g - tableTie t f < QUANT := check_roles_tiePart t h g f
  have hf := score_sum t h f
  have hg := score_sum t h g
  have hdiff : t.score g - t.score f =
      (tablePrimary t g - tablePrimary t f) + (tableTie t g - tableTie t f) := by
    rw [hf, hg]
    simp [tablePrimary, tableTie, Features.get]
    omega
  refine ⟨?_, ?_⟩
  · omega
  · intro ha hb
    have htie0 : tableTie t g = tableTie t f := by
      simp [tableTie, plainContribution, Features.get, ha, hb]
    omega

private theorem fixedRule_bandInI64 (f : Features) : Band.inI64 (fixedRule f) := by
  have hb := fixedRule_bounds f
  unfold Band.inI64 Band.i64Min Band.i64Max
  omega

/-- Every score of a passing table fits in `i64`. -/
theorem checkOk_score_inI64 (t : PointsTable) (h : checkOk t = true) (f : Features) :
    Band.inI64 (t.score f) := by
  have habs := (check_noSaturation t h f).2
  have hW : inI64 (t.score f) := inI64_small (Nat.le_trans habs (by decide))
  simpa [inI64, Band.inI64, i64Min, i64Max, Band.i64Min, Band.i64Max] using hW

/-- A passing table used as the rule has the same pick under Rust's saturating
    floor as under unbounded subtraction. -/
theorem checkOk_bandPickSat (t : PointsTable) (h : checkOk t = true)
    (policy : Option (Features → Int)) (cs : List (Band.Candidate Features)) (margin : Int) :
    Band.bandPickSat t.score policy cs margin = Band.bandPick t.score policy cs margin :=
  Band.bandPickSat_eq_bandPick t.score policy cs margin
    (fun c _ => checkOk_score_inI64 t h c.features)

/-- A passing table used as the policy keeps band soundness for the fixed
    rule, and the saturating floor agrees with unbounded subtraction. Harm is
    the band margin. The checker does not replace it. -/
theorem checkOk_policy_band (t : PointsTable) (h : checkOk t = true)
    (cs : List (Band.Candidate Features)) (margin : Int) (hne : cs ≠ []) :
    (∀ f, Band.inI64 (t.score f)) ∧
    Band.bandPickSat fixedRule (some t.score) cs margin =
      Band.bandPick fixedRule (some t.score) cs margin ∧
    ∃ i, ∃ hi : i < cs.length,
      (Band.bandPick fixedRule (some t.score) cs margin).chosen = some i ∧
        ∀ j (hj : j < cs.length),
          fixedRule cs[j].features - max margin 0 ≤ fixedRule cs[i].features := by
  refine ⟨checkOk_score_inI64 t h, ?_, Band.bandPick_sound fixedRule (some t.score) cs margin hne⟩
  exact Band.bandPickSat_eq_bandPick fixedRule (some t.score) cs margin
    (fun c _ => fixedRule_bandInI64 c.features)

end Weights
