# Spike: resolving imports inside a git commit

**Question.** Can `oxc_resolver` resolve TypeScript imports from a git commit, with no checkout and no `node_modules`?

**Answer.** Yes. Its `FileSystem` trait covers every file read, and base and head can be resolved side by side.

## What works

The test repository is committed, its working tree is deleted, and the snapshot is mounted at a path that doesn't exist on disk. These all resolve to the right file:

- relative imports with no extension, with `.js` standing for `.ts` or `.tsx`, and of a folder with an `index` file
- `paths` from `tsconfig.json`, using the config nearest to the importing file, including through `extends`
- `imports` entries such as `#config`
- workspace packages, by name and by subpath, following `exports`
- symlinks stored in the commit

Missing files, uninstalled packages, Node built-ins and paths hidden by `exports` give distinct errors.

## Workspace packages need a link

An alias from a package name to its folder skips that package's `exports`. In the test, `@acme/ui` and `@acme/ui/button` then fail to resolve, and a file that `exports` hides can be imported.

Package managers put a symlink in `node_modules`. Adding the same link to the snapshot, without writing anything to disk, gives correct results in every case. The production snapshot should add one for each workspace package.

## Environment variables

The resolver reads two variables that could make results depend on the machine.

| Variable | Handling |
| --- | --- |
| `NODE_PATH` | Turned off with `node_path: false` |
| `NODE_OPTIONS` with `--experimental-package-map` | No option turns it off. Package imports then fail with an I/O error |

The second never produces a wrong path. The command must still handle it before resolving anything, either by stopping with a clear message or by removing the flag. Other `NODE_OPTIONS` values have no effect.

## Notes for the production version

- `git2::Repository` can't be shared between threads, so the snapshot reads file contents under a lock. Eight threads resolved correctly through one resolver. If the lock limits speed, each thread can open its own repository.
- With default crate features, `FileSystem::new` takes no arguments. The published API page shows a `yarn_pnp` argument because it is built with that feature on.
- Resolver errors other than "not found" must widen the result, as any unresolved reference does. They must not be read as "no dependency".

**Test.** `tests/it/resolver.rs`, using the snapshot in `tests/it/git_snapshot.rs`.
