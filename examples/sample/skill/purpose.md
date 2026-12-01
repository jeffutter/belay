`sample` keeps short named notes. Read the notes first, because a write states the revision it replaces: `--base 0` for a new note.

```sh
sample list
sample put plan --base 0 --body-file - <<'EOF'
First the parts, then the checks.
EOF
```
