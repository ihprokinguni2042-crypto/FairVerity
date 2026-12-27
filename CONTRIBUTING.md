# Contributing to FairVerity

Read the [code of conduct](CODE_OF_CONDUCT.md) and use the
[security process](SECURITY.md) for sensitive reports. Review open issues
before starting a change that affects stored data or public interfaces.

1. Build a clean checkout using the [README](README.md). Create a topic branch.
2. Add a regression test. Keep unrelated formatting and dependencies out of the patch.
3. Use deterministic simulated events or a disposable game tree. Check malformed events, legitimate exceptions and false positives. Document ABI changes with a caller test.
4. Run the checks in [CI](.github/workflows/ci.yml) locally where possible.
   Document skipped checks, new permissions and changes to existing data.
5. Submit a focused pull request. Include reproduction steps and sanitized output.
   Update the relevant guide and changelog if behavior changes.

Signing material, identifiers, game state, evidence and unpublished detection details must stay out of public reports and test fixtures.
Use invented examples. Review the staged diff before committing.

Submit only work you may distribute under MIT. Keep existing notices
and identify the upstream version and license of any new dependency.
