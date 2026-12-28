#!/bin/sh
# Dev version stamp (refs #751): <next-patch>-pr<PR>-<MMDDHHMM>,
# or <next-patch>-g<shortsha>-<MMDDHHMM> when no PR is associated
# with HEAD (direct commit). Never pr0, and never stamp an issue
# number as if it were the PR number: a squash subject ending
# "(refs #742)" names the issue, not the PR.
#
# Resolution order:
#   1. --override (manual pr_number input; must be numeric, wins)
#   2. --associated-pr (PR the workflow resolved from the HEAD
#      commit via the GitHub API; the subject alone is not trusted)
#   3. subject suffix "(#<PR>)" at the very end, or a merge-commit
#      subject "Merge pull request #<PR>" (fallback if the API
#      lookup is unavailable)
#   4. g<shortsha> from --sha
#
# Usage:
#   sh scripts/dev-stamp.sh --base 0.2.15 --stamp 12281005 \
#     --subject 'feat(mod): x (refs #742)' --sha 9dc47de... \
#     [--associated-pr 748] [--override 111]
# Prints the version on stdout; errors exit nonzero.
set -eu

base=""
stamp=""
subject=""
sha=""
associated=""
override=""

while [ $# -gt 0 ]; do
  case "$1" in
    --base) base="$2"; shift 2 ;;
    --stamp) stamp="$2"; shift 2 ;;
    --subject) subject="$2"; shift 2 ;;
    --sha) sha="$2"; shift 2 ;;
    --associated-pr) associated="$2"; shift 2 ;;
    --override) override="$2"; shift 2 ;;
    *)
      echo "dev-stamp: unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

case "$base" in
  ''|*[!0-9.]*|*.*.*.*|.*|*.)
    echo "dev-stamp: --base must be X.Y.Z, got: $base" >&2
    exit 2
    ;;
esac
case "$stamp" in
  ''|*[!0-9]*)
    echo "dev-stamp: --stamp must be numeric MMDDHHMM, got: $stamp" >&2
    exit 2
    ;;
esac
if [ "${#stamp}" -ne 8 ]; then
  echo "dev-stamp: --stamp must be 8 digits MMDDHHMM, got: $stamp" >&2
  exit 2
fi

# A usable PR number is all digits and not zero (pr0 is the bug).
usable_pr() {
  case "$1" in
    ''|*[!0-9]*) return 1 ;;
  esac
  [ "$1" -gt 0 ] 2>/dev/null
}

pr=""
if [ -n "$override" ]; then
  if ! usable_pr "$override"; then
    echo "dev-stamp: pr_number must be a positive number, got: $override" >&2
    exit 2
  fi
  pr="$override"
elif usable_pr "$associated"; then
  pr="$associated"
else
  # Subject fallback: only a trailing "(#<PR>)" or a merge-commit
  # subject counts. "(refs #<issue>)" at the end must not match:
  # the trailing-paren pattern requires "(#" immediately, so
  # "(refs #742)" cannot be captured as PR 742.
  pr="$(printf '%s' "$subject" | sed -nE 's/.*\(#([0-9]+)\)[[:space:]]*$/\1/p')"
  if [ -z "$pr" ]; then
    pr="$(printf '%s' "$subject" | sed -nE 's/^Merge pull request #([0-9]+).*/\1/p')"
  fi
  if ! usable_pr "$pr"; then
    pr=""
  fi
fi

if [ -n "$pr" ]; then
  printf '%s-pr%s-%s\n' "$base" "$pr" "$stamp"
  exit 0
fi

case "$sha" in
  ''|*[!0-9a-fA-F]*)
    echo "dev-stamp: no PR found and --sha is not a commit hash: $sha" >&2
    exit 2
    ;;
esac
short="$(printf '%s' "$sha" | cut -c1-7)"
printf '%s-g%s-%s\n' "$base" "$short" "$stamp"
