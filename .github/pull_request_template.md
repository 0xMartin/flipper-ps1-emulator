# Pull request

## Summary

<!-- What does this PR change and why? One or two sentences. -->

## Type of change

<!-- Check all that apply. -->

- [ ] Bug fix
- [ ] New feature
- [ ] Refactoring (no behavior change)
- [ ] Documentation
- [ ] Build system / CI
- [ ] Tests

## Affected areas

<!-- Check all that apply. -->

- [ ] Libretro host (`src/core/`)
- [ ] Display pipeline / DSP (`src/dsp/`)
- [ ] Input mapping (`src/input/`)
- [ ] SDL2 simulator backend (`src/backend/`)
- [ ] Flipper hardware backend scaffold (`src/backend/`)
- [ ] Documentation (`docs/`, `README.md`)
- [ ] Build / CI (`CMakeLists.txt`, `.github/`)

## Changes

<!-- Bullet list of the concrete changes. -->

-

## How was this tested?

<!-- Commands run and their results, e.g.:
cmake --build build --parallel
ctest --test-dir build --output-on-failure
Manual simulator run with core/game (which core, OS, what was verified). -->

## Screenshots

<!-- For display-pipeline or simulator changes, add before/after screenshots
and place reusable ones in docs/img/. Delete this section if not applicable. -->

## Checklist

- [ ] Builds cleanly with `-Wall -Wextra -O2` (zero warnings)
- [ ] `ctest --test-dir build --output-on-failure` passes locally
- [ ] New behavior is covered by tests where practical
- [ ] Documentation (`README.md`, `docs/`) updated where affected
- [ ] No BIOS files, game images or other copyrighted content included
- [ ] No secrets or machine-specific absolute paths committed
