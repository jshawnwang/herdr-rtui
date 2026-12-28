#!/bin/sh
# Cases for scripts/dev-stamp.sh (refs #751). Run: sh scripts/test-dev-stamp.sh
set -eu
cd "$(dirname "$0")/.."

fail=0
check() {
  # check <name> <expected> <args...>
  name="$1"; expected="$2"; shift 2
  got="$(sh scripts/dev-stamp.sh --base 0.2.15 --stamp 12281005 "$@")"
  if [ "$got" = "$expected" ]; then
    echo "PASS $name -> $got"
  else
    echo "FAIL $name -> $got (expected $expected)"
    fail=1
  fi
}
check_err() {
  # check_err <name> <args...>
  name="$1"; shift
  if sh scripts/dev-stamp.sh --base 0.2.15 --stamp 12281005 "$@" >/dev/null 2>&1; then
    echo "FAIL $name -> expected nonzero exit"
    fail=1
  else
    echo "PASS $name -> error as expected"
  fi
}

# The #751 repro: subject ends "(refs #742)", associated PR is #748.
check "refs-issue-subject+associated" "0.2.15-pr748-12281005" \
  --subject 'feat(mod): bracket-free clickable text, opt-in plain button (refs #742)' \
  --sha 9dc47de0000000000000000000000000000000000 --associated-pr 748

# Correct squash title still stamps its PR, with or without the API.
check "trailing-pr-subject+associated" "0.2.15-pr750-12281005" \
  --subject 'feat(share): layout tab sharing (refs #735) (#750)' \
  --sha d5c3a72000000000000000000000000000000000 --associated-pr 750
check "trailing-pr-subject-no-api" "0.2.15-pr750-12281005" \
  --subject 'feat(share): layout tab sharing (refs #735) (#750)' \
  --sha d5c3a72000000000000000000000000000000000

# Merge-commit subject fallback.
check "merge-commit-subject" "0.2.15-pr111-12281005" \
  --subject 'Merge pull request #111 from some/branch' \
  --sha aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa

# Direct commit: no associated PR, subject names only an issue.
# Must stamp g<shortsha> — never pr0, never the issue number.
check "direct-commit" "0.2.15-gacede5b-12281005" \
  --subject 'chore(bundle): pin fork hc (refs #729)' \
  --sha acede5b0000000000000000000000000000000000
check "direct-commit-no-refs" "0.2.15-g1234567-12281005" \
  --subject 'chore: direct push' \
  --sha 1234567890abcdef1234567890abcdef12345678

# Manual override wins over associated PR and subject.
check "override-wins" "0.2.15-pr999-12281005" \
  --subject 'feat(share): x (refs #735) (#750)' \
  --sha d5c3a72000000000000000000000000000000000 \
  --associated-pr 750 --override 999

# Non-numeric / zero override still errors (never pr0).
check_err "override-non-numeric" \
  --subject 'x' --sha aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa --override abc
check_err "override-zero" \
  --subject 'x' --sha aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa --override 0

# Garbage associated value is ignored, not stamped.
check "associated-garbage-ignored" "0.2.15-g1234567-12281005" \
  --subject 'chore: direct push' \
  --sha 1234567890abcdef1234567890abcdef12345678 --associated-pr null

if [ "$fail" -ne 0 ]; then
  echo "test-dev-stamp: FAILURES above"
  exit 1
fi
echo "test-dev-stamp: all cases pass"
