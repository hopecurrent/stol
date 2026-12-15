# 0050 — Nothing counts what is written twice

Date: 2026-12-14. Decided by the owner. Supersedes point 6 of decision
0035.

`./check` counted the code written twice with jscpd, a tool pinned for
that alone, and failed above a number kept in `quality/duplicates.md`.
Most of what it counted was short and harmless: a trait method's signature
repeated by each implementation, as Rust requires, raised the number
(finding 127). It did not see the same logic written in another shape,
which is how the host came to be written twice.

`scripts/duplicates`, `quality/duplicates.md`, the step in `./check` and
jscpd are removed. The host stays written once because it is one crate,
and every place passes one contract (decision 0035, points 1 and 5). A
person who reads two copies of one thing makes them one.

The org spec asks for a clone detector in every lint script
(`style-clone-detector`, `design-no-duplicate-code`). stol departs from
its tool, for the reasons above, and keeps its aim.
