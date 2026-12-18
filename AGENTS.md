# Better Mute

## Version control

For each completed functionality change or source code modification, automatically create a separate descriptive Git commit and push it to the current branch on origin unless the user requests otherwise. Group related edits and tests for one logical change together.

- Review the diff and run relevant checks before committing. Fix failures caused by the change.
- Stage only the intended changes. Preserve unrelated edits and staged work. Exclude build outputs, local settings and secrets.
- Use a normal push. Never force-push or discard other work to resolve a conflict.
- Verify the remote branch matches the new commit and report its short hash. If a check, commit or push is blocked, explain what remains pending.
