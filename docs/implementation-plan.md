# diff-impact implementation plan

## 1. Goal

A small change to a shared utility can break an endpoint several files away, and the usual protection is a full CI run that can take 45 minutes or more. `diff-impact` reads a git diff and answers two questions:

1. Which production endpoints does this change affect?
2. Which tests must run to verify it?

For any change, both questions have one correct answer:

- **Affected endpoints (E):** every endpoint for which some request can execute changed code, or whose own contract changed.
- **Required tests (T):** every test whose execution reaches changed code.

The tool aims to output exactly E and T. Two rules govern how it gets there:

- **Nothing in E or T may be left out.** A missed test or endpoint is a bug, whatever its cause.
- **Everything extra is a precision defect.** It gets measured, traced to the edge that caused it, and removed by better analysis. It is never removed by guessing.

## 2. How the exact answer is reached

The engine works with two bounds and closes the gap between them.

| Bound | Contents | Source |
| --- | --- | --- |
| Upper | Everything that could reach the change | Static reference graph, widened wherever a name can't be resolved |
| Lower | Everything known to reach the change | Fully resolved static paths with no conditional doubt, and recorded test executions |

When the bounds meet, the result is exact and the report says so. When they don't, the tool selects the upper bound and names each unresolved reference responsible for the difference. The result is therefore safe on every run, and each unresolved reference is a specific thing to fix.

Three mechanisms narrow the upper bound:

1. **Resolution.** Scopes, imports, types and value flow turn uncertain references into resolved ones (section 5).
2. **Targeted widening.** Uncertainty about one name affects only the code that could be using it (section 5).
3. **Execution evidence.** Recorded test runs prove that a test does not touch the changed code (section 6).

## 3. Design decisions

| Topic | Decision |
| --- | --- |
| Implementation | Rust, tree-sitter, petgraph, SQLite, git2, clap |
| Language order | Python, then TypeScript/JavaScript, then Go |
| Default mode | `safe`: output the upper bound. `--mode precise` outputs resolved paths only, for quick local feedback, and is labelled as unsafe for CI |
| Frameworks | Data-driven rules, extensible by users, covering as many frameworks as possible |
| Change unit | Symbols compared by fingerprint between base and head, which handles deletions, moved code and formatting-only edits. Diff hunks supply line numbers |
| Graph | All references, with calls as one edge type, because callbacks, base classes, constants and decorators also carry impact |
| Cache | Per-file facts keyed by content hash. The graph is relinked in memory on each run, because one added file can change how names resolve elsewhere |

Analysis speed comes from the Rust core and is the same for every target language. Python comes first because its import system is compact, pytest accepts exact test IDs, and per-test execution can be recorded precisely, so exactness can be proven early. TypeScript follows, with its larger module-resolution surface. Go is third: its static types make resolution easier, and `go test` already caches results for unchanged packages [1].

## 4. Architecture

```text
git revisions ─► snapshots (base, head) ─► per-file facts ─► link ─► graph (base, head)
                                              ▲    │                       │
                                              └ SQLite cache               │
base facts + head facts ─► changed symbols ─► seeds ─► reverse traversal ◄─┘
                                                             │
                            execution evidence ─► bounds ────┤
                                                             ▼
                              endpoints, tests, call sites, verdict ─► report
```

1. **Snapshot.** Read a revision's file list and blobs directly from git, with no checkout. The working tree is a third snapshot type.
2. **Facts.** Parse each file into a language-neutral record. The record depends on that file alone, so this step runs in parallel and caches by content hash.
3. **Link.** Resolve imports and names across files to build the graph.
4. **Change detection.** Compare base and head facts for touched files.
5. **Traverse.** Walk backward from the seeds. Deleted and renamed symbols are walked in the base graph, everything else in the head graph. Tests are mapped to those that exist in head. Deleted endpoints are reported as removed.
6. **Bounds.** Apply execution evidence and compute what is proven and what is still open.
7. **Report.**

### Core types

```rust
struct FileFacts { module: ModuleId, symbols: Vec<Symbol>, imports: Vec<Import>, exports: Vec<Export>,
                   refs: Vec<Ref>, calls: Vec<CallFact>, parse_errors: Vec<Span> }
struct Symbol    { qualname: String, kind: SymbolKind, span: Span, parent: Option<SymbolIdx>,
                   exported: bool, signature: Option<Signature>, decorators: Vec<DecoratorFact>,
                   bases: Vec<NamePath>, sig_hash: Hash, body_hash: Hash }
enum EdgeKind    { Calls, References, Inherits, Contains, ModuleInit, TypeOnly, Registers,
                   Injects, Fixture, HttpCall, Manual }
enum Certainty   { Resolved, Widened { cause: RefId } }
```

Every module also gets a `<module>` symbol for its top-level code, because importing the module runs that code. Every widened edge records the reference that caused it, which is how the report explains an inexact result.

### Repository layout

One crate with a library and a binary, installable with `cargo install --path .`.

```text
src/main.rs, lib.rs, cli.rs, config.rs
src/vcs/         snapshots, merge base, diff, renames
src/facts/       shared types and fingerprints
src/lang/        LanguageAdapter trait; python/, typescript/
src/link/        module resolution, scopes, class hierarchy, value flow
src/graph/       build, traverse, path reconstruction
src/change/      symbol diff, signature rules, call-site check
src/evidence/    execution records, validity checks, bounds
src/frameworks/  rule engine; rules/*.toml
src/testing/     pytest, jest, vitest: discovery and arguments
src/cache/       SQLite schema and access
src/report/      text, json, mermaid, markdown
tests/it/        integration tests, built as one binary
tests/fixtures/  sample code and small repos with expected results
docs/spikes/     results of technical spikes
validation/      fault-injection harness and pinned test corpus
```

### Dependencies

Versions as of 2026-12-29. The minimum supported Rust version is 1.95, set by `oxc_resolver`.

| Crate | Version | Note |
| --- | --- | --- |
| `tree-sitter` | 0.27.3 | Accepts grammar ABI 13 to 15 |
| `tree-sitter-python`, `tree-sitter-javascript` | 0.25.0 | |
| `tree-sitter-typescript` | 0.23.2 | Last released November 2024. Known gaps are listed in `docs/spikes/m0-typescript-syntax.md` |
| `oxc_resolver` | 11.25.1 | tsconfig paths, `exports`, project references. Its `FileSystem` trait allows reading from a git snapshot [2] |
| `petgraph` | 0.8.3 | |
| `rusqlite` | 0.44.0 | `bundled`, so there is no system SQLite dependency |
| `git2` | 0.22.0 | Default features only; no network or OpenSSL |
| `clap`, `rayon`, `ignore`, `serde`, `serde_json`, `toml`, `anyhow`, `blake3`, `tempfile` | current | |

## 5. Static analysis

### Seeds

| Change | Seeds |
| --- | --- |
| Comment or formatting only | None. Docstrings count as a change, because programs can read them |
| Function body or signature | The function |
| Method | The method |
| Method added or removed | The method, plus any inherited method it starts or stops overriding |
| Class header, field or base | The class and its subclasses |
| Top-level constant | The constant |
| Import line | Symbols that use the imported name. If none do, `<module>` |
| Other top-level code | `<module>` |
| Deleted or renamed symbol | The old symbol, in the base graph |
| File with a parse error | The whole file |
| Test added or edited | That test |

### Resolution

References are resolved in this order, stopping at the first that succeeds:

1. Lexical scope, imports, aliases and re-exports.
2. `self`, `cls`, `this` and `super`, through the class hierarchy.
3. Declared types on parameters, fields, variables and return values.
4. Value flow: constructor calls, assignments, returned values and arguments, followed across functions until nothing changes.

### Targeted widening

Functions are tracked through every reference to their name. Methods need more care, because `x.save()` may not reveal what `x` is.

A method `C.save` is tracked exactly when every call that could name it is resolved. Otherwise a test or endpoint is included only if it reaches **both**:

- a reference to `C` or one of its subclasses, since some code must have obtained the object, and
- an unresolved call named `save`, or a construct that can call any method.

These constructs count as able to call any method:

- `getattr` and computed property access with a non-literal name
- passing the object to third-party code
- methods the language calls implicitly, such as `__eq__` and `__enter__`
- methods that override a third-party base class

Two module-level cases also widen:

- A module passed as a value, or read with a non-literal name, makes that code depend on the whole module.
- A dynamic import depends on every module under its literal prefix. With no literal prefix, any module may be loaded, so the code containing it depends on all of them. A manual edge in the config narrows this.

### Verdicts

Every run returns `selected`, `none` or `run_all`, with reasons, and states whether the result is exact. These changes produce `run_all`:

- lockfiles, dependency manifests, and test-runner or compiler configuration
- files the tool can't interpret (SQL, YAML, templates), unless a string literal in the code names their path, which creates an edge
- internal failures such as an unreadable cache or an exceeded budget

Documentation and license files are ignored. Both lists are configurable.

An empty selection is always reported as `none`. It is never emitted as an empty argument list, which most test runners read as "run everything".

### Tests that go through HTTP

A test that imports `app` can reach every route. When all of its client calls use literal URLs, such as `client.post("/api/v1/checkout")`, the test is linked to the matching endpoints, plus app startup and middleware. If any URL can't be determined, the test stays linked to the whole app.

## 6. Execution evidence

Static analysis can show that a path exists. It can't always show whether a test takes it, for example when the call sits behind a condition. A recorded execution settles that.

`diff-impact trace -- <test command>` runs the suite once and stores, for each test, the symbols it executed and their fingerprints. CI refreshes the records on the main branch. Tracing is optional; without it the tool runs on static analysis alone.

**Exclusion rule.** A test may be dropped from the upper bound when every symbol in its record has the same fingerprint in head, and no added symbol changes how any of those references resolve. The test would then execute the same code as before.

Some records can't support that conclusion, and the rule accounts for them:

| Situation | Handling |
| --- | --- |
| Memoized values and lazy singletons run only in the first test that needs them | Records made with `--isolate` (one process per test) may exclude any test. Shared-process records may only exclude tests whose every path is widened and crosses no memoized symbol or module-level state |
| Module top-level code runs once per process | Always taken from static `ModuleInit` edges |
| Session and module fixtures run once for many tests | Attributed to every test that uses the fixture |
| Subprocesses and network services | The record is marked incomplete and excludes nothing |
| Tests with varying behavior (random, time-based) | Detected by comparing repeated recordings, then marked incomplete |
| New or edited test | No valid record, so static analysis decides |

Endpoints use evidence in one direction only. A test that hits an endpoint and executes the changed code confirms that endpoint. No recording can rule an endpoint out, because tests don't cover every request, so exclusion always comes from static analysis.

## 7. Breaking changes

| Label | When |
| --- | --- |
| BREAKING | Exported symbol removed or renamed; parameter removed, renamed, reordered or newly required; sync/async switched; declared parameter or return type changed; required field added to an input type; endpoint path or method changed or removed |
| BEHAVIOR | Body or default value changed |
| ADDED | New symbol or new optional parameter |

Any change to a declared type is treated as breaking, and the report shows both versions.

**Call-site check.** For each breaking change, the report lists callers that the diff did not touch and whose arguments no longer fit. This is the headline of the PR comment, because these are the silent breakages.

Risk is a level with a stated reason. High means a breaking change reaches an endpoint, medium means a behavior change does, and low means no endpoint is reached.

## 8. Languages

### Python

- **Modules:** source roots from `pyproject.toml`, `src/` layouts and `__init__.py`; relative imports, namespace packages, `__all__`, star imports and re-exports.
- **Names:** function, class and module scopes, aliases, `self`, `cls` and `super()`.
- **pytest:** collection conventions including configured patterns, test classes and inherited tests. Fixtures resolve by name from the class, then the module, then each parent `conftest.py`, including overrides, `autouse`, `usefixtures` and fixtures that use fixtures. Output IDs omit parameter brackets so that all cases run.
- **unittest** classes, through pytest IDs.
- **Tracing:** a pytest plugin that records executed functions per test.

### TypeScript and JavaScript

- **Files:** `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs`, `.cjs`.
- **Modules:** ESM, CommonJS, barrels, `export *`, `import type`, and dynamic imports with literal paths. Each workspace package gets a virtual `node_modules` link inside the snapshot, so its `exports` rules apply and no install is needed. Packages whose `exports` point at build output are mapped back to source, or treated as a whole-package dependency when that fails.
- **Grammars:** `.ts` files use the TypeScript grammar, `.tsx` the TSX grammar, and JavaScript files the JavaScript grammar. The extractor corrects the constructs that the TypeScript grammar misreads without reporting an error (`docs/spikes/m0-typescript-syntax.md`).
- **Types:** `import type` edges carry signature changes only.
- **Jest and Vitest:** `describe`/`it`/`test`, `.each`, setup files, and `jest.mock`/`vi.mock` as references. Vitest 3 and later accept `file:line` [3]. For Jest, `run` starts one invocation per file with that file's name pattern, because `-t` applies to every selected file.
- **Tracing:** V8 function coverage collected per test.

### Go (after 1.0)

`go.mod` resolution, receiver types, interface method sets, and `go test -run`.

## 9. Framework detection

Extractors record decorators, calls and literal arguments with no knowledge of any framework. A rule engine matches those facts against TOML rules, so most frameworks need only a new rule file, and editing rules doesn't invalidate the cache. A rule applies only where its package is imported.

```toml
[framework]
name = "fastapi"
language = "python"
requires_import = ["fastapi"]

[[route]]
shape = "decorator"
receiver_type = ["fastapi.FastAPI", "fastapi.APIRouter"]
methods = ["get", "post", "put", "patch", "delete", "options", "head"]
path_arg = 0

[[mount]]
call = "include_router"
router_arg = 0
prefix_kwarg = "prefix"

[[inject]]
call = "fastapi.Depends"
target_arg = 0
```

| Shape | Batch 1 | Batch 2 |
| --- | --- | --- |
| Decorator | FastAPI, Flask, NestJS | Starlette, Litestar, Sanic, Quart, aiohttp |
| Method call | Express | Fastify, Koa, Hono |
| File path | Next.js (app and pages) | Remix, SvelteKit, Nuxt |
| URL table | Django | Django REST Framework, Tornado |
| Schema or RPC | | GraphQL resolvers, tRPC, gRPC servicers |
| Not HTTP | | Celery tasks, Click and Typer commands |

- Mount prefixes are followed across files and nested routers. A router mounted twice yields two endpoints. A prefix that can't be determined prints as `{?}/checkout`.
- FastAPI `Depends()` and NestJS constructor parameters become `Injects` edges. NestJS `useClass` and `useFactory` bindings are read when literal.
- Middleware and app-level dependencies affect every route under them.
- Projects can add rules in `.diff-impact/rules/*.toml`.

## 10. CLI, configuration and cache

```text
diff-impact index                      build or refresh the cache
diff-impact check [RANGE]              report impact (default: working tree against HEAD)
    --format text|json|mermaid|markdown|pytest|jest|vitest
    --mode safe|precise    --fail-on breaking    --direct
diff-impact run [RANGE] -- <command>   run only the selected tests
diff-impact trace [--isolate] -- <command>   record what each test executes
diff-impact explain <symbol|test|endpoint> [RANGE]   show the path that caused a selection
```

- `A..B` and `A...B` both start from the merge base, which matches what a pull request changes. `--direct` compares the two tips. `check main` compares the working tree with its merge base on `main`.
- Exit codes: 0 success, 1 `--fail-on` matched, 2 error. `run` returns the test command's own code, or 0 when nothing is selected.
- `run` passes long pytest lists as `@file` (pytest 8.2 and later [4]).
- JSON output has a `schema_version` and a documented schema. It includes an `exact` flag, and every result carries its path and certainty.
- A shallow clone with no merge base fails with a message to set `fetch-depth: 0`.

`.diff-impact.json` holds manual edges, always-run tests, ignore globs, `run_all` globs, source roots and the default mode.

`.diff-impact-cache.db` stores facts keyed by content hash, language, path and extractor version, along with execution records. It covers both sides of a diff and survives branch switches. It uses WAL mode, writes in one transaction, prunes old entries, and is rebuilt if corrupt or from another version. It is listed in `.gitignore`.

## 11. Milestones

Each milestone ends with something that works, and starts only when the previous exit check passes.

**M0. Scaffold and spikes.** Crate, CI (fmt, clippy, tests on Linux, macOS and Windows), fixture-repo helper. Spikes: all grammars load under tree-sitter 0.27; the TypeScript grammar parses recent syntax; `oxc_resolver` runs over a git snapshot.
*Exit:* CI passes and each spike has a written result.

**M1. Python facts.** Snapshots, extractor, fingerprints, cache, `index`.
*Exit:* snapshot tests pass, a second `index` parses zero files, and formatting-only edits leave fingerprints unchanged.

**M2. Python tests, end to end.** Linker, value flow, graph, seeds, targeted widening, traversal, pytest fixtures, `check` in text, JSON and pytest formats, `run`, `explain`.
*Exit:* fixture repos give exactly the expected tests, including deletion, rename, re-export, override, fixture and `run_all` cases. This is the first usable version.

**M3. Validation harness.** Section 12.
*Exit:* zero missed tests on the corpus, and every extra test is attributed to a named cause.

**M4. Execution evidence.** `trace`, the pytest plugin, record validity, bounds, the `exact` flag.
*Exit:* on the corpus with isolated records, selected tests equal the required set, with no misses.

**M5. Python endpoints.** Rule engine, FastAPI, Flask, Django, HTTP test matching.
*Exit:* on sample apps, detected routes equal the framework's own list (`app.routes`, `flask routes`, the Django URL resolver), and affected endpoints equal the expected set for every fixture change.

**M6. Breaking changes.** Signature rules, call-site check, risk levels, `--fail-on`.
*Exit:* before/after cases pass for every rule in section 7.

**M7. TypeScript.** Extractor, resolution, workspaces, Jest, Vitest, tracing.
*Exit:* the M2 and M4 cases pass in TypeScript, plus barrels, path aliases and a monorepo.

**M8. TypeScript endpoints.** Express, NestJS, Next.js.
*Exit:* detected routes match each sample app's runtime routes, and affected endpoints equal the expected set.

**M9. CI integration and 1.0.** Markdown and Mermaid output, GitHub Action, release binaries, user documentation.
*Exit:* the Action comments on a real pull request in a test repo.

**M10. Breadth.** Framework batch 2, then Go.

### GitHub Action

- Downloads a checksummed release binary, restores the cache, runs `check`, and updates a single comment.
- Pull requests from forks get a read-only token [5], so their results go to the job summary. The documentation will warn against combining `pull_request_target` with a checkout of pull request code, which exposes secrets.
- GitHub rejects comments over 65,536 characters [6]. Output is truncated below that, with a link to the full JSON. Diagrams show the shortest paths, up to about 40 edges, so they stay readable.
- Symbol names and routes come from pull request code, so they are escaped before going into Markdown or Mermaid.

## 12. Verification

**Unit and fixture tests.** Snapshot tests cover extraction. Linking and selection use small repos built in temporary directories with real commits. Each fixture states its exact endpoints and tests, and both a missing and an extra entry fail the build.

**Fault injection.** This checks safety on a pinned corpus of real codebases with fast, stable suites:

1. Run the full suite and drop tests that already fail or flake.
2. Pick a function and make it raise.
3. Run the full suite and record which tests now fail.
4. Run `diff-impact check` on that edit. Any failing test it didn't select is a miss.

**Execution comparison.** Isolated per-test recordings give the required set T directly: the tests that executed the changed symbol. Comparing T with the selection measures both misses and extras for every function in the corpus. For Python, `pytest --cov-context=test` [7] provides an independent recording, so the tool's own tracer isn't checked against itself.

**History replay.** Running `check` over a few hundred past commits per codebase shows how often results are exact, how often `run_all` fires, and how long runs take.

| Measure | Target |
| --- | --- |
| Missed tests and endpoints | 0. Any miss blocks the release and becomes a fixture |
| Extra tests, with isolated records | 0 |
| Extra tests, static analysis only | Falls with every release; an increase fails CI |
| Extra endpoints on fixtures | 0 |
| 500k lines, cold index | under 10 s |
| 500k lines, warm `check` | under 1 s |

Published figures always come from measured runs.

## 13. Risks

| Risk | Response |
| --- | --- |
| No static analysis can resolve every dynamic construct in arbitrary code | Widening keeps the result safe, evidence narrows tests, manual edges cover the rest, and the report names what is still open |
| Central classes and app modules inflate the static result | Value flow, targeted widening and HTTP matching. `explain` shows the responsible edge |
| Isolated tracing is slow on large suites | Run it on a schedule and re-record only tests whose records are no longer valid |
| String-based registration or runtime injection hides an edge | Framework rules, manual edges and always-run tests. Traces that show an edge missing from the static graph are reported as analyzer bugs |
| Value flow or relinking is too slow at 500k lines | Measured in M2. If needed, cache the linked graph by git tree hash |
| The TypeScript grammar falls behind the language | Files with parse errors are treated as changed or referenced as a whole. A table of syntax samples fails the build when a grammar's behavior changes |
| `oxc_resolver` changes often | Pinned, and kept behind an internal trait |

Calls between services over HTTP, runtime configuration values and database schema effects are out of scope for 1.0, apart from manual edges.

## 14. Development prerequisites

- Rust 1.95 or later, from https://rustup.rs
- A C compiler, for the tree-sitter grammars, SQLite and libgit2
- Python with pytest 8.2 or later, and Node.js, for fixtures and the validation harness

## References

1. Go test caching: https://pkg.go.dev/cmd/go
2. oxc_resolver `FileSystem`: https://docs.rs/oxc_resolver/latest/oxc_resolver/trait.FileSystem.html
3. Vitest filtering: https://vitest.dev/guide/filtering
4. pytest arguments from a file: https://docs.pytest.org/en/stable/how-to/usage.html
5. GitHub `pull_request_target` security: https://docs.github.com/en/actions/reference/security/securely-using-pull_request_target
6. GitHub comment limit: https://github.com/mshick/add-pr-comment/issues/93
7. pytest-cov contexts: https://pytest-cov.readthedocs.io/en/latest/contexts.html
