import Kernels
open Aeneas Aeneas.Std Result
set_option maxHeartbeats 1500000

namespace kernels

/-- The accumulated units are exact or the mathematical sum is out of range. -/
theorem add_units_exact (a b : I128) :
    ∃ out, add_units a b = ok out ∧ (
      match out with
      | some z => z.val = a.val + b.val
      | none => ¬ (I128.min ≤ a.val + b.val ∧ a.val + b.val ≤ I128.max)) := by
  refine ⟨I128.checked_add a b, rfl, ?_⟩
  have h := I128.checked_add_bv_spec a b
  unfold I128.checked_add
  cases he : core.num.checked_add_IScalar a b <;> rw [he] at h
  · exact h
  · exact h.2.2.1

private lemma u8_eq_of_val {s : U8} {k : ℕ} (hk : k < 256) (h : s.val = k) :
    s = UScalar.mk (ty := .U8) (BitVec.ofNat 8 k) := by
  cases s with
  | mk bv =>
    congr 1
    apply BitVec.eq_of_toNat_eq
    change bv.toNat = (BitVec.ofNat 8 k).toNat
    rw [BitVec.toNat_ofNat]
    change bv.toNat = k at h
    rw [h, Nat.mod_eq_of_lt hk]

private lemma pow10_case (s : U8) (k : ℕ) (d : I128)
    (hs : s.val = k) (hk : k ≤ 18) (hd : d.val = (10 : ℤ) ^ k)
    (hpow : pow10 s = ok d) :
    pow10 s ⦃ r =>
      r.val = (10 : ℤ) ^ (min s.val 18) ∧
      (s.val ≠ 0 → 10 ≤ r.val ∧ r.val ≤ 10 ^ 18 ∧ r.val % 2 = 0) ⦄ := by
  rw [hpow, WP.spec_ok, hs, hd, Nat.min_eq_left hk]
  refine ⟨rfl, fun hne => ?_⟩
  have hcases :
      k = 1 ∨ k = 2 ∨ k = 3 ∨ k = 4 ∨ k = 5 ∨ k = 6 ∨ k = 7 ∨ k = 8 ∨ k = 9 ∨
      k = 10 ∨ k = 11 ∨ k = 12 ∨ k = 13 ∨ k = 14 ∨ k = 15 ∨ k = 16 ∨ k = 17 ∨ k = 18 := by
    omega
  rcases hcases with rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl|rfl <;>
    decide

/-- `pow10` returns the exact power of ten for `min(scale, 18)`. -/
theorem pow10_spec (scale : U8) :
    pow10 scale ⦃ d =>
      d.val = (10 : ℤ) ^ (min scale.val 18) ∧
      (scale.val ≠ 0 → 10 ≤ d.val ∧ d.val ≤ 10 ^ 18 ∧ d.val % 2 = 0) ⦄ := by
  by_cases hlt : scale.val < 18
  · have hcases :
        scale.val = 0 ∨ scale.val = 1 ∨ scale.val = 2 ∨ scale.val = 3 ∨
        scale.val = 4 ∨ scale.val = 5 ∨ scale.val = 6 ∨ scale.val = 7 ∨
        scale.val = 8 ∨ scale.val = 9 ∨ scale.val = 10 ∨ scale.val = 11 ∨
        scale.val = 12 ∨ scale.val = 13 ∨ scale.val = 14 ∨ scale.val = 15 ∨
        scale.val = 16 ∨ scale.val = 17 := by omega
    rcases hcases with h|h|h|h|h|h|h|h|h|h|h|h|h|h|h|h|h|h
    · exact pow10_case scale 0 1#i128 h (by omega)
        (by have hv : (1#i128).val = 1 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 1 10#i128 h (by omega)
        (by have hv : (10#i128).val = 10 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 2 100#i128 h (by omega)
        (by have hv : (100#i128).val = 100 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 3 1000#i128 h (by omega)
        (by have hv : (1000#i128).val = 1000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 4 10000#i128 h (by omega)
        (by have hv : (10000#i128).val = 10000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 5 100000#i128 h (by omega)
        (by have hv : (100000#i128).val = 100000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 6 1000000#i128 h (by omega)
        (by have hv : (1000000#i128).val = 1000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 7 10000000#i128 h (by omega)
        (by have hv : (10000000#i128).val = 10000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 8 100000000#i128 h (by omega)
        (by have hv : (100000000#i128).val = 100000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 9 1000000000#i128 h (by omega)
        (by have hv : (1000000000#i128).val = 1000000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 10 10000000000#i128 h (by omega)
        (by have hv : (10000000000#i128).val = 10000000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 11 100000000000#i128 h (by omega)
        (by have hv : (100000000000#i128).val = 100000000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 12 1000000000000#i128 h (by omega)
        (by have hv : (1000000000000#i128).val = 1000000000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 13 10000000000000#i128 h (by omega)
        (by have hv : (10000000000000#i128).val = 10000000000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 14 100000000000000#i128 h (by omega)
        (by have hv : (100000000000000#i128).val = 100000000000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 15 1000000000000000#i128 h (by omega)
        (by have hv : (1000000000000000#i128).val = 1000000000000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 16 10000000000000000#i128 h (by omega)
        (by have hv : (10000000000000000#i128).val = 10000000000000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
    · exact pow10_case scale 17 100000000000000000#i128 h (by omega)
        (by have hv : (100000000000000000#i128).val = 100000000000000000 := I128.ofInt_val_eq _; rw [hv]; decide)
        (by rw [congrArg pow10 (u8_eq_of_val (by decide) h)]; rfl)
  · have h18 : 18 ≤ scale.val := by omega
    cases scale with
    | mk bv =>
      change 18 ≤ bv.toNat at h18
      unfold pow10
      split
      case h_19 =>
        rw [WP.spec_ok]
        change (1000000000000000000#i128).val = (10 : ℤ) ^ (min bv.toNat 18) ∧
          (bv.toNat ≠ 0 → 10 ≤ (1000000000000000000#i128).val ∧
            (1000000000000000000#i128).val ≤ 10 ^ 18 ∧
            (1000000000000000000#i128).val % 2 = 0)
        rw [Nat.min_eq_right h18]
        have hv : (1000000000000000000#i128).val = 1000000000000000000 := I128.ofInt_val_eq _
        rw [hv]
        exact ⟨by decide, fun _ => by decide⟩
      all_goals
        rename_i heq
        have hval := congrArg (fun x : U8 => x.bv.toNat) heq
        dsimp only at hval
        rw [hval] at h18
        exact absurd h18 (by decide)

/-- Unconditional rounding error bound for `round_scaled` (scales above 18 are
    clamped to 18). All internal division, remainder, negation, addition, and
    subtraction safety obligations are discharged directly in Lean. -/
theorem round_scaled_error (mantissa : I128) (scale : U8) :
    round_scaled mantissa scale ⦃ z =>
      -((10 : ℤ) ^ (min scale.val 18)) <
        2 * (z.val * (10 : ℤ) ^ (min scale.val 18) - mantissa.val) ∧
      2 * (z.val * (10 : ℤ) ^ (min scale.val 18) - mantissa.val) ≤
        (10 : ℤ) ^ (min scale.val 18) ⦄ := by
  unfold round_scaled
  split
  · rename_i hs
    have hsv : scale.val = 0 := by
      rw [hs]
      exact U8.ofNatCore_val_eq _
    simp only [WP.spec_ok, hsv, Nat.zero_min, Int.pow_zero]
    omega
  · rename_i hs
    have hne : scale.val ≠ 0 := by
      intro h0
      apply hs
      exact u8_eq_of_val (by decide) h0
    have h2 : (2#i128).val = 2 := I128.ofInt_val_eq _
    have h1v : (1#i128).val = 1 := I128.ofInt_val_eq _
    apply WP.spec_bind (pow10_spec scale)
    intro div hdiv
    rcases hdiv with ⟨hdiv_eq, hdiv_props⟩
    rcases hdiv_props hne with ⟨hdiv_lo, _, hdiv_even⟩
    apply WP.spec_bind
      (I128.div_spec (x := div) (y := 2#i128) (by rw [h2]; omega) (by rw [h2]; rintro ⟨_, h⟩; omega))
    intro half hhalf
    have hhalf_eq : div.val = 2 * half.val := by
      rw [h2, Int.tdiv_eq_ediv_of_nonneg (by omega)] at hhalf
      omega
    have hhalf_lo : 5 ≤ half.val := by omega
    apply WP.spec_bind
      (I128.div_spec (x := mantissa) (y := div) (by omega) (by rintro ⟨_, h⟩; omega))
    intro q hq
    apply WP.spec_bind (I128.rem_spec mantissa (y := div) (by omega))
    intro r hr
    have hqr : div.val * q.val + r.val = mantissa.val := by
      rw [hq, hr]
      exact Int.mul_tdiv_add_tmod mantissa.val div.val
    have hr_hi : r.val < div.val := by
      rw [hr]
      exact Int.tmod_lt_of_pos mantissa.val (by omega)
    have hr_lo : -div.val < r.val := by
      rw [hr]
      exact Int.lt_tmod_of_pos mantissa.val (by omega)
    have hm_min : -170141183460469231731687303715884105728 ≤ mantissa.val := by
      have h := mantissa.hBounds.1
      change -(2 ^ (128 - 1) : ℤ) ≤ mantissa.val at h
      omega
    have hm_max : mantissa.val ≤ 170141183460469231731687303715884105727 := by
      have h := mantissa.hBounds.2
      change mantissa.val < (2 ^ (128 - 1) : ℤ) at h
      omega
    have hq_hi : q.val < I128.max := by
      rw [I128.max_eq]
      by_contra h
      have h1 : 10 * (170141183460469231731687303715884105727 - 1) ≤
          div.val * (170141183460469231731687303715884105727 - 1) :=
        Int.mul_le_mul_of_nonneg_right (by omega) (by omega)
      have h2' : div.val * (170141183460469231731687303715884105727 - 1) ≤
          div.val * (q.val - 1) :=
        Int.mul_le_mul_of_nonneg_left (by omega) (by omega)
      have hsub : div.val * (q.val - 1) = div.val * q.val - div.val := by
        rw [Int.mul_sub, Int.mul_one]
      omega
    have hq_lo : I128.min < q.val := by
      rw [I128.min_eq]
      by_contra h
      have h1 : div.val * (q.val + 1) ≤
          div.val * (-170141183460469231731687303715884105728 + 1) :=
        Int.mul_le_mul_of_nonneg_left (by omega) (by omega)
      have h2' : div.val * (-170141183460469231731687303715884105728 + 1) ≤
          10 * (-170141183460469231731687303715884105728 + 1) :=
        Int.mul_le_mul_of_nonpos_right (by omega) (by omega)
      have hadd : div.val * (q.val + 1) = div.val * q.val + div.val := by
        rw [Int.mul_add, Int.mul_one]
      omega
    rw [← hdiv_eq]
    split
    · rename_i hge_raw
      have hge : half.val ≤ r.val := (IScalar.le_equiv half r).1 hge_raw
      have hqadd_min : I128.min ≤ q.val + (1#i128).val := by
        rw [h1v, I128.min_eq]; rw [I128.min_eq] at hq_lo; omega
      have hqadd_max : q.val + (1#i128).val ≤ I128.max := by
        rw [h1v, I128.max_eq]; rw [I128.max_eq] at hq_hi; omega
      apply WP.spec_mono (I128.add_spec (x := q) (y := 1#i128) hqadd_min hqadd_max)
      intro z hz
      have hdiff : z.val * div.val - mantissa.val = div.val - r.val := by
        rw [hz, h1v, Int.add_mul, Int.one_mul, Int.mul_comm q.val div.val, ← hqr]
        omega
      omega
    · rename_i hlt_raw
      have hlt : r.val < half.val := by
        have hnot : ¬ (half.val ≤ r.val) := fun h => hlt_raw ((IScalar.le_equiv half r).2 h)
        omega
      have hhalf_ne_min : (half.val : ℤ) ≠ IScalar.min .I128 := by
        rw [IScalar.min_IScalarTy_I128_eq, I128.min_eq]
        omega
      apply WP.spec_bind (HNeg.hNeg.step half hhalf_ne_min)
      intro nh hnh
      have hnh' : nh.val = -half.val := hnh
      split
      · rename_i hlt2_raw
        have hlt2 : r.val < -half.val := by
          have := (IScalar.lt_equiv r nh).1 hlt2_raw
          omega
        have hqsub_min : I128.min ≤ q.val - (1#i128).val := by
          rw [h1v, I128.min_eq]; rw [I128.min_eq] at hq_lo; omega
        have hqsub_max : q.val - (1#i128).val ≤ I128.max := by
          rw [h1v, I128.max_eq]; rw [I128.max_eq] at hq_hi; omega
        apply WP.spec_mono (I128.sub_spec (x := q) (y := 1#i128) hqsub_min hqsub_max)
        intro z hz
        have hdiff : z.val * div.val - mantissa.val = -div.val - r.val := by
          rw [hz, h1v, Int.sub_mul, Int.one_mul, Int.mul_comm q.val div.val, ← hqr]
          omega
        omega
      · rename_i hge2_raw
        have hge2 : -half.val ≤ r.val := by
          have hnot : ¬ (r.val < nh.val) := fun h => hge2_raw ((IScalar.lt_equiv r nh).2 h)
          omega
        simp only [WP.spec_ok]
        have hdiff : q.val * div.val - mantissa.val = -r.val := by
          rw [Int.mul_comm q.val div.val, ← hqr]
          omega
        omega

/-- At a tie XPath selects the greater integer on both sides of zero,
    for every decimal scale up to 18. -/
theorem rounding_error (mantissa : I128) (scale : U8) (hs : scale.val ≤ 18) :
    round_scaled mantissa scale ⦃ z =>
      -((10 : ℤ) ^ scale.val) < 2 * (z.val * (10 : ℤ) ^ scale.val - mantissa.val) ∧
      2 * (z.val * (10 : ℤ) ^ scale.val - mantissa.val) ≤ (10 : ℤ) ^ scale.val ⦄ := by
  simpa only [Nat.min_eq_left hs] using round_scaled_error mantissa scale

end kernels
