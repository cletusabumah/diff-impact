# Spike: grammars under tree-sitter 0.27

**Question.** Do all planned grammars load and parse under tree-sitter 0.27?

**Answer.** Yes.

| Grammar | Crate version | ABI |
| --- | --- | --- |
| Python | `tree-sitter-python` 0.25.0 | 15 |
| JavaScript | `tree-sitter-javascript` 0.25.0 | 15 |
| TypeScript | `tree-sitter-typescript` 0.23.2 | 14 |
| TSX | `tree-sitter-typescript` 0.23.2 | 14 |

tree-sitter 0.27.3 accepts ABI 13 to 15.

**Test.** `tests/it/grammars.rs` checks each grammar's ABI version and the exact tree for a small program.
