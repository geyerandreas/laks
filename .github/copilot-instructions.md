# Commit messages

When creating a Git commit, always use the Conventional Commits format:

```text
<type>[optional scope][!]: <description>
```

Use a recognized type such as `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, or
`revert`. Keep the description concise and imperative. Add `!` after the type or scope for a breaking change, and
explain it in a `BREAKING CHANGE:` footer when needed. Never create a commit with a message that does not follow this
format.

Use these repository scopes when applicable:

- `be` for backend changes, including Rust services and APIs.
- `ui` for frontend changes in `ui/`.
- `docs` for documentation changes.

Use the scope that best fits the change. For changes spanning multiple areas, omit the scope rather than inventing a new
one.

Examples:

```text
feat(be): add account endpoint
fix(ui): handle empty search results
docs(docs): explain local setup
```
