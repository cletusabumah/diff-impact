//! Spike: how well the grammars handle recent syntax.
//!
//! Each file in `tests/fixtures/syntax` holds one feature between a `before` and an `after`
//! function, and is valid according to the language's own compiler. The tables below record what
//! tree-sitter makes of it. When a grammar upgrade changes a result, the test fails and the table
//! and `docs/spikes/m0-typescript-syntax.md` need updating.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::fs;
use std::path::Path;

use tree_sitter::{Language, Node};

use crate::grammars;

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// No errors, and the tree has the right shape.
    Parsed,
    /// No errors, but the tree has the wrong shape.
    Misparsed(Misparse),
    /// The tree contains errors. `after` says whether the next function was still found.
    Broken { after: bool },
}

/// The wrong shapes the TypeScript grammar is known to produce. An extractor can recognise both and
/// correct them.
#[derive(Debug, PartialEq, Eq)]
enum Misparse {
    /// `using x = f()` read as an assignment.
    UsingAsAssignment,
    /// The type arguments in ``f<T>`text` `` or `f<T>(x)` read as `<` and `>` comparisons.
    TypeArgumentsAsComparison,
}

use Misparse::{TypeArgumentsAsComparison, UsingAsAssignment};
use Outcome::{Broken, Misparsed, Parsed};

/// File, expected outcome, and node kinds that show the feature was understood.
type Case = (&'static str, Outcome, &'static [&'static str]);

const TYPESCRIPT: &[Case] = &[
    ("accessor-static.ts", Broken { after: true }, &[]),
    (
        "accessor.ts",
        Parsed,
        &["public_field_definition", "accessor"],
    ),
    ("ambient-module-attributes.ts", Broken { after: true }, &[]),
    ("anonymous-abstract-class.ts", Broken { after: false }, &[]),
    ("await-using.ts", Misparsed(UsingAsAssignment), &[]),
    (
        "const-type-parameter.ts",
        Parsed,
        &["type_parameter", "const"],
    ),
    ("decorators.ts", Parsed, &["decorator", "class_declaration"]),
    ("export-type-star-as.ts", Broken { after: true }, &[]),
    ("export-type-star.ts", Broken { after: true }, &[]),
    ("for-using.ts", Broken { after: false }, &[]),
    (
        "generic-arrow.tsx",
        Parsed,
        &["arrow_function", "type_parameters"],
    ),
    (
        "import-attributes.ts",
        Parsed,
        &["import_statement", "import_attribute"],
    ),
    ("import-defer.ts", Broken { after: true }, &[]),
    ("import-equals.ts", Parsed, &["import_require_clause"]),
    ("import-source.ts", Broken { after: true }, &[]),
    (
        "import-type-attributes.ts",
        Parsed,
        &["type_alias_declaration", "import"],
    ),
    (
        "import-type-resolution-mode.ts",
        Parsed,
        &["import_attribute", "type"],
    ),
    (
        "infer-extends.ts",
        Parsed,
        &["conditional_type", "infer_type"],
    ),
    (
        "instantiation-expression.ts",
        Parsed,
        &["instantiation_expression"],
    ),
    ("jsx-ampersand.tsx", Broken { after: true }, &[]),
    (
        "jsx.tsx",
        Parsed,
        &["jsx_self_closing_element", "type_arguments"],
    ),
    (
        "modern-expressions.ts",
        Parsed,
        &[
            "class_static_block",
            "private_property_identifier",
            "optional_chain",
            "??=",
        ],
    ),
    (
        "overloads.ts",
        Parsed,
        &["function_signature", "asserts_annotation"],
    ),
    (
        "parameter-decorators.ts",
        Parsed,
        &["decorator", "accessibility_modifier", "method_definition"],
    ),
    ("reexport-attributes.ts", Broken { after: true }, &[]),
    ("satisfies.ts", Parsed, &["satisfies_expression"]),
    (
        "string-export-name.ts",
        Parsed,
        &["export_specifier", "string"],
    ),
    (
        "tagged-template-type-arguments.ts",
        Misparsed(TypeArgumentsAsComparison),
        &[],
    ),
    (
        "type-only-specifiers.ts",
        Parsed,
        &["import_specifier", "export_specifier", "type"],
    ),
    (
        "typeof-import-argument.ts",
        Misparsed(TypeArgumentsAsComparison),
        &[],
    ),
    (
        "types.ts",
        Parsed,
        &[
            "enum_declaration",
            "internal_module",
            "abstract_class_declaration",
            "mapped_type_clause",
            "template_literal_type",
        ],
    ),
    ("using.ts", Misparsed(UsingAsAssignment), &[]),
    ("variance.ts", Broken { after: true }, &[]),
];

const JAVASCRIPT: &[Case] = &[
    (
        "class-features.js",
        Parsed,
        &["class_static_block", "private_property_identifier"],
    ),
    (
        "commonjs.js",
        Parsed,
        &["object_pattern", "member_expression"],
    ),
    ("decorators.js", Parsed, &["decorator", "method_definition"]),
    (
        "import-attributes.js",
        Parsed,
        &["import_statement", "import_attribute"],
    ),
    ("import-defer.js", Broken { after: true }, &[]),
    (
        "jsx.jsx",
        Parsed,
        &["jsx_element", "jsx_self_closing_element"],
    ),
    ("using.js", Parsed, &["using_declaration"]),
];

const PYTHON: &[Case] = &[
    (
        "async_decorated.py",
        Parsed,
        &["decorated_definition", "async", "named_expression"],
    ),
    (
        "comprehension_unpacking.py",
        Parsed,
        &["list_comprehension", "list_splat"],
    ),
    (
        "except_star.py",
        Parsed,
        &["except_clause", "as_pattern_target"],
    ),
    ("except_unparenthesized.py", Parsed, &["except_clause"]),
    (
        "fstring_nesting.py",
        Parsed,
        &["interpolation", "format_expression"],
    ),
    ("lazy_import.py", Broken { after: true }, &[]),
    (
        "match.py",
        Parsed,
        &["match_statement", "class_pattern", "if_clause"],
    ),
    ("star_index.py", Parsed, &["splat_type", "list_splat"]),
    ("template_string.py", Parsed, &["string", "interpolation"]),
    ("type_parameter_defaults.py", Broken { after: true }, &[]),
    (
        "type_parameters.py",
        Parsed,
        &["type_alias_statement", "type_parameter"],
    ),
];

fn nodes<'tree>(node: Node<'tree>, found: &mut Vec<Node<'tree>>) {
    found.push(node);
    for child in node.children(&mut node.walk()) {
        nodes(child, found);
    }
}

fn misparse(node: &Node) -> Option<Misparse> {
    let has_token = |node: &Node, kind| node.children(&mut node.walk()).any(|c| c.kind() == kind);
    match node.kind() {
        "assignment_expression" if has_token(node, "using") => Some(UsingAsAssignment),
        "binary_expression" if has_token(node, ">") => {
            let left = node.child_by_field_name("left")?;
            let right = node.child_by_field_name("right")?;
            let is_call = matches!(right.kind(), "template_string" | "parenthesized_expression");
            let opens = left.kind() == "binary_expression" && has_token(&left, "<");
            (is_call && opens).then_some(TypeArgumentsAsComparison)
        }
        _ => None,
    }
}

/// Whether `name` is a function declared at the top level of the file.
fn declares(root: Node, source: &str, name: &str) -> bool {
    root.children(&mut root.walk()).any(|node| {
        matches!(node.kind(), "function_declaration" | "function_definition")
            && node
                .child_by_field_name("name")
                .is_some_and(|found| &source[found.byte_range()] == name)
    })
}

fn check(folder: &str, cases: &[Case], language_for: impl Fn(&str) -> Language) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/syntax")
        .join(folder);

    let mut on_disk: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    on_disk.sort();
    let listed: Vec<_> = cases.iter().map(|case| case.0).collect();
    assert_same("files and table entries", &listed, &on_disk);

    let mut expected = BTreeMap::new();
    let mut actual = BTreeMap::new();
    for (name, outcome, kinds) in cases {
        let source = fs::read_to_string(directory.join(name)).unwrap();
        let tree = grammars::parse(&language_for(name), &source);
        let root = tree.root_node();
        assert!(
            declares(root, &source, "before"),
            "{name}: `before` is missing"
        );
        let after = declares(root, &source, "after");

        let mut all = Vec::new();
        nodes(root, &mut all);
        let result = if root.has_error() {
            Broken { after }
        } else if let Some(found) = all.iter().find_map(misparse) {
            Misparsed(found)
        } else {
            for kind in *kinds {
                let present = all.iter().any(|node| node.kind() == *kind);
                assert!(present, "{name}: no `{kind}` node in {}", root.to_sexp());
            }
            assert!(!kinds.is_empty(), "{name}: list the node kinds to look for");
            assert!(after, "{name}: `after` is missing");
            Parsed
        };
        expected.insert(*name, outcome);
        actual.insert(*name, result);
    }
    let actual: BTreeMap<_, _> = actual.iter().map(|(name, found)| (*name, found)).collect();
    assert_same("outcomes", &expected, &actual);
}

fn assert_same<A: Debug + PartialEq<B>, B: Debug>(what: &str, expected: &A, actual: &B) {
    assert!(
        expected == actual,
        "{what}\nexpected: {expected:#?}\nactual: {actual:#?}"
    );
}

#[test]
fn typescript() {
    check("typescript", TYPESCRIPT, |name| {
        if name.ends_with(".tsx") {
            grammars::tsx()
        } else {
            grammars::typescript()
        }
    });
}

#[test]
fn javascript() {
    check("javascript", JAVASCRIPT, |_| grammars::javascript());
}

#[test]
fn python() {
    check("python", PYTHON, |_| grammars::python());
}

/// `.js` files need the JavaScript grammar, because the TSX one misreads `using`.
#[test]
fn tsx_grammar_misreads_javascript_using() {
    let source = "function f() { using x = g(); }";
    let has_misparse = |language: Language| {
        let tree = grammars::parse(&language, source);
        let mut all = Vec::new();
        nodes(tree.root_node(), &mut all);
        all.iter().any(|node| misparse(node).is_some())
    };
    assert!(has_misparse(grammars::tsx()));
    assert!(!has_misparse(grammars::javascript()));
}
