## diff-impact

**This is an AST-based static analysis CLI that traces the exact blast radius of a `git diff`—identifying affected production endpoints and the minimal set of unit tests required to verify a change.**

Built in Rust with Tree-sitter, `diff-impact` replaces slow full-suite CI runs and brittle `grep`-based impact checks with deterministic, sub-second call-graph traversal.

---

## Why `diff-impact`?

In large codebases, a two-line edit to a shared utility can silently break distant API endpoints—or force CI to run a 45-minute test suite for a localized change. `diff-impact` solves both problems by:

* **Pinpointing Symbol-Level Changes:** Maps `git diff` line hunks directly to enclosing AST nodes (functions, methods, exported constants) rather than coarse file-level diffs.
* **Tracing Outward Impact:** Runs reverse Breadth-First Search (BFS) over a persisted cross-file call graph to surface every reachable route handler and test case.
* **Distinguishing Risk Levels:** Flags public signature/return-type mutations as **Breaking (High Risk)** vs. internal body edits as **Behavioral (Medium Risk)**.
* **Incremental Speed:** Caches the symbol table and adjacency list in a local SQLite index (`.diff-impact-cache.db`), re-parsing only modified files on subsequent runs.

---

## Architecture

```mermaid
flowchart LR
    A[git diff main..HEAD] --> B[Diff & Symbol Extractor]
    B --> C[Tree-sitter AST Parser]
    C --> D[(SQLite Graph Cache)]
    D --> E[petgraph Reverse BFS]
    E --> F[Affected Endpoints & Targeted Test Plan]

```

1. **Diff Ingestion (`git2`):** Extracts modified file paths and exact changed line ranges without shelling out to `git`.
2. **AST Parsing (`tree-sitter`):** Parses source files in parallel (`rayon`) to extract symbol definitions, imports/exports, and call sites.
3. **Graph Engine (`petgraph`):** Builds a directed dependency graph (`Caller -> Callee`) and tags entry points (HTTP/gRPC route handlers and test suites).
4. **Reverse Traversal:** Traverses backward from modified symbols to compute the minimal **API Blast Radius** and **Targeted Test Plan**.

---

## Quickstart

### Installation

```bash
cargo install --path .

```

### Build the Initial Index

Run once at the repository root to generate `.diff-impact-cache.db`:

```bash
diff-impact index

```

### Analyze a Branch or Commit

```bash
# Compare current working tree against main
diff-impact check main..HEAD

# Output JSON for CI test runners (e.g., pytest / jest)
diff-impact check main..HEAD --format json

# Generate a Mermaid.js call-chain diagram for PR comments
diff-impact check main..HEAD --format mermaid

```

---

## Example Output

```text
$ diff-impact check main..HEAD

Modified Symbols (2)
  [BREAKING] src/auth/tokens.ts::verifySession (signature changed)
  [BEHAVIOR] src/utils/date.ts::formatExpiry

Affected Production Entry Points (2)
  POST /api/v1/checkout   (depth: 3)
  GET  /api/v1/profile    (depth: 2)

Targeted Tests (4 / 312 total — 98.7% reduction)
  tests/auth/tokens.spec.ts::test_expired_session
  tests/auth/tokens.spec.ts::test_invalid_signature
  tests/api/checkout.spec.ts::test_guest_checkout
  tests/api/profile.spec.ts::test_profile_fetch

```

---

## CI/CD Integration (GitHub Actions)

Pipe the targeted test list directly into your test runner or post a blast-radius summary to Pull Requests:

```yaml
- name: Compute Blast Radius
  run: |
    diff-impact index --incremental
    diff-impact check origin/main..HEAD --format json > impact.json

```

---

## Tech Stack

| Component | Technology | Role |
| --- | --- | --- |
| **Core Engine** | Rust + `rayon` | Parallel file traversal and single-binary CLI distribution |
| **Parser** | `tree-sitter` | Incremental, multi-language AST parsing |
| **Graph** | `petgraph` | In-memory directed graph, reverse BFS, and cycle handling |
| **Cache** | SQLite (`rusqlite`) | Persistent symbol table and incremental dirty-file updates |
| **VCS** | `git2` (`libgit2`) | Native commit and diff hunk extraction |
| **CLI** | `clap` | Subcommands, flags, and structured output formatting |

---

## Known Limitations & Design Trade-offs

Static AST analysis prioritizes speed and zero-execution safety over runtime completeness. By design, `diff-impact` cannot automatically resolve:

* **Dynamic dispatch, reflection, or runtime dependency injection** (e.g., string-based route registration).
* **Cross-service network calls** (e.g., microservice A calling microservice B over HTTP).

To handle these edges, `diff-impact` supports an optional `.diff-impact.json` manifest where teams can declare manual dependency edges or force critical smoke tests to always run.

---

## Roadmap

* [ ] TypeScript & Python Tree-sitter grammars
* [ ] SQLite incremental cache & reverse BFS traversal
* [ ] Go & Rust grammar support
* [ ] Official GitHub Action for automated PR risk comments
* [ ] Signature-diff heuristics for exported interfaces

## License

MIT
