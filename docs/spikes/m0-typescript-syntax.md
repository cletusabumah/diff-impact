# Spike: recent syntax

**Question.** Does `tree-sitter-typescript` 0.23.2, released in November 2024, parse recent TypeScript? The JavaScript and Python grammars were checked the same way.

**Answer.** Mostly. The gaps are manageable, but some of them are silent, so checking for error nodes is not enough.

| Grammar | Samples | Correct | Error in tree | Wrong tree, no error |
| --- | --- | --- | --- | --- |
| TypeScript and TSX | 33 | 18 | 11 | 4 |
| JavaScript | 7 | 6 | 1 | 0 |
| Python | 11 | 9 | 2 | 0 |

The samples were chosen to find gaps, so these are not failure rates for ordinary code.

## Silent misparses

These trees report no error. Left alone, each one would hide a declaration or a call, and a hidden call can mean a missed test.

| Code | Read as |
| --- | --- |
| `using x = f()`, `await using x = f()` | An assignment to an undeclared `x` |
| ``sql<Row>`select 1` `` | `sql < Row`, then `>` and a template string |
| `load<typeof import("./m.js")>("./m.js")` | `load < typeof import(…)`, then `>` and a parenthesized string |

The last form is common in Vitest and Jest tests that partly mock a module.

All of them can be recognized from the tree:

- an `assignment_expression` that contains a `using` token
- a `binary_expression` with `>` whose left side is a `<` comparison and whose right side is a template string or is in parentheses

The TypeScript extractor must turn these into a declaration and a call. The first pattern is always a declaration. The second is a call whenever the middle part is a type, as in every form above. In the rare real comparison, such as `a < 1 + 2 > (c)`, reading it as a call can only add a dependency, so the result stays safe.

## Syntax that produces errors

The function after the unsupported syntax is still found, except where noted.

| Syntax | Since |
| --- | --- |
| Variance annotations: `interface State<in out T>` | TypeScript 4.7 |
| `static accessor` | TypeScript 4.9 |
| `export type *` and `export type * as` | TypeScript 5.0 |
| `for (using x of xs)` (**the next function is lost**) | TypeScript 5.2 |
| `export { x } from "./a.json" with { … }` | TypeScript 5.3 |
| `import defer * as x` (TypeScript and JavaScript) | TypeScript 5.9 |
| `import source x` | TypeScript 7.1 |
| `declare module "*" with { … }` | TypeScript 7.1 |
| `export default abstract class {` with no name (**the next function is lost**) | |
| A bare `&` in JSX text | |
| Type parameter defaults: `class Box[T = int]` | Python 3.13 |
| `lazy import` | Python 3.15 |

## Decisions

- A file whose tree contains an error is treated as a unit. If it changes, all of it counts as changed.
- In such a file, every string that resolves to a module counts as an import. A re-export with attributes, for example, is not recognizable as an export statement.
- `.js`, `.jsx`, `.mjs` and `.cjs` files use the JavaScript grammar. The TSX grammar misreads `using` in them.

## Test

`tests/it/syntax.rs` records the outcome for every file in `tests/fixtures/syntax`. It fails if a grammar upgrade changes any of them, for better or worse, or if a sample has no recorded outcome.

Every sample was accepted by the language's own compiler: TypeScript 7.1.2 for TypeScript and JavaScript, Python 3.15.3 for Python. To check a new TypeScript or JavaScript sample, run the command below. Errors numbered TS1000 to TS1999 are syntax errors. The samples use undeclared names, so others are expected.

```bash
npx -p typescript@7.1.2 tsc --noEmit --ignoreConfig --allowJs --checkJs --skipLibCheck \
  --target esnext --module esnext --moduleResolution bundler --jsx preserve <file>
```

`parameter-decorators.ts` also needs `--experimentalDecorators`, and `import-equals.ts` needs `--module nodenext` in place of the two module options.
