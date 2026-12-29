//! Spike: every planned grammar loads and parses under the current tree-sitter runtime.

use tree_sitter::{Language, MIN_COMPATIBLE_LANGUAGE_VERSION, Parser, Tree};

pub fn python() -> Language {
    tree_sitter_python::LANGUAGE.into()
}

pub fn javascript() -> Language {
    tree_sitter_javascript::LANGUAGE.into()
}

pub fn typescript() -> Language {
    tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
}

pub fn tsx() -> Language {
    tree_sitter_typescript::LANGUAGE_TSX.into()
}

pub fn parse(language: &Language, source: &str) -> Tree {
    let mut parser = Parser::new();
    parser.set_language(language).unwrap();
    parser.parse(source, None).unwrap()
}

#[test]
fn grammars_load_and_parse() {
    let cases = [
        (
            "python",
            python(),
            15,
            "def f(): pass\n",
            "(module (function_definition name: (identifier) parameters: (parameters) \
             body: (block (pass_statement))))",
        ),
        (
            "javascript",
            javascript(),
            15,
            "function f() {}\n",
            "(program (function_declaration name: (identifier) \
             parameters: (formal_parameters) body: (statement_block)))",
        ),
        (
            "typescript",
            typescript(),
            14,
            "let x: T;\n",
            "(program (lexical_declaration (variable_declarator name: (identifier) \
             type: (type_annotation (type_identifier)))))",
        ),
        (
            "tsx",
            tsx(),
            14,
            "<a/>;\n",
            "(program (expression_statement (jsx_self_closing_element name: (identifier))))",
        ),
    ];
    for (name, language, abi, source, tree) in cases {
        assert_eq!(language.abi_version(), abi, "{name}");
        let supported = MIN_COMPATIBLE_LANGUAGE_VERSION..=tree_sitter::LANGUAGE_VERSION;
        assert!(supported.contains(&abi), "{name}");
        assert_eq!(
            parse(&language, source).root_node().to_sexp(),
            tree,
            "{name}"
        );
    }
}
