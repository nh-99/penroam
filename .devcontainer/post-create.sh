#!/usr/bin/env bash
set -euo pipefail

corepack enable
corepack prepare pnpm@10.30.3 --activate
pnpm install
