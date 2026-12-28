# cobcrab

A framework for moving a COBOL estate to Rust when AI agents do the
translating.

Companies will use AI to translate COBOL whatever anyone builds. The hard
parts are deciding what is worth translating, knowing whether Rust is
actually better for *their* code, and proving that what the agent wrote
behaves like the original, down to the last digit, sign and byte. Pointed at
a codebase, cobcrab is built to:

1. **Assess** it: what can be cut (dead programs, paragraphs, copybooks,
   fields), how each program can be converted, and what is missing first.
2. **Pilot** a small, representative part: port it, verify it, and measure
   whether Rust beats the existing build.
3. **Scaffold** each program for an agent: record types, exact COBOL
   arithmetic, stubs carrying the COBOL source, recorded fixtures, a brief.
4. **Gate** the agent's output mechanically against the original under
   GnuCOBOL: differential tests, shadow runs on real data, coverage, speed.
5. **Report** per program: ready, blocked (and why), or cut.

Steps 1 to 5 exist today; [STATUS.md](STATUS.md) tracks what is next.

## `assess`

`python -m cobcrab.assess --root <estate>` reads the estate's COBOL
programs, copybooks, JCL, procs, IDCAMS control statements and CICS CSD. It
then writes a report:
- what can be cut;
- how each program converts (scaffold, blocked, cut), and why;
- what is needed first, split into framework work and work for the estate
  owner;
- the translation hazards;
- the data each job loads, checked against its copybook;
- a ranked list of pilot candidates.

For every program cobc can compile, "unused" comes from cobc's own
cross-reference, and the scanner is checked against it.
[docs/assess/carddemo.md](docs/assess/carddemo.md) is the report on AWS
CardDemo. [docs/tasks/R3.md](docs/tasks/R3.md) summarises what it found.

## The pilot: CBACT04C

`rust/cbact04c` is CardDemo's interest calculator ported paragraph by
paragraph. It does exactly what the GnuCOBOL build of the original does,
defects included. `python -m cobcrab.pilot check` runs both on CardDemo's
data, 10 scenarios that each reach one path (missing records, missing
files, overflow, EBCDIC collation) and 1,000 random estates. It compares
stdout, exit code and both output files byte for byte: 1,011 of 1,011
equal.

The check is sensitive. Rounding the interest, padding a description with
spaces or "fixing" the program's defect each changes most scenarios. The
defect is that the last account in the file is never updated, because the
branch meant to do it (CBACT04C.cbl:219) cannot run.
[docs/tasks/R4.md](docs/tasks/R4.md) has the findings and limits.

`python -m cobcrab.measure` then asks whether the port is any better. It
runs both builds on estates up to 10,000× CardDemo's size, with outputs
required to be byte-equal. R5 found a draw on CPU time and 100× the
memory at scale, because the indexed files lived in memory.
[docs/tasks/R5.md](docs/tasks/R5.md) has those numbers and the two
performance bugs measuring found. X6 moved the records to disk, with only
a key index in memory. At 10,000× CardDemo's size the port now runs at
1.69× GnuCOBOL's speed and peaks at 57 MiB (GnuCOBOL: 7 MiB, R5: 710). It
starts faster on small jobs and ships as one 0.8 MiB binary. The baseline
is GnuCOBOL on x86, not z/OS. [docs/tasks/X6.md](docs/tasks/X6.md) has the
numbers.

## `scaffold`

`python -m cobcrab.scaffold new <estate> <PROGRAM> --out <dir>` writes a
Rust crate for one batch program, for an agent to fill in:
- typed records for everything it declares, starting from the bytes the
  GnuCOBOL build starts them with (probed under cobc, not computed);
- its files with their keys;
- one `todo!()` method per paragraph, carrying the COBOL source and lines;
- a type per unit class (`units.rs`);
- a brief with the rules, blockers and hazards.

The unit classes come from `cobcrab.units`. Items the estate's programs
move, add, subtract or compare together share a class; a product of two
items is a new one. Each class becomes a type, so a port that adds an
account number to a balance, or checks a limit against the wrong limit,
does not compile. In CardDemo, money is one class of 39 items across 11
programs, and the cash credit limit is a class of its own. Of five such
mix-ups planted in CBTRN02C, the types reject all five, and the goldens
miss one: [docs/tasks/X2.md](docs/tasks/X2.md).

`... goldens ...` runs scenarios through the GnuCOBOL build of the original
and records stdout, exit code and every output file. The crate's tests
replay them against the port, byte for byte. The scenarios start from the
record layouts; then cobc's statement trace guides more, built the way
the program builds its keys, until they take every path the explorer can
find. `COVERAGE.md` in the crate says which paragraphs and statements
of the original they run.

On CardDemo, all 13 batch programs scaffold and build, and the 9 that run
under cobc have goldens. Two of those call assembler routines; the oracle
runs COBOL models of them (`routines/`), and each logs its calls so a port
must make the same ones. The other 4 have their reasons in their briefs;
for three of them cobc rejects the original. The hand-written CBACT04C
port passes the generic goldens, and an untranslated scaffold fails them.
[docs/tasks/R6.md](docs/tasks/R6.md) has the details.

## `gate`

`python -m cobcrab.gate check <estate> <PROGRAM> --crate <dir>` decides
whether a port is ready, with no reviewer in the loop:
- it builds, and is rustfmt- and clippy-clean;
- its goldens pass;
- it equals the GnuCOBOL build on scenarios it has never seen;
- it equals the GnuCOBOL build on the estate's own data, found through the
  JCL;
- those scenarios enter every reachable paragraph of the original;
- its CPU time and memory stay within budget.

For an online program it also equals the GnuCOBOL build on sessions that a
second reader wrote: another Claude session that reads the COBOL and never sees
the port (`python -m cobcrab.tester run <PROGRAM> --send`, a paid session). That is
what found a mistake the gate and its author had missed in 19 ports
([docs/tasks/X12.md](docs/tasks/X12.md)), and mistakes on malformed data in five more
([docs/tasks/X13.md](docs/tasks/X13.md), [X14](docs/tasks/X14.md)).

`python -m cobcrab.report <estate>` writes the estate's report: whether each
port is the same as its original, the regulation rule checked on it, what was
found, what a person decided, and what nobody checked.
[docs/gate/carddemo.md](docs/gate/carddemo.md) is CardDemo's.

The CBACT04C port passes every check. A copy with one plausible mistake (the
defect R4 found, quietly "fixed") fails on the held-out scenarios. The
scenarios R6 generated from layouts alone miss that mistake, and so does
CardDemo's own data. [docs/tasks/R7.md](docs/tasks/R7.md) has the details.

The second port, CBTRN02C (`rust/cbtrn02c`), was written on its scaffold
with no generated file edited, and passes every check too. Writing it found
five gaps in the framework, each fixed there. One: goldens could not tell
`<` from `<=`, so the explorer now puts every comparison on input data on
its boundary. Another: a MOVE of bytes that are not digits, which cobc
copies and the port refused. [docs/tasks/R8.md](docs/tasks/R8.md) has the
details.

Then the estate run (R9) ported every CardDemo batch program the oracle
can run: 8 programs are ready, and none is left to translate. Each of the
other 35 says why it cannot be ported, for example CBSTM03A, which walks
z/OS control blocks from address 0. Seven more framework gaps were fixed
on the way:
- numeric-edited MOVEs;
- variable-length records;
- assembler routine models;
- SYSIN;
- the alphanumeric-to-numeric MOVE;
- INITIALIZE under `-fsign=EBCDIC`;
- vague blocker reasons.

[docs/tasks/R9.md](docs/tasks/R9.md) has the details.

Does the gate notice a translator that quietly "fixes" the original?
`python -m cobcrab.bench carddemo` plants ten such fixes, each at a known
defect, and runs the full gate on each. It catches all ten: the goldens
catch nine, the held-out scenarios seven and CardDemo's own data only two.
One is caught by the regulation rule's inputs alone (next section).
[docs/bench/carddemo.md](docs/bench/carddemo.md) is the
report, [docs/tasks/X4.md](docs/tasks/X4.md) the details.

## The guide

`python -m cobcrab.guide next <estate> <PROGRAM>` says where a program stands
and what to do next. An agent can use the same guide as MCP tools (`status`,
`next`, `scaffold`, `test`, `check`):

```json
{"mcpServers": {"cobcrab": {
  "command": "wsl",
  "args": ["-d", "Ubuntu", "--", "bash", "/path/to/cobcrab/scripts/wsl.sh",
           "python", "-m", "cobcrab.guide", "serve", "carddemo", "--ports", "/path/to/ports"]
}}}
```

No status is stored: a program is ready only when this process has run the
gate on the port exactly as it is. The gate brings its own goldens and new
runs of the original, so editing a test or a report in the folder changes
nothing. No tool records a person's decision.
[docs/tasks/H6.md](docs/tasks/H6.md) has the details and the limits.

## Regulation rules

A faithful port keeps the original's defects, including those that break a
regulation. With [COBOL Archaeologist](https://github.com/skittlegit/cobol)
checked out next to this repository, the gate also runs a port on the inputs
at the boundaries of the rule bound to its program. On CardDemo that is two
programs, and the original breaks its rule in both: CBTRN02C can post a
transaction over the credit limit, and CBACT04C charges interest on amounts
already paid. The gate marks each *decide*.

If the decision is to fix, `cobcrab.changes` records the change and who
approved it. The baseline becomes the patched COBOL, which the port must
equal byte for byte. The same fix without a record fails the gate. A
defect that breaks no rule can be fixed the same way
([X15](docs/tasks/X15.md)). Fixes for 14 more programs are approved, 13 of them
for such defects ([X16](docs/tasks/X16.md)). Ten more programs have approved fixes since,
and one of the 14 a second fix ([X21](docs/tasks/X21.md)). The smaller
bugs have approved fixes too, in 32 programs, 11 of which had one already
([X22](docs/tasks/X22.md)).
[docs/tasks/H2.md](docs/tasks/H2.md) has the details,
[docs/plan.md](docs/plan.md) what comes next. "No finding" means the rules
checked were kept; it does not mean compliant.

### Add a regulation

`python -m cobcrab.regulations` turns a regulation into a pack of rules:

```bash
python -m cobcrab.regulations new my-pack policy.pdf --title "Card policy" --effective 2026-01-01
python -m cobcrab.regulations sort my-pack --send      # which clauses a run can check
python -m cobcrab.regulations draft my-pack --send     # each rule's inputs and outputs
python -m cobcrab.regulations encode my-pack --send    # every rule, written twice
python -m cobcrab.regulations review my-pack           # the page to decide from
python -m cobcrab.regulations approve my-pack RULE --by "Your name"
```

`--send` sends the document's text to Claude; without it nothing leaves the
machine. **The result is a draft.** Against US Regulation Z's own worked examples,
105 of 110 cases were right before review, and both versions of a rule made the
same five mistakes. Until a person who knows the regulation approves a rule, it
proves nothing. Results: [H4](docs/tasks/H4.md), [H5](docs/tasks/H5.md).

## Online programs: the CICS model

cobc cannot compile EXEC CICS, so `cobcrab.cics` translates each command
into a CALL to a small Rust model of CICS (`rust/cobol-cics`) and keeps
every line where it was. The same model is linked into the cobc build of
the original and used by the port as a crate. It is not CICS. It covers
program control, BMS maps, file control on KSDS images, and the
assignment and time services CardDemo uses. Every command, with what it
got back, goes to a log. The original and the port must produce the same
log, command by command, and leave the files the same.

`cobcrab.online` generates terminal sessions: files, a start, keys pressed
and fields typed. It keeps the ones that reach new code under
`cobc -ftraceall`. `scaffold` and `gate` take online programs the same
way as batch ones.

All 17 of CardDemo's programs that use CICS and nothing else compile under
the model, are ported on their scaffolds and pass the gate: sign-on, menus,
account view and update, bill payment, report request, and the card,
transaction and user screens. So is the date subprogram they share. Each port:
- gives the same commands, DISPLAY output and files as the original on its
  recorded sessions, and on 18 to 372 held-out ones;
- is checked in every paragraph control can reach;
- takes 28 to 70% of the cobc build's CPU time, with the same model linked
  into both.

A port keeps the original's defects. The card update wipes the card's CVV each
time it saves (an approved fix is kept beside the port,
[X15](docs/tasks/X15.md)), and the bill payment goes through even when the card is not
found. The account update moves the account's group id into its zip code and
wipes the group id. The harmful ones have approved fixes, kept the same way
([X16](docs/tasks/X16.md)). [X7](docs/tasks/X7.md) and
[X8](docs/tasks/X8.md) list them all, and [X1](docs/tasks/X1.md) says what the model leaves out. The date
service CEEDAYS, which GnuCOBOL does not have, is modelled from IBM's
documentation and was not checked against a mainframe.

## Programs with Db2 tables

cobc cannot compile EXEC SQL either. `cobcrab.sql` does what Db2's
precompiler does, for a small Rust model of Db2 (`rust/cobol-sql`): each
statement becomes a CALL on the same source lines, and the port runs the same
statement on the same model. The tables come from the estate's `CREATE TABLE`
members. Now and then a session has a table locked or stopped, or Db2 down.

Four of CardDemo's programs are ported this way and pass the gate: the
transaction type list and update screens, the batch job that loads transaction
types, and the fraud flag of an authorization. The model covers the SQL those
four use, and a program with other SQL is reported
as blocked. **It is written from IBM's documentation and was never compared
with Db2**: a green gate says the port does what the original does on the
model, not that the model is right. [X9](docs/tasks/X9.md) lists its choices,
and the defects found in the originals.

## Programs with MQ and IMS

The same again for MQ's calls (`rust/cobol-cics/src/mq.rs`) and for DL/I
(`rust/cobol-ims`), in batch and under CICS. `cobcrab.ims` reads the database
and the program's view of it from the estate's DBDs and PSBs. The nine CardDemo
programs that use them are ported and pass the gate: two that answer requests
from a queue ([X17](docs/tasks/X17.md)), four batch jobs on the IMS database of
pending authorizations ([X18](docs/tasks/X18.md)), its two screens
([X19](docs/tasks/X19.md)), and the authorization itself, on CICS, MQ and IMS
together ([X20](docs/tasks/X20.md)). **Both models are written from IBM's
documentation and were never compared with MQ or IMS.**

The originals have serious defects, which the ports keep. The job that purges
expired authorizations never ends once it takes a checkpoint, if IMS does what
its manuals say, and an unknown card can be approved on another account.

With these, 39 of CardDemo's 44 programs are ready. One is cut, and four do not
run under GnuCOBOL.

## A second estate: IBM's CBSA

All of the above was built on one estate. [X10](docs/tasks/X10.md) points
cobcrab at one it had never seen, IBM's CICS Banking Sample Application, and
records what broke: the first command crashed, and 19 of the 29 programs were
blocked. After the framework work all 29 are ported on their scaffolds and pass
the gate ([report](docs/gate/cbsa.md), [assessment](docs/assess/cbsa.md)): 13
back-end programs that LINK to each other and use Db2 and VSAM, and with
[X11](docs/tasks/X11.md) the nine screens, the customer creation with the
credit agencies it asks as child tasks, and the batch loader.

The gate caught one wrong port that passed all its goldens: a money transfer
that credited another account when the number was not digits. In the originals
it found, among others, that deleting a customer leaves behind the accounts it
could not delete, and still reports success, and that leaving the new customer
screen after a PA key ends in an abend.

## `cobol-decimal`

A Rust crate for COBOL numeric fields (DISPLAY, COMP-3, COMP) whose MOVE and
COMPUTE match GnuCOBOL 3.2.0 (`-std=ibm`) exactly. It was tested on 44,000
recorded cases: display form, storage bytes and size errors. A MOVE between
DISPLAY items also matches on bytes that are not digits (`move_display`,
2,000 more cases). So do MOVEs into numeric-edited items (`move_edited`,
2,000 cases) and MOVEs of text into numeric items (`move_alphanumeric`,
1,000 cases).

```rust
use cobol_decimal::{compute, Expr, Field, Pic, Store, Usage};

let rate = Field::with_value(Pic::new(2, 3, false, Usage::Display), "0.747")?;
let qty = Field::with_value(Pic::new(1, 0, true, Usage::Comp), "-9")?;
let base = Field::with_value(Pic::new(3, 0, true, Usage::Comp), "6")?;
let mut total = Field::new(Pic::new(6, 4, false, Usage::Comp));

// COMPUTE TOTAL = BASE * (RATE * QTY)
let expr = Expr::field(&base).mul(Expr::field(&rate).mul(Expr::field(&qty)));
compute(&mut total, &expr, Store::TRUNCATE).unwrap();
assert_eq!(total.to_string(), "40.3200"); // not 40.3380: see docs/tasks/R1.md
```

A naive exact-decimal implementation disagrees with GnuCOBOL on about 10% of
random COMPUTEs. [docs/tasks/R1.md](docs/tasks/R1.md) lists why.

## `cobol-record` and the record generator

`python -m cobcrab.records` turns copybooks into Rust record types: typed
getters, MOVE-semantics setters, REDEFINES views and EBCDIC conversion that
leaves binary and packed bytes alone. On all 22 CardDemo data files, the
generated types read 26,465 of 26,468 items exactly as cobc does. The 3
exceptions are LOW-VALUES in numeric fields, which cobc reads as zero and
the types reject. Plain `cobc -std=ibm` itself misreads that data's sign
convention unless compiled with `-fsign=EBCDIC`.
[docs/tasks/R2.md](docs/tasks/R2.md) has the details.

## The demo page

`python -m cobcrab.web` builds `cobol-decimal` to WebAssembly and writes
`web/index.html`: a form that asks the module what GnuCOBOL stores for a
value, what a MOVE leaves and what a numeric-edited picture prints, and the
CardDemo assessment, cutover and silent-fix reports. Serve it with
`python -m http.server -d web`. The tests replay all 4,070 recorded cobc
MOVE and editing cases through the compiled module, not just the native
crate. [docs/tasks/X5.md](docs/tasks/X5.md) has the details.

## Layout and commands

See [CLAUDE.md](CLAUDE.md) for the layout and commands, and
[STATUS.md](STATUS.md) for the plan.

## Licence

MIT, but for the ports. AWS CardDemo (Apache-2.0) and IBM's CBSA (EPL-2.0) are
fetched at pinned commits, never vendored. The ports of CardDemo in `rust/` (the crates named after a CardDemo program) and the
routine models in `routines/` are translations of CardDemo code, so they
are derivative works under Apache-2.0. The ports' `LICENSE` and `NOTICE`
come from CardDemo. A scaffold generated from CardDemo gets the same. In the
same way the crates named after a CBSA program, and `rust/cbsa`, which they
share, are under the EPL-2.0.
