import Proofs
import Lean

open Lean Elab Command

-- A breadth-first projection of references in the checked declaration types
-- and proof terms. Include standard-library nodes to show shared foundations.
set_option maxHeartbeats 0 in
run_cmd do
  let env ← getEnv
  let mut todo : Array Name := #[``kernels.round_scaled_error, ``kernels.rounding_error, ``kernels.add_units_exact]
  let mut seen : NameSet := {}
  let mut edges : Array (String × String) := #[]
  for _ in [:10] do
    let mut next : Array Name := #[]
    for n in todo do
      if seen.contains n then continue
      seen := seen.insert n
      if let some c := env.find? n then
        for dep in c.getUsedConstantsAsSet.toList do
          if n != dep then
            edges := edges.push (n.toString, dep.toString)
            if !seen.contains dep then next := next.push dep
    todo := next
  if edges.isEmpty then throwError "Empty proof graph"
  liftIO <| IO.FS.writeFile "graph.json" (toJson edges).compress
