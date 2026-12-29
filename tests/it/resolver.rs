//! Spike: `oxc_resolver` can resolve imports inside a git commit, with no checkout.

use std::path::{Path, PathBuf};
use std::process::Command;

use git2::Oid;
use oxc_resolver::{ResolveError, ResolveOptions, ResolverGeneric, TsconfigDiscovery};

use crate::fixture_repo::FixtureRepo;
use crate::git_snapshot::{GitSnapshot, ROOT};

type Resolver = ResolverGeneric<GitSnapshot>;

fn options() -> ResolveOptions {
    let strings = |values: &[&str]| values.iter().map(|value| value.to_string()).collect();
    ResolveOptions {
        tsconfig: Some(TsconfigDiscovery::Auto),
        extensions: strings(&[".ts", ".tsx", ".d.ts", ".js", ".jsx", ".json"]),
        extension_alias: vec![
            (".js".into(), strings(&[".ts", ".tsx", ".js"])),
            (".jsx".into(), strings(&[".tsx", ".jsx"])),
            (".mjs".into(), strings(&[".mts", ".mjs"])),
            (".cjs".into(), strings(&[".cts", ".cjs"])),
        ],
        condition_names: strings(&["import", "types", "node", "default"]),
        main_fields: strings(&["types", "main"]),
        builtin_modules: true,
        // The machine's NODE_PATH must not influence results.
        node_path: false,
        ..ResolveOptions::default()
    }
}

/// Resolves an import and returns its path in the repository, with forward slashes.
fn resolve(resolver: &Resolver, from: &str, specifier: &str) -> Result<String, ResolveError> {
    let from = Path::new(ROOT).join(from.split('/').collect::<PathBuf>());
    let resolution = resolver.resolve_file(from, specifier)?;
    let path = resolution.path().strip_prefix(ROOT).unwrap();
    let parts: Vec<_> = path.iter().map(|part| part.to_str().unwrap()).collect();
    Ok(parts.join("/"))
}

/// A monorepo with path aliases, project references and a workspace package.
fn monorepo() -> FixtureRepo {
    let mut repo = FixtureRepo::new();
    repo.write(
        "tsconfig.json",
        r##"{
            // Comments and trailing commas are allowed here.
            "compilerOptions": { "paths": { "@/*": ["./src/*"] } },
            "include": ["src"],
        }"##,
    )
    .write(
        "package.json",
        r##"{ "name": "root", "workspaces": ["packages/*"], "imports": { "#config": "./src/config.ts" } }"##,
    )
    .write("src/app.ts", "")
    .write("src/config.ts", "")
    .write("src/utils/date.ts", "")
    .write("src/models/index.ts", "")
    .write("src/view.tsx", "")
    .write(
        "packages/ui/package.json",
        r#"{ "name": "@acme/ui", "exports": { ".": "./src/index.ts", "./button": "./src/controls/button.ts" } }"#,
    )
    .write(
        "packages/ui/tsconfig.json",
        r#"{ "extends": "../../tsconfig.base.json", "compilerOptions": { "paths": { "~/*": ["./src/*"] } } }"#,
    )
    .write("tsconfig.base.json", r#"{ "compilerOptions": { "strict": true } }"#)
    .write("packages/ui/src/index.ts", "")
    .write("packages/ui/src/private.ts", "")
    .write("packages/ui/src/controls/button.ts", "");
    repo
}

fn resolver_at(repo: &FixtureRepo, commit: Oid) -> Resolver {
    // Package managers link workspace packages into node_modules, which isn't committed.
    // Adding that link to the snapshot gives the same result without an install.
    let snapshot =
        GitSnapshot::new(repo.path(), commit).with_link("node_modules/@acme/ui", "packages/ui");
    Resolver::new_with_file_system(snapshot, options())
}

const MONOREPO_IMPORTS: &[(&str, &str, &str)] = &[
    ("src/app.ts", "./utils/date", "src/utils/date.ts"),
    ("src/app.ts", "./utils/date.js", "src/utils/date.ts"),
    ("src/app.ts", "./view.js", "src/view.tsx"),
    ("src/app.ts", "./models", "src/models/index.ts"),
    ("src/utils/date.ts", "../app", "src/app.ts"),
    ("src/app.ts", "@/utils/date", "src/utils/date.ts"),
    ("src/app.ts", "#config", "src/config.ts"),
    ("src/app.ts", "@acme/ui", "packages/ui/src/index.ts"),
    (
        "src/app.ts",
        "@acme/ui/button",
        "packages/ui/src/controls/button.ts",
    ),
    (
        "packages/ui/src/index.ts",
        "~/private",
        "packages/ui/src/private.ts",
    ),
];

#[test]
fn resolves_imports_without_a_checkout() {
    let mut repo = monorepo();
    let commit = repo.commit("monorepo");
    for entry in std::fs::read_dir(repo.path()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.ends_with(".git") {
            std::fs::remove_dir_all(path).unwrap();
        } else if path.is_file() {
            std::fs::remove_file(path).unwrap();
        }
    }
    assert!(!Path::new(ROOT).exists());

    let resolver = resolver_at(&repo, commit);
    for (from, specifier, expected) in MONOREPO_IMPORTS {
        let found = resolve(&resolver, from, specifier);
        assert_eq!(
            found.as_deref().ok(),
            Some(*expected),
            "{specifier}: {found:?}"
        );
    }
}

#[test]
fn reports_what_it_cannot_resolve() {
    let mut repo = monorepo();
    let commit = repo.commit("monorepo");
    let resolver = resolver_at(&repo, commit);
    let error = |from, specifier| resolve(&resolver, from, specifier).unwrap_err();

    assert!(matches!(
        error("src/app.ts", "./missing"),
        ResolveError::NotFound(_)
    ));
    assert!(matches!(
        error("src/app.ts", "lodash"),
        ResolveError::NotFound(_)
    ));
    // A folder name alone isn't a package name. `node_environment_variables` relies on this.
    assert!(matches!(
        error("src/app.ts", "ui"),
        ResolveError::NotFound(_)
    ));
    for builtin in ["fs", "node:fs"] {
        assert!(matches!(
            error("src/app.ts", builtin),
            ResolveError::Builtin { .. }
        ));
    }
    // `exports` hides files that the package doesn't list.
    assert!(matches!(
        error("src/app.ts", "@acme/ui/src/private.ts"),
        ResolveError::PackagePathNotExported { .. }
    ));
    // Each package's path aliases stay in that package.
    assert!(matches!(
        error("src/app.ts", "~/private"),
        ResolveError::NotFound(_)
    ));
}

#[test]
fn base_and_head_resolve_independently() {
    let mut repo = monorepo();
    let base = repo.commit("base");
    let head = repo
        .rename("src/utils/date.ts", "src/time/date.ts")
        .write(
            "tsconfig.json",
            r#"{ "compilerOptions": { "paths": { "@/utils/*": ["./src/time/*"] } } }"#,
        )
        .commit("head");

    let (base, head) = (resolver_at(&repo, base), resolver_at(&repo, head));
    let import = |resolver| resolve(resolver, "src/app.ts", "@/utils/date").unwrap();
    assert_eq!(import(&base), "src/utils/date.ts");
    assert_eq!(import(&head), "src/time/date.ts");
    assert!(resolve(&head, "src/app.ts", "./utils/date").is_err());
}

#[test]
fn committed_links_resolve_to_the_real_file() {
    let mut repo = FixtureRepo::new();
    repo.write("src/app.ts", "")
        .write("shared/date.ts", "")
        .link("src/shared", "../shared");
    let commit = repo.commit("links");
    let resolver = resolver_at(&repo, commit);
    assert_eq!(
        resolve(&resolver, "src/app.ts", "./shared/date").unwrap(),
        "shared/date.ts"
    );
}

/// A plain alias to the package folder looks simpler than a link, but it skips `exports`.
#[test]
fn aliasing_a_workspace_package_ignores_its_exports() {
    let mut repo = monorepo();
    let commit = repo.commit("monorepo");
    let folder = Path::new(ROOT).join("packages").join("ui");
    let alias = oxc_resolver::AliasValue::Path(folder.to_str().unwrap().into());
    let resolver = Resolver::new_with_file_system(
        GitSnapshot::new(repo.path(), commit),
        ResolveOptions {
            alias: vec![("@acme/ui".into(), vec![alias])],
            ..options()
        },
    );
    assert!(resolve(&resolver, "src/app.ts", "@acme/ui").is_err());
    assert!(resolve(&resolver, "src/app.ts", "@acme/ui/button").is_err());
    let hidden = resolve(&resolver, "src/app.ts", "@acme/ui/src/private.ts");
    assert_eq!(hidden.unwrap(), "packages/ui/src/private.ts");
}

#[test]
fn one_resolver_serves_many_threads() {
    let mut repo = monorepo();
    let commit = repo.commit("monorepo");
    let resolver = resolver_at(&repo, commit);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for (from, specifier, expected) in MONOREPO_IMPORTS {
                    assert_eq!(resolve(&resolver, from, specifier).unwrap(), *expected);
                }
            });
        }
    });
}

/// Runs one test from this binary in a new process with an environment variable set, and returns
/// its output if it fails.
fn run_with_env(test: &str, name: &str, value: &str) -> Result<(), String> {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env_remove("NODE_PATH")
        .env_remove("NODE_OPTIONS")
        .env(name, value)
        .output()
        .unwrap();
    let text = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
    assert!(text.contains("running 1 test"), "{test} not found: {text}");
    if output.status.success() {
        Ok(())
    } else {
        Err(text)
    }
}

#[test]
fn node_environment_variables() {
    let resolves = "resolver::resolves_imports_without_a_checkout";
    assert_eq!(run_with_env(resolves, "UNRELATED", "1"), Ok(()));
    let harmless = "--max-old-space-size=4096";
    assert_eq!(run_with_env(resolves, "NODE_OPTIONS", harmless), Ok(()));

    // With this NODE_PATH, Node would find `packages/ui` when asked for `ui`.
    let packages = Path::new(ROOT).join("packages");
    let rejects = "resolver::reports_what_it_cannot_resolve";
    let result = run_with_env(rejects, "NODE_PATH", packages.to_str().unwrap());
    assert_eq!(result, Ok(()));

    // This one does leak in, and `ResolveOptions` has no switch for it. It causes an error, never
    // a wrong path. See docs/spikes/m0-resolver-snapshot.md.
    let package_map = "--experimental-package-map=/map.json";
    let failure = run_with_env(resolves, "NODE_OPTIONS", package_map).unwrap_err();
    assert!(failure.contains("@acme/ui: Err(IOError("), "{failure}");
}
