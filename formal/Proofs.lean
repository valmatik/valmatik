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

private def pow10Check (k : ℕ) : Bool :=
  match pow10 (UScalar.mk (BitVec.ofNat 8 k)) with
  | ok d =>
    decide (d.val = (10 : ℤ) ^ (min k 18) ∧
      (k ≠ 0 → 10 ≤ d.val ∧ d.val ≤ 10 ^ 18 ∧ d.val % 2 = 0))
  | _ => false

private theorem pow10Check_all :
    (List.range 256).all pow10Check = true := by
  decide

/-- `pow10` returns the exact power of ten for `min(scale, 18)`. -/
theorem pow10_spec (scale : U8) :
    pow10 scale ⦃ d =>
      d.val = (10 : ℤ) ^ (min scale.val 18) ∧
      (scale.val ≠ 0 → 10 ≤ d.val ∧ d.val ≤ 10 ^ 18 ∧ d.val % 2 = 0) ⦄ := by
  have hchk : pow10Check scale.val = true :=
    List.all_eq_true.mp pow10Check_all scale.val (List.mem_range.mpr scale.bv.isLt)
  unfold pow10Check at hchk
  have hscale : scale = UScalar.mk (BitVec.ofNat 8 scale.val) := by
    cases scale with
    | mk bv =>
      congr 1
      apply BitVec.eq_of_toNat_eq
      rw [BitVec.toNat_ofNat]
      exact (Nat.mod_eq_of_lt bv.isLt).symm
  cases he : pow10 (UScalar.mk (BitVec.ofNat 8 scale.val)) with
  | ok d =>
    rw [he] at hchk
    rw [hscale.symm ▸ he, WP.spec_ok]
    exact of_decide_eq_true hchk
  | _ =>
    rw [he] at hchk
    cases hchk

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
  · have hsv : scale.val = 0 := by scalar_tac
    simp only [WP.spec_ok, hsv, Nat.zero_min, Int.pow_zero]
    omega
  · have hne : scale.val ≠ 0 := by scalar_tac
    apply WP.spec_bind (pow10_spec scale)
    intro div hdiv
    rcases hdiv with ⟨hdiv_eq, hdiv_props⟩
    rcases hdiv_props hne with ⟨hdiv_lo, _, hdiv_even⟩
    apply WP.spec_bind
      (I128.div_spec (x := div) (y := 2#i128) (by scalar_tac) (by scalar_tac))
    intro half hhalf
    have h2 : (2#i128).val = 2 := by scalar_tac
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
    have hm_min : -170141183460469231731687303715884105728 ≤ mantissa.val := by scalar_tac
    have hm_max : mantissa.val ≤ 170141183460469231731687303715884105727 := by scalar_tac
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
    · have hge : half.val ≤ r.val := by scalar_tac
      apply WP.spec_mono (I128.add_spec (x := q) (y := 1#i128) (by scalar_tac) (by scalar_tac))
      intro z hz
      have h1v : (1#i128).val = 1 := by scalar_tac
      have hdiff : z.val * div.val - mantissa.val = div.val - r.val := by
        rw [hz, h1v, Int.add_mul, Int.one_mul, Int.mul_comm q.val div.val, ← hqr]
        omega
      omega
    · have hlt : r.val < half.val := by scalar_tac
      apply WP.spec_bind (HNeg.hNeg.step half (by scalar_tac))
      intro nh hnh
      split
      · have hlt2 : r.val < -half.val := by scalar_tac
        apply WP.spec_mono (I128.sub_spec (x := q) (y := 1#i128) (by scalar_tac) (by scalar_tac))
        intro z hz
        have h1v : (1#i128).val = 1 := by scalar_tac
        have hdiff : z.val * div.val - mantissa.val = -div.val - r.val := by
          rw [hz, h1v, Int.sub_mul, Int.one_mul, Int.mul_comm q.val div.val, ← hqr]
          omega
        omega
      · have hge2 : -half.val ≤ r.val := by scalar_tac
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
