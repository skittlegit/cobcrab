# Plan: migration with regulation checks

**State:** approved 2026-12-22. [STATUS.md](../STATUS.md) tracks H1 to H8;
work stops after H2 and after H5 for a decision to go on.

## Goal

One harness that guides an AI agent through moving a COBOL estate to Rust,
and can also check the programs against regulations the user supplies.
Without a regulation it is cobcrab as it is today. With one, it answers two
questions per program:

1. **Is it the same?** The port does what the COBOL did, byte for byte.
2. **Should it be?** Neither breaks a rule the user approved. Where one does,
   a person decides, and the change is made on purpose.

**Core rule:** Claude writes ports, rules and patches. It never decides that
any of them is right. Runs decide, or a person does.

## What a trial already showed

Before writing this plan, COBOL Archaeologist's rule checker was run on two
existing cobcrab ports, with throwaway scripts. Nothing in either repository
changed.

**The rule checker works on Rust.** Same inputs, three builds:

| Program | Runs | Port equals original | Original breaks the rule | Port breaks it | Patched COBOL breaks it |
| --- | ---: | ---: | ---: | ---: | ---: |
| CBTRN02C (credit limit) | 789 | 789 | 2 | 2 | 0 |
| CBACT04C (interest base) | 1,404 | 1,404 | 577 | 577 | 0 |

**cobcrab's held-out check has a blind spot, and rule inputs close it.** The
unfixed ports were compared with the *patched* COBOL, so they should differ:

| Program | cobcrab's held-out scenarios that differ | Violating rule inputs that differ | Other rule inputs that differ |
| --- | ---: | ---: | ---: |
| CBTRN02C | **0 of 57** | 2 of 2 | 0 of 20 |
| CBACT04C | **0 of 42** | 20 of 20 | 0 of 20 |

Those scenarios enter every paragraph and still cannot tell the defective
program from the fixed one. A port that silently fixed either defect would
pass them too. Only the held-out comparison was tried here.
[H2](tasks/H2.md) ran the whole gate: CBACT04C's goldens do catch its fix, and
nothing but the rule inputs catches CBTRN02C's.

So rule inputs belong in the gate even for a faithful port.

## What the research says

| Finding | Source | What the plan does |
| --- | --- | --- |
| Of 86 defective C-to-Rust translations accepted by their own checks, 81 were never compared on an input that exposes the defect | [Re-testing study](https://arxiv.org/abs/2611.23839) | Rule inputs join the gate (H2) |
| Coding agents pass 17% to 43% of legacy-code tasks. In 97% of failures the agent believed it had succeeded | [Legacy-Bench](https://factory.com/news/legacy-bench) | The agent cannot mark its own work done (H6) |
| Agents skip steps or swap stubs for TODO comments, so each agent step is paired with a fixed check | [ORBIT](https://arxiv.org/html/2604.12048) | Every step ends in a check run by the harness (H6) |
| Rules that need date arithmetic failed under all five harnesses when the model applied them itself | [Banking conduct study](https://arxiv.org/html/2611.06116) | Rules are executable; no model judges compliance |
| A fine-tuned 8B model's compliance code passed all its tests 55% of the time on the first try | [Compliance-to-Code](https://arxiv.org/html/2505.19804) | Two separate encodings, then a person (H4) |
| Five extraction runs on a 90-paragraph bank policy gave 34 to 36 rules each; 33 of 37 distinct rules appeared in all five | [Loan-policy study](https://arxiv.org/pdf/2610.20155) | Finding the checkable clauses is realistic. Stable is not the same as correct, so H4 measures both |
| Our own first two encodings of 20 RBI rules disagreed in 46 places, and nine changed the rulebook | COBOL Archaeologist, A3 | Disagreements go to a person and are never settled automatically |

**Others in this space.** Five open-source CardDemo migration projects were
read. Several compare with GnuCOBOL byte for byte.
[One](https://github.com/kirillzl/carddemo-cbtrn02c-cobol-to-java) keeps 11
known bugs by default, with a switch to fix each. None describes checking the
code against a regulation. [Anthropic's own COBOL
guidance](https://claude.com/blog/how-ai-helps-break-cost-barrier-cobol-modernization)
leaves regulatory requirements to the customer's engineers. This was a small
search, so it suggests an open gap but does not prove one. The AWS Transform
posts could not be read.

## How it works

### Per program

```
assess -> scaffold -> translate -> gate: same as the original?
                                     |
                         rule check (if a pack is loaded)
                          |                        |
                     no finding             proven finding
                          |                        |
                          |                 a person decides
                          |                  |           |
                          |                keep         fix
                          |                  |           |
                          |                  |    patch the COBOL, then
                          |                  |    gate against the patch
                          v                  v           v
                        ready        ready, finding    ready
                                       recorded
```

**The gate is never relaxed; its baseline moves.** An intended change is a
patch to the COBOL that passes COBOL Archaeologist's patch gate. The port must
then equal the patched COBOL byte for byte. Each change is small, reviewed and
tested, and the bank can ship it before the cutover.

### Per regulation

1. **Split** the document into clauses, each with its page and paragraph.
2. **Sort** them: checkable by running code, not checkable, or unsure. Each
   gets a reason.
3. **Encode twice,** in two offline sessions that cannot see each other. Every
   reasonable reading is kept.
4. **Compare** the two on boundary inputs. A person settles each disagreement.
5. **Approve.** A person signs off each rule. Unapproved rules give no proven
   findings.
6. **Bind** rules to program fields. Claude suggests; a person confirms.

The result is a **regulation pack**: a folder with the sources and their
hashes, clauses, rules by effective date, both encodings, the decisions and
the approvals.

### Where the code lives

- **cobcrab** is the harness and the only thing a user runs.
- **COBOL Archaeologist** stays the rule engine, installed as an optional
  package. No code is copied, and there is no third repository.

## Tasks

Estimates follow the similar COBOL Archaeologist tasks, which took 2 to 6
hours each. A task that passes 1.5 times its estimate stops and is reported.

| ID | Task | Done when | Est. |
| --- | --- | --- | --- |
| H1 | Rule check on ports | One command runs a binding on a port; the first trial table is reproduced by a test; signed fields and indexed files convert both ways | 3 h |
| H2 | Rule inputs in the gate, and intended changes | See "H2 gates" | 5 h |
| | **Stop point 1:** agree to go on | | |
| H3 | Regulation packs | The RBI rules load as a pack, and every committed Archaeologist result is unchanged | 5 h |
| H4 | From document to pack | See "H4 gates" | 10 h |
| H5 | A second regulator: US Regulation Z | See "H5 gates" | 5 h |
| | **Stop point 2:** is upload good enough to offer? | | |
| H6 | The guide | `next` gives each program's state, next step and brief. State comes from check results only, and a test shows an agent cannot advance by editing files. Works as MCP tools in Claude Code | 6 h |
| H7 | Does the harness help? | See "H7 design" | 6 h |
| H8 | One report per estate | Per program: same or not, rules checked, findings, decisions, what was not checked. Never says "compliant" | 3 h |

About 43 hours in all, 8 of them before stop point 1.

### H2 gates

- Both unfixed ports **fail** against the patched COBOL.
- Both ports, once updated, **pass** against it and have no proven finding.
- The updated ports **fail** against the original COBOL. A fix with no
  approved patch is therefore caught.
- All nine ready ports still pass, and the silent-fix benchmark still catches
  8 of 8.

### H4 gates

The pipeline gets the raw RBI PDFs, offline, without our rulebook. It is
scored against the 29 rules and 30 clause records we already have. The bars
are fixed before the run.

- **Clauses found:** at least 24 of the 30 are sorted as checkable.
- **Rules right:** at least 80% of the encoded rules agree with ours on every
  boundary input, before a person looks.
- **Errors flagged:** where a rule is wrong, the two encodings disagree in at
  least 80% of cases. This matters most: an error both encodings share reaches
  the person looking like agreement.
- **After review:** no rule is stricter than every reading of ours.

**Limit:** Claude also wrote our rulebook, so a match is not proof of
correctness. H5 covers that.

### H5 gates

Regulation Z's credit card sections hold computable rules:

- payments above the minimum go to the highest rate first (1026.53);
- first-year fees are at most 25% of the credit limit (1026.52(a));
- at most one over-limit fee per cycle (1026.56(j));
- a payment received within 21 days of the statement is not late
  (1026.5(b)(2)(ii)).

The regulator's official commentary includes **worked examples**, an answer
key Claude did not write. The encoding sessions do not see it.

- At least 5 rules are encoded, and every worked example that applies to them
  passes after review. Results before review are reported too.
- This tests rules only. CardDemo has no payment allocation, so H5 makes no
  claim about finding Regulation Z defects in COBOL.

### H7 design

Same model, same programs, two arms:

- **Plain:** the COBOL source, GnuCOBOL, cargo and the task.
- **Harness:** the guide, scaffold, brief and gate.

Both are scored by a gate neither has seen, with a new seed and rule inputs.
The main measure is **ports called done that are wrong**. Success rate and
cost come second.

- **Programs:** 61 of COBOL Archaeologist's 69 bound programs already load and
  build in cobcrab. Most have one or two paragraphs, so both arms may simply
  succeed. The 11 untranslated CICS programs are harder.
- **Pilot first:** 6 programs. If both arms get all 6 right, use harder
  programs before spending more. An exact paired test needs at least 6
  programs where the arms differ; COBOL Archaeologist's A10 failed a gate for
  lack of them.
- **Cost:** A10's sessions averaged $2.40, so 40 programs in two arms is
  roughly $190. Porting sessions may cost more; the pilot will tell. The full
  run needs approval.

## Risks

| Risk | Answer |
| --- | --- |
| Both encodings make the same mistake | Measured in H4, tested on outside examples in H5; a person approves every rule |
| Approval becomes a rubber stamp | The person sees the clause beside worked examples and the disagreements, not code. In one study only 2 of 7 reviewers who would have certified the code noticed a planted bug in it ([Catala](https://arxiv.org/pdf/2103.03198)) |
| "No finding" is read as "compliant" | The report lists the rules checked and the clauses not checked |
| Binding rules to fields does not scale | It is manual today. H8 reports unbound programs with a reason; H4 records the time each binding takes |
| Packs contain code | Rules run offline in WSL with no access to the estate. A pack from someone else is untrusted until reviewed |
| An uploaded document is confidential | Encoding sends its text to Claude. The command says so and asks first |
| GnuCOBOL differs from z/OS | Same limit as today, stated in every report |

## Not in this plan

- Automatic approval of rules or fixes.
- A website for uploads. "Upload" is a command that takes a PDF or text file.
- IMS and MQ programs. They came later, as models: Db2 with X9, MQ and IMS with
  X17 to X20.
- Target languages other than Rust.
- Any model other than Claude.
