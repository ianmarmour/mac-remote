#!/bin/bash
# Fetch the exact artifact returned by the preceding job, including on partial reruns.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $1 =~ ^[0-9]+$ ]]
mkdir -p target/bundle
gh api "repos/$GITHUB_REPOSITORY/actions/artifacts/$1/zip" > target/download.zip
unzip -q target/download.zip Mac-Remote.zip -d target/bundle
ditto -x -k target/bundle/Mac-Remote.zip target/bundle
