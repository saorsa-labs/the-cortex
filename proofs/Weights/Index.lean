import Init
import Weights.Basic

namespace Weights

/-! `Features.index` and `Features.ofIndex` are inverses, and `Features.all`
lists each of the 65,536 inputs once. -/

private theorem mul8_add_mod (x b : Nat) (hb : b < 8) : (x * 8 + b) % 8 = b := by
  have hmul : (x * 8) % 8 = 0 := Nat.mul_mod_left x 8
  rw [Nat.add_mod, hmul, Nat.zero_add, Nat.mod_mod, Nat.mod_eq_of_lt hb]

private theorem mul8_add_div (x b : Nat) (hb : b < 8) : (x * 8 + b) / 8 = x := by
  have h := Nat.div_add_mod (x * 8 + b) 8
  rw [mul8_add_mod x b hb] at h
  apply Nat.eq_of_mul_eq_mul_left (by decide : 0 < 8)
  have hdiv : 8 * ((x * 8 + b) / 8) = x * 8 := by omega
  simpa [Nat.mul_comm] using hdiv

private theorem peel8 (i : Nat) : i = (i / 8) * 8 + i % 8 := by
  have h := Nat.div_add_mod i 8
  rw [Nat.mul_comm] at h
  exact h.symm

private theorem recompose (i : Nat) (hi : i < 65536) :
    (((i / 4096 % 16 * 8 + i / 512 % 8) * 8 + i / 64 % 8) * 8 + i / 8 % 8) * 8 + i % 8 = i := by
  have hdiv : i / 4096 < 16 := by
    rw [Nat.div_lt_iff_lt_mul (by decide : 0 < 4096)]
    simpa using hi
  have hr : i / 4096 % 16 = i / 4096 := Nat.mod_eq_of_lt hdiv
  have e8 : i / 8 = (i / 64) * 8 + i / 8 % 8 := by
    have h := peel8 (i / 8)
    simpa [Nat.div_div_eq_div_mul] using h
  have e64 : i / 64 = (i / 512) * 8 + i / 64 % 8 := by
    have h := peel8 (i / 64)
    simpa [Nat.div_div_eq_div_mul] using h
  have e512 : i / 512 = (i / 4096) * 8 + i / 512 % 8 := by
    have h := peel8 (i / 512)
    simpa [Nat.div_div_eq_div_mul] using h
  have e4096 : i = (i / 8) * 8 + i % 8 := peel8 i
  calc
    (((i / 4096 % 16 * 8 + i / 512 % 8) * 8 + i / 64 % 8) * 8 + i / 8 % 8) * 8 + i % 8
        = (((i / 4096 * 8 + i / 512 % 8) * 8 + i / 64 % 8) * 8 + i / 8 % 8) * 8 + i % 8 := by
          rw [hr]
    _ = (((i / 512) * 8 + i / 64 % 8) * 8 + i / 8 % 8) * 8 + i % 8 := by rw [← e512]
    _ = ((i / 64) * 8 + i / 8 % 8) * 8 + i % 8 := by rw [← e64]
    _ = (i / 8) * 8 + i % 8 := by rw [← e8]
    _ = i := by rw [← e4096]

private theorem div_div_8 (i : Nat) : i / 8 / 8 = i / 64 := by
  rw [Nat.div_div_eq_div_mul]

private theorem div_div_64 (i : Nat) : i / 64 / 8 = i / 512 := by
  rw [Nat.div_div_eq_div_mul]

private theorem div_div_512 (i : Nat) : i / 512 / 8 = i / 4096 := by
  rw [Nat.div_div_eq_div_mul]

private theorem digit_balance (r l d a b : Nat) (hb : b < 8) :
    ((((r * 8 + l) * 8 + d) * 8 + a) * 8 + b) % 8 = b :=
  mul8_add_mod (((r * 8 + l) * 8 + d) * 8 + a) b hb

private theorem digit_div1 (r l d a b : Nat) (hb : b < 8) :
    ((((r * 8 + l) * 8 + d) * 8 + a) * 8 + b) / 8 = (((r * 8 + l) * 8 + d) * 8 + a) :=
  mul8_add_div (((r * 8 + l) * 8 + d) * 8 + a) b hb

private theorem digit_age (r l d a b : Nat) (ha : a < 8) (hb : b < 8) :
    ((((r * 8 + l) * 8 + d) * 8 + a) * 8 + b) / 8 % 8 = a := by
  rw [digit_div1 r l d a b hb]
  exact mul8_add_mod ((r * 8 + l) * 8 + d) a ha

private theorem digit_div2 (r l d a b : Nat) (ha : a < 8) (hb : b < 8) :
    ((((r * 8 + l) * 8 + d) * 8 + a) * 8 + b) / 64 = ((r * 8 + l) * 8 + d) := by
  rw [← div_div_8]
  rw [digit_div1 r l d a b hb]
  exact mul8_add_div ((r * 8 + l) * 8 + d) a ha

private theorem digit_delivery (r l d a b : Nat) (hd : d < 8) (ha : a < 8) (hb : b < 8) :
    ((((r * 8 + l) * 8 + d) * 8 + a) * 8 + b) / 64 % 8 = d := by
  rw [digit_div2 r l d a b ha hb]
  exact mul8_add_mod (r * 8 + l) d hd

private theorem digit_div3 (r l d a b : Nat) (hd : d < 8) (ha : a < 8) (hb : b < 8) :
    ((((r * 8 + l) * 8 + d) * 8 + a) * 8 + b) / 512 = r * 8 + l := by
  rw [← div_div_64]
  rw [digit_div2 r l d a b ha hb]
  exact mul8_add_div (r * 8 + l) d hd

private theorem digit_loss (r l d a b : Nat) (hl : l < 8) (hd : d < 8) (ha : a < 8) (hb : b < 8) :
    ((((r * 8 + l) * 8 + d) * 8 + a) * 8 + b) / 512 % 8 = l := by
  rw [digit_div3 r l d a b hd ha hb]
  exact mul8_add_mod r l hl

private theorem digit_div4 (r l d a b : Nat) (hl : l < 8) (hd : d < 8) (ha : a < 8) (hb : b < 8) :
    ((((r * 8 + l) * 8 + d) * 8 + a) * 8 + b) / 4096 = r := by
  rw [← div_div_512]
  rw [digit_div3 r l d a b hd ha hb]
  exact mul8_add_div r l hl

private theorem digit_rtt (r l d a b : Nat) (hr : r < 16) (hl : l < 8) (hd : d < 8)
    (ha : a < 8) (hb : b < 8) :
    ((((r * 8 + l) * 8 + d) * 8 + a) * 8 + b) / 4096 % 16 = r := by
  rw [digit_div4 r l d a b hl hd ha hb, Nat.mod_eq_of_lt hr]

private theorem Features.ext {f g : Features}
    (hr : f.rtt = g.rtt) (hl : f.loss = g.loss) (hd : f.delivery = g.delivery)
    (ha : f.age = g.age) (hb : f.balance = g.balance) : f = g := by
  cases f
  cases g
  subst hr hl hd ha hb
  rfl

theorem Features.index_lt (f : Features) : f.index < 65536 := by
  unfold Features.index
  have := f.rtt.isLt
  have := f.loss.isLt
  have := f.delivery.isLt
  have := f.age.isLt
  have := f.balance.isLt
  omega

theorem index_ofIndex (f : Features) : Features.ofIndex f.index = some f := by
  cases f with
  | mk r l d a b =>
    have hr : r.val < 16 := r.isLt
    have hl : l.val < 8 := l.isLt
    have hd : d.val < 8 := d.isLt
    have ha : a.val < 8 := a.isLt
    have hb : b.val < 8 := b.isLt
    have hlt : (⟨r, l, d, a, b⟩ : Features).index < 65536 := Features.index_lt _
    simp only [Features.ofIndex, hlt, ite_true]
    apply congrArg some
    apply Features.ext
    · apply Fin.ext
      simpa [Features.index] using digit_rtt r.val l.val d.val a.val b.val hr hl hd ha hb
    · apply Fin.ext
      simpa [Features.index] using digit_loss r.val l.val d.val a.val b.val hl hd ha hb
    · apply Fin.ext
      simpa [Features.index] using digit_delivery r.val l.val d.val a.val b.val hd ha hb
    · apply Fin.ext
      simpa [Features.index] using digit_age r.val l.val d.val a.val b.val ha hb
    · apply Fin.ext
      simp [Features.index]

theorem ofIndex_index (i : Nat) (h : i < 65536) :
    ∃ f : Features, Features.ofIndex i = some f ∧ f.index = i := by
  have hf : Features.ofIndex i =
      some ⟨⟨i / 4096 % 16, Nat.mod_lt _ (by decide)⟩, ⟨i / 512 % 8, Nat.mod_lt _ (by decide)⟩,
            ⟨i / 64 % 8, Nat.mod_lt _ (by decide)⟩, ⟨i / 8 % 8, Nat.mod_lt _ (by decide)⟩,
            ⟨i % 8, Nat.mod_lt _ (by decide)⟩⟩ := by
    simp [Features.ofIndex, h]
  refine ⟨_, hf, ?_⟩
  simp only [Features.index]
  exact recompose i h

private theorem map_index_range :
    ∀ n, n ≤ 65536 →
      ((List.range n).filterMap Features.ofIndex).map Features.index = List.range n
  | 0, _ => by simp
  | n + 1, h => by
    have hn : n ≤ 65536 := Nat.le_of_lt h
    have hi : n < 65536 := h
    obtain ⟨f, hf, hidx⟩ := ofIndex_index n hi
    rw [List.range_succ, List.filterMap_append, List.map_append, map_index_range n hn]
    simp [hf, hidx]

private theorem nodup_of_nodup_map {α β : Type} {f : α → β} {l : List α}
    (h : (l.map f).Nodup) : l.Nodup := by
  induction l with
  | nil => simp
  | cons a l ih =>
    simp only [List.map_cons, List.nodup_cons] at h
    refine List.nodup_cons.mpr ⟨?_, ih h.2⟩
    intro ha
    exact h.1 (List.mem_map.mpr ⟨a, ha, rfl⟩)

theorem features_all_length : Features.all.length = 65536 := by
  unfold Features.all
  rw [List.length_filterMap_eq_countP]
  have hcount : List.countP (fun i => (Features.ofIndex i).isSome) (List.range 65536) =
      (List.range 65536).length := by
    rw [List.countP_eq_length]
    intro i hi
    have hi' : i < 65536 := List.mem_range.mp hi
    simp [Features.ofIndex, hi']
  rw [hcount, List.length_range]

theorem features_all_complete (f : Features) : f ∈ Features.all := by
  unfold Features.all
  rw [List.mem_filterMap]
  exact ⟨f.index, List.mem_range.mpr f.index_lt, index_ofIndex f⟩

/-- Each input appears once. -/
theorem features_all_nodup : Features.all.Nodup := by
  have hmap := map_index_range 65536 (Nat.le_refl _)
  have hnodup : (Features.all.map Features.index).Nodup := by
    unfold Features.all
    rw [hmap]
    exact List.nodup_range
  exact nodup_of_nodup_map hnodup

end Weights
