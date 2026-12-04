# Contributing to Chronos

Thank you for contributing to Chronos!

## Scope & Ethics

Chronos is a single-player game inspection, modding, and experimentation platform. Contributions must **not** add anti-cheat bypasses, multiplayer cheating tools, DRM/security circumvention, or unauthorized modification of protected online services.

## Development Setup

- **Rust**: stable toolchain (`rustfmt`, `clippy`, `wasm32-unknown-unknown` target)
- **Node.js**: v20+ (`apps/desktop`)
- **.NET SDK**: .NET 8+ (`sdk/csharp`)
- **Java**: JDK 17+ (`sdk/java`)

## Checks Before Submitting a PR

```bash
# Build example Wasm plugin
./scripts/build-plugins.sh   # or scripts/build-plugins.ps1 on Windows

# Format, lint, and test Rust workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Frontend checks
cd apps/desktop
npm ci
npm run typecheck
npm test
npm run build

# SDK checks
dotnet test sdk/csharp
./scripts/build-java-sdk.sh
```

## Commit Style

Use conventional commit prefixes (`feat:`, `fix:`, `docs:`, `test:`, `chore:`, `ci:`).
