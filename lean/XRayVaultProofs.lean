import Std.Tactic

namespace XRayVault

abbrev Address := Nat
abbrev NoteId := Nat
abbrev Scalar := Nat

/-- Interface to the additive commitment group. `commit a r` represents aG + rH.
    The host algebra is a parameter, not a theorem about BN254 in this model. -/
structure CommitmentGroup (Point : Type) where
  add : Point → Point → Point
  commit : Nat → Scalar → Point
  hom : ∀ a b r q, add (commit a r) (commit b q) = commit (a + b) (r + q)

/-- Validated openings are assumed amount-binding over the modeled integer range.
    This is an explicit premise, not a property established by the Testnet contract. -/
def AmountBinding {Point} (g : CommitmentGroup Point) (a b : Nat) (r q : Scalar) : Prop :=
  g.commit a r = g.commit b q → a = b

theorem homomorphic_spend_conservation {Point} (g : CommitmentGroup Point)
    {spendAmt changeAmt inAmt : Nat} {rs rc ri : Scalar}
    (bind : AmountBinding g (spendAmt + changeAmt) inAmt (rs + rc) ri)
    (eq : g.add (g.commit spendAmt rs) (g.commit changeAmt rc) = g.commit inAmt ri) :
    spendAmt + changeAmt = inAmt :=
  bind ((g.hom spendAmt changeAmt rs rc).symm.trans eq)

theorem inflation_impossible {Point} (g : CommitmentGroup Point)
    {spendAmt changeAmt inAmt : Nat} {rs rc ri : Scalar}
    (bind : AmountBinding g (spendAmt + changeAmt) inAmt (rs + rc) ri)
    (inflated : inAmt < spendAmt + changeAmt) :
    g.add (g.commit spendAmt rs) (g.commit changeAmt rc) ≠ g.commit inAmt ri := by
  intro eq
  exact (Nat.ne_of_lt inflated) (homomorphic_spend_conservation g bind eq).symm

structure Note (Point : Type) where
  id : NoteId
  owner : Address
  commitment : Point
  tag : Scalar
  auditor : Option Address
  spent : Bool
  createdLedger : Nat

structure Vault (Point : Type) where
  initialized : Bool
  notes : NoteId → Option (Note Point)
  used : Scalar → Bool
  count : Nat
  ops : Nat

inductive Error where
  | alreadyInitialized | notInitialized | invalidAmount | pointNotOnCurve | noteNotFound
  | noteAlreadySpent | notNoteOwner | nullifierAlreadyUsed | balanceConservationFailed
  | commitmentMismatch
  deriving DecidableEq

abbrev Transition (Point : Type) := Except Error Unit × Vault Point

def reject (s : Vault Point) (e : Error) : Transition Point := (.error e, s)
def accept (s : Vault Point) : Transition Point := (.ok (), s)
def put (notes : NoteId → Option (Note Point)) (n : Note Point) : NoteId → Option (Note Point) :=
  fun id => if id = n.id then some n else notes id

/-- Host auth, token transfers, serialization and finite-size arithmetic are outside the model.
    Calls here have already passed host authentication; a failed host call rolls back. -/
def initializeVault (s : Vault Point) (onCurve : Bool) : Transition Point :=
  if s.initialized then reject s .alreadyInitialized
  else if !onCurve then reject s .pointNotOnCurve
  else accept { s with initialized := true, count := 0, ops := 0 }

def deposit (g : CommitmentGroup Point) (tag : Scalar → Scalar → Scalar) (s : Vault Point)
    (caller : Address) (amount : Int) (r secret ledger : Nat) : Transition Point :=
  if amount ≤ 0 then reject s .invalidAmount
  else if !s.initialized then reject s .notInitialized
  else
    let id := s.count + 1
    let n := Note.mk id caller (g.commit amount.toNat r) (tag amount.toNat secret) none false ledger
    accept { s with notes := put s.notes n, count := id, ops := s.ops + 1 }

structure Spend (Point : Type) where
  caller : Address
  id : NoteId
  payment : Point
  change : Point
  nf : Scalar
  recipient : Address
  seed : Scalar
  ledger : Nat
  onCurve : Bool

def spend [DecidableEq Point] (g : CommitmentGroup Point) (tag : Scalar → Scalar → Scalar)
    (s : Vault Point) (x : Spend Point) : Transition Point :=
  if s.used x.nf then reject s .nullifierAlreadyUsed
  else match s.notes x.id with
  | none => reject s .noteNotFound
  | some n =>
    if n.spent then reject s .noteAlreadySpent
    else if n.owner ≠ x.caller then reject s .notNoteOwner
    else if !x.onCurve then reject s .pointNotOnCurve
    else if g.add x.payment x.change ≠ n.commitment then reject s .balanceConservationFailed
    else if !s.initialized then reject s .notInitialized
    else
      let paymentId := s.count + 1
      let changeId := s.count + 2
      let paymentTag := tag x.nf x.seed
      let payment := Note.mk paymentId x.recipient x.payment paymentTag n.auditor false x.ledger
      let change := Note.mk changeId x.caller x.change (tag paymentTag changeId) n.auditor false x.ledger
      accept { s with
        notes := put (put (put s.notes { n with id := x.id, spent := true }) payment) change
        used := fun k => if k = x.nf then true else s.used k
        count := changeId
        ops := s.ops + 1 }

def withdraw [DecidableEq Point] (g : CommitmentGroup Point) (s : Vault Point)
    (caller : Address) (id : NoteId) (amount : Int) (r : Scalar) : Transition Point :=
  if amount ≤ 0 then reject s .invalidAmount
  else match s.notes id with
  | none => reject s .noteNotFound
  | some n =>
    if n.spent then reject s .noteAlreadySpent
    else if n.owner ≠ caller then reject s .notNoteOwner
    else if !s.initialized then reject s .notInitialized
    else if g.commit amount.toNat r ≠ n.commitment then reject s .commitmentMismatch
    else accept { s with notes := put s.notes { n with id := id, spent := true }, ops := s.ops + 1 }

def grantAuditor (s : Vault Point) (caller : Address) (id : NoteId) (auditor : Address) : Transition Point :=
  match s.notes id with
  | none => reject s .noteNotFound
  | some n =>
    if n.owner ≠ caller then reject s .notNoteOwner
    else accept { s with notes := put s.notes { n with id := id, auditor := some auditor } }

variable {Point : Type} [DecidableEq Point]
variable {g : CommitmentGroup Point} {tag : Scalar → Scalar → Scalar}
variable {s : Vault Point} {x : Spend Point} {n : Note Point}

theorem nullifier_prevents_replay (used : s.used x.nf = true) :
    spend g tag s x = (.error .nullifierAlreadyUsed, s) := by
  simp [spend, used, reject]

theorem spent_note_immutable (fresh : s.used x.nf = false)
    (found : s.notes x.id = some n) (spent : n.spent = true) :
    spend g tag s x = (.error .noteAlreadySpent, s) := by
  simp [spend, fresh, found, spent, reject]

theorem owner_only_spend_and_auditor (found : s.notes x.id = some n)
    (nonowner : n.owner ≠ x.caller) (auditor : Address) :
    (spend g tag s x).1 ≠ .ok () ∧ grantAuditor s x.caller x.id auditor = (.error .notNoteOwner, s) := by
  cases hu : s.used x.nf <;> cases hs : n.spent <;>
    simp [spend, grantAuditor, hu, hs, found, nonowner, reject]

omit [DecidableEq Point] in
theorem note_count_strictly_increasing {caller amount r secret ledger}
    (accepted : (deposit g tag s caller amount r secret ledger).1 = .ok ()) :
    let next := (deposit g tag s caller amount r secret ledger).2
    next.count = s.count + 1 ∧ next.ops = s.ops + 1 ∧ s.count < next.count := by
  by_cases hp : amount ≤ 0
  · simp [deposit, hp, reject] at accepted
  · cases hi : s.initialized <;> simp [deposit, hp, hi, reject, accept] at accepted ⊢

set_option linter.unusedSectionVars false in
theorem audit_grant_preserves_commitment_and_spent {id caller auditor}
    (found : s.notes id = some n) (owns : n.owner = caller) (idMatches : n.id = id) :
    let next := (grantAuditor s caller id auditor).2
    next.notes id = some { n with auditor := some auditor } ∧ next.ops = s.ops ∧ next.used = s.used := by
  simp [grantAuditor, found, owns, idMatches, accept, put]

/-- The accepted branch records the replay key and accounts for two new notes. -/
theorem spend_records_nullifier_and_counters (accepted : (spend g tag s x).1 = .ok ()) :
    let next := (spend g tag s x).2
    next.used x.nf = true ∧ next.count = s.count + 2 ∧ next.ops = s.ops + 1 := by
  unfold spend at accepted ⊢
  split at accepted
  · simp [reject] at accepted
  · split at accepted
    · simp [reject] at accepted
    · rename_i _ note _
      split at accepted
      · simp [reject] at accepted
      · split at accepted
        · simp [reject] at accepted
        · split at accepted
          · simp [reject] at accepted
          · split at accepted
            · simp [reject] at accepted
            · split at accepted
              · simp [reject] at accepted
              · simp_all [accept]

#print axioms homomorphic_spend_conservation
#print axioms inflation_impossible
#print axioms nullifier_prevents_replay
#print axioms spent_note_immutable
#print axioms owner_only_spend_and_auditor
#print axioms note_count_strictly_increasing
#print axioms audit_grant_preserves_commitment_and_spent
#print axioms spend_records_nullifier_and_counters

end XRayVault
