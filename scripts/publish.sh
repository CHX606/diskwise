#!/usr/bin/env bash
# One-time launch script: creates the GitHub repo, pushes the history,
# sets topics/labels, opens starter issues and tags v0.1.0 so the release
# workflow builds the installers.
#
# Usage:  ./scripts/publish.sh [repo-name]     (default: diskwise)
# Needs:  git, gh (logged in: `gh auth login`)
set -euo pipefail

REPO="${1:-diskwise}"
VERSION="v0.1.0"
cd "$(dirname "$0")/.."

say() { printf '\n\033[1m%s\033[0m\n' "$*"; }

gh auth status >/dev/null 2>&1 || { echo "Run 'gh auth login' first."; exit 1; }
OWNER="$(gh api user -q .login)"
FULL="$OWNER/$REPO"

if [ -n "$(git status --porcelain)" ]; then
  echo "Commit or stash your local changes first."; exit 1
fi

say "1/6  Point README links at $FULL"
if grep -q "OWNER/diskwise" README.md; then
  sed -i.bak "s#OWNER/diskwise#$FULL#g" README.md && rm README.md.bak
  git add README.md
  git commit -q -m "docs: point README links at $FULL"
fi

say "2/6  Create the public repository and push"
if git remote get-url origin >/dev/null 2>&1; then
  echo "origin already set, pushing"
  git push -u origin main
else
  gh repo create "$FULL" --public --source=. --remote=origin --push \
    --description "Fast, beautiful, open-source disk usage analyzer and safe cleaner for macOS, Windows and Linux"
fi

say "3/6  Topics, Issues, Discussions, private vulnerability reports"
gh repo edit "$FULL" --enable-issues --enable-discussions \
  --add-topic disk-usage --add-topic disk-cleaner --add-topic disk-space \
  --add-topic tauri --add-topic rust --add-topic svelte --add-topic treemap \
  --add-topic open-source --add-topic daisydisk-alternative --add-topic cleanmymac-alternative
gh api -X PUT "repos/$FULL/private-vulnerability-reporting" >/dev/null 2>&1 || true

say "4/6  Labels"
gh label create "bug"              --repo "$FULL" --color d73a4a --description "Something isn't working" --force
gh label create "enhancement"      --repo "$FULL" --color a2eeef --description "New feature or request" --force
gh label create "good first issue" --repo "$FULL" --color 7057ff --description "Good for newcomers" --force
gh label create "new cleanup rule" --repo "$FULL" --color 0e8a16 --description "A cache or junk folder diskwise should know" --force

say "5/6  Starter issues"
issue() { gh issue create --repo "$FULL" --title "$1" --label "$2" --body "$3" >/dev/null && echo "  + $1"; }

issue "Cleanup rule: Gradle wrapper distributions" "good first issue,new cleanup rule" \
"Old Gradle versions pile up in \`~/.gradle/wrapper/dists\` (often several GB). The wrapper downloads the version a project needs again.

Add a rule to \`src-tauri/rules/cleanup.toml\` (category \`Developer\`, mode \`contents\`, path \`~/.gradle/wrapper/dists\`), then run \`cargo test rules\`. See CONTRIBUTING.md → *Adding a cleanup rule*."

issue "Cleanup rule: Bun install cache" "good first issue,new cleanup rule" \
"Bun keeps downloaded packages in \`~/.bun/install/cache\`. \`bun install\` downloads them again.

Add a \`Developer\` rule with mode \`self\` or \`contents\` and say in the description how the data comes back. CONTRIBUTING.md has the details."

issue "Cleanup rule: Yarn cache on Windows" "good first issue,new cleanup rule" \
"On macOS and Linux the Yarn cache is already covered by *App caches*. On Windows it lives in \`%LOCALAPPDATA%\\Yarn\\Cache\` and is not covered yet.

Add a Windows-only rule (\`os = [\"windows\"]\`, path \`{local_data}/Yarn/Cache\`, mode \`contents\`). The safety guard already allows items inside a \`Cache\` folder."

issue "stale-dirs: require a marker file (find stale Rust target/ folders)" "good first issue,enhancement" \
"\`mode = \"stale-dirs\"\` matches folders by name only. That works for \`node_modules\` but not for \`target\`, a name many unrelated folders use.

Idea: add an optional \`marker = \"Cargo.toml\"\` field, so a folder only matches when its parent contains that file. Then add a *Stale Rust build output* rule.

Code: \`Rule\` and \`validate\` in \`src-tauri/src/rules.rs\`, \`stale_dirs\` in \`src-tauri/src/cleaner.rs\`. Please add a test next to \`analysis_finds_candidates_without_overlap\`."

issue "Remember recent scans on the start screen" "good first issue,enhancement" \
"The start screen always offers Home / Whole disk / Choose a folder. It should also list the last 3 folders scanned, with their size and date, so a rescan is one click.

Store them in \`localStorage\` (see how \`theme\` is stored in \`src/routes/+page.svelte\`) and show them in \`src/lib/components/StartScreen.svelte\`. You can try it in the browser with \`npm run dev\`, which uses sample data."

say "6/6  Tag $VERSION (starts the release build)"
if ! git rev-parse "$VERSION" >/dev/null 2>&1; then
  git tag -a "$VERSION" -m "diskwise $VERSION"
fi
git push origin "$VERSION"

cat <<EOF

Done.
  Repo:     https://github.com/$FULL
  Actions:  https://github.com/$FULL/actions   (installers take about 15 minutes)
  Release:  https://github.com/$FULL/releases/tag/$VERSION

Follow the build with:  gh run watch --repo $FULL
If a job fails:         gh run view --repo $FULL --log-failed
EOF
