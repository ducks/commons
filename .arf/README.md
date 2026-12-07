# Commons specification

These files are tracked on ordinary Commons feature branches and main.
There is no separate ARF branch or worktree. Do not run `arf init` here.

- [SPEC.md](SPEC.md): product, architecture, contracts and alpha acceptance.
- [NETWORK.md](NETWORK.md): node identity, remote participation and connection contract.
- [UX.md](UX.md): next participant milestone, ease-of-use priorities and qualification.
- [ROADMAP.md](ROADMAP.md): ordered implementation slices and dependencies.
- [specs/](specs/): one TOML ARF task per slice.
- [decisions/](decisions/): concise architectural decisions in ARF format.

The format follows ~/dev/arf: required `what` and `why`, optional `how`
and `backup`, with planning metadata under `context`. Task metadata
adds IDs, dependencies, status, acceptance criteria and validation steps.
These are Commons planning conventions, not additional claims about the
ARF library's schema.

The installed CLI can read this layout with `arf spec list` and
`arf spec show 001-identities`; it does not need initialization.
Avoid `arf record`: its current implementation commits inside .arf,
which is not the workflow used here.

Update tasks with the implementation: mark a slice complete only after
its acceptance checks pass, add evidence and commit references, then
merge its feature branch with --no-ff. Create the next branch from main.
Do not stack feature branches. Do not treat a written spec as implemented.
