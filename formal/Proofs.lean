import Kernels
open Aeneas Aeneas.Std Result
set_option maxHeartbeats 1500000

namespace kernels

/-- The accumulated units are exact or the mathematical sum is out of range. -/
theorem add_units_exact (a b : I128) :
    add_units a b ⦃ out =>
      match out with
      | some z => z.val = a.val + b.val
      | none => ¬ (I128.min ≤ a.val + b.val ∧ a.val + b.val ≤ I128.max) ⦄ := by
  unfold add_units
  have h := I128.checked_add_bv_spec a b
  unfold I128.checked_add
  cases he : core.num.checked_add_IScalar a b <;> rw [he] at h
  · exact h
  · exact h.2.2.1

/-- At a tie XPath selects the greater integer on both sides of zero. -/
theorem rounding_error (q r half : I128)
    (hq₁ : I128.min < q.val) (hq₂ : q.val < I128.max)
    (hh : 0 < half.val)
    (lo : -(2 * half.val) < r.val) (hi : r.val < 2 * half.val) :
    round_parts q r half ⦃ z =>
      -half.val < (z.val - q.val) * (2 * half.val) - r.val ∧
      (z.val - q.val) * (2 * half.val) - r.val ≤ half.val ⦄ := by
  unfold round_parts
  step* <;> first | scalar_tac | (simp_all <;> scalar_tac)
end kernels
