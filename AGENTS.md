# Agent notes

## Publishing a release

Publish with the repository script. Do not repeat the build, sign, release and
registry steps by hand.

1. Bump the version in `plugin.toml` and `Cargo.toml` (run `cargo +1.96.0 test`
   once so `Cargo.lock` follows), then commit and push `main`.
2. From the repository root, run:

   ```powershell
   pwsh scripts/publish.ps1 -Key ..\.new-ui-buddy-publisher\thridhero.key
   ```

   `OPENIDEA_PUBLISHER_KEY` can supply the key instead of `-Key`.

The script runs the tests, builds and signs the package, creates the GitHub
release under `v<version>`, and opens the pull request that lists the package in
`l0ng-ai/openidea-plugins`.

### Rules

- `HEAD` must equal `origin/main` and the working tree must be clean; the script
  refuses to publish otherwise.
- It refuses a version whose tag or release already exists. Never delete or move
  a released tag.
- If the registry step fails after the release was created, rerun with
  `-SkipRelease`: it verifies the release asset against the package it just
  built and only submits the PR. Use `-RegistryBranch <name>` when the old
  registry branch still exists.
- `-SkipPublish` only runs tests, builds, signs and prints the SHA-256.
  `-DryRun` validates the setup and prints the plan without building or
  publishing.
- The publisher key stays outside the repository; never commit it.
- The script does not change Git proxy settings. When a configured proxy makes
  `git fetch` fail, fix the proxy or run the script with Git's proxy override.

## Build and test

```sh
cargo +1.96.0 test
openidea-plugin build
openidea-plugin check .
```

The crate is a Rust WebAssembly component for OpenIDEA (edition 2024,
`wasm32-wasip2`). `README.md` is the human-facing documentation.
