# 2. Defer architecture boundary enforcement

Status: accepted (2026-12-18)

## Context

Fallow, already a dev dependency, can enforce import boundaries between zones (`boundaries` in `.fallowrc.json`), detect cycles and ban imports. No extra tool such as dependency-cruiser is needed. But no package boundaries or layering have been decided yet.

## Decision

Enable only fallow's defaults today: cycles, unused code and dependencies, duplication and complexity. Don't add zone rules or a dependency-cruiser setup.

## Revisit when

The first real package split is decided. Encode it as fallow `boundaries` zones (or one of its presets) in the same change, so the rule is mechanically enforced from day one.
