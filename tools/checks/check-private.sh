#!/usr/bin/env bash
# Fails if git holds something private: a file meant for one computer, a real saved addon file, or a
# path that names a person or a game account. It prints where, never the text it found.
#
#   tools/checks/check-private.sh            what's tracked or staged (the pre-commit hook runs this)
#   tools/checks/check-private.sh --history  every commit too (CI runs this): merged commits stay public
set -euo pipefail
export LC_ALL=C # match bytes, whatever a file's encoding
cd "$(git rev-parse --show-toplevel)"

private_files='(^|/)(CLAUDE|AGENTS)\.local\.md$|^scratch/|^\.claude/(worktrees/|settings\.local\.json$)'
saved_files='(^|/)WTF/|(^|/)(ForeverTrading|Auctionator|GoonbergTerminal)\.lua(\.bak)?$'

# Write a placeholder instead, such as C:\Users\<you> or WTF\Account\<account>
name='([A-Za-z0-9]|[^ -~])' # how a name starts: a letter, a digit, or anything beyond ASCII
named_paths="[A-Za-z]:[\\\\/]+Users[\\\\/]+$name|/(Users|home)/$name|WTF[\\\\/]+Account[\\\\/]+$name"
shared_paths='/Users/Shared/' # macOS: the same on every computer

commits=''
if [ "${1:-}" = --history ]; then commits=$(git rev-list HEAD); fi

# Takes the shared paths out of git grep's "commit:file:text" lines, then prints the given fields of
# those that still match
where() { sed "s#$shared_paths##g" | grep -aE "$named_paths" | cut -d: -f"$1" | sort -u; }

files=$({
    git ls-files
    if [ -n "$commits" ]; then git log -m --format= --name-only HEAD; fi
} | grep -E "$private_files|$saved_files" | sort -u || true)

# shellcheck disable=SC2086 # $commits is one argument per commit
paths=$({
    git grep --cached -IE "$named_paths" | where 1
    if [ -n "$commits" ]; then git grep -IE "$named_paths" $commits -- | where 1,2; fi
} || true)

if [ -n "$files" ]; then
    printf 'Private or saved addon files that must not be in git:\n%s\n' "$files" >&2
fi
if [ -n "$paths" ]; then
    printf 'A path here names a person or an account. Use a placeholder such as <you>:\n%s\n' "$paths" >&2
fi
if [ -n "$files$paths" ]; then exit 1; fi
echo "No private files or paths found."
