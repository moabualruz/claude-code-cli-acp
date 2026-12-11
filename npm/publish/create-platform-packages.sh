#!/usr/bin/env bash
set -euo pipefail

# Used in CI, extract here for readability

# Script to create platform-specific npm packages from release artifacts
# Usage: create-platform-packages.sh <artifacts-dir> <output-dir> <version>

ARTIFACTS_DIR="${1:?Missing artifacts directory}"
OUTPUT_DIR="${2:?Missing output directory}"
VERSION="${3:?Missing version}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

echo "Creating platform-specific npm packages..."
echo "Artifacts: $ARTIFACTS_DIR"
echo "Output: $OUTPUT_DIR"
echo "Version: $VERSION"
echo

mkdir -p "$OUTPUT_DIR"

# Define platform mappings: target|npm-os|npm-arch|binary-extension
# Note: We only package gnu variants for Linux. An indexed array keeps this working on
# bash 3.2 (macOS), which has no associative arrays.
platforms=(
  "aarch64-apple-darwin|darwin|arm64|"
  "x86_64-apple-darwin|darwin|x64|"
  "x86_64-unknown-linux-gnu|linux|x64|"
  "aarch64-unknown-linux-gnu|linux|arm64|"
  "x86_64-pc-windows-msvc|win32|x64|.exe"
  "aarch64-pc-windows-msvc|win32|arm64|.exe"
)

for platform in "${platforms[@]}"; do
  IFS='|' read -r target os arch ext <<< "$platform"

  # Determine archive extension
  if [[ "$os" == "win32" ]]; then
    archive_ext="zip"
  else
    archive_ext="tar.gz"
  fi

  # Find and extract the archive
  archive_path=$(find "$ARTIFACTS_DIR" -name "*-${target}.${archive_ext}" | head -n 1)

  if [[ -z "$archive_path" ]]; then
    echo "⚠️  Warning: No archive found for target $target"
    continue
  fi

  echo "📦 Processing $target from $(basename "$archive_path")"

  # Create package name
  pkg_name="claude-code-cli-acp-${os}-${arch}"
  pkg_dir="$OUTPUT_DIR/${pkg_name}"
  mkdir -p "${pkg_dir}/bin"

  # Extract binary
  if [[ "$archive_ext" == "zip" ]]; then
    unzip -q -j "$archive_path" "claude-code-cli-acp${ext}" -d "${pkg_dir}/bin/"
  else
    tar xzf "$archive_path" -C "${pkg_dir}/bin/" "claude-code-cli-acp${ext}"
  fi

  # Make binary executable (important for Unix-like systems)
  chmod +x "${pkg_dir}/bin/claude-code-cli-acp${ext}" 2>/dev/null || echo "Failed to make binary executable"

  # Create package.json from template
  export PACKAGE_NAME="$pkg_name"
  export VERSION="$VERSION"
  export OS="$os"
  export ARCH="$arch"

  # Find the template relative to this script
  TEMPLATE_PATH="$SCRIPT_DIR/../template/package.json"

  sed -e "s|\${PACKAGE_NAME}|${pkg_name}|g" -e "s|\${VERSION}|${VERSION}|g" \
    -e "s|\${OS}|${os}|g" -e "s|\${ARCH}|${arch}|g" "$TEMPLATE_PATH" > "${pkg_dir}/package.json"

  if [[ -f "$REPO_ROOT/LICENSE" ]]; then
    cp "$REPO_ROOT/LICENSE" "${pkg_dir}/LICENSE"
  fi

  if [[ -f "$REPO_ROOT/NOTICE.md" ]]; then
    cp "$REPO_ROOT/NOTICE.md" "${pkg_dir}/NOTICE.md"
  fi

  cat > "${pkg_dir}/README.md" <<EOF
# ${pkg_name}

Platform binary package for \`claude-code-cli-acp\`.

Install the base package instead:

\`\`\`sh
npm install -g claude-code-cli-acp
\`\`\`
EOF

  # Update bin field for Windows to include .exe extension
  if [[ "$os" == "win32" ]]; then
    # Use sed to update the bin path in package.json
    sed -i.bak 's|"bin/claude-code-cli-acp"|"bin/claude-code-cli-acp.exe"|' "${pkg_dir}/package.json"
    rm "${pkg_dir}/package.json.bak"
  fi

  echo "   ✓ Created package: ${pkg_name}"
done

echo
echo "✅ Platform packages created in: $OUTPUT_DIR"
ls -1 "$OUTPUT_DIR"
